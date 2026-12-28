//! What visitors get: the front page, and each published entry at its address (record 0006, step 4).
//!
//! These pages are the same for everyone. They have no session and no cookies, run no scripts, and ask nobody
//! else for anything. What isn't published answers exactly like an address that never was.

mod menu;

use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::sync::LazyLock;

use componentor_core::content::{MenuItem, Post, language};
use componentor_core::page::{Look, Page, Pictures, Placed, picture_html};
use componentor_core::visitors::{At, Shown, Visitors};
use componentor_core::{Error, LanguageTag, Timestamp};
use componentor_store_laravel::LaravelStore;
use fluent_bundle::FluentArgs;
use laravel::config::config;
use laravel::http::Method;
use laravel::prelude::*;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use serde::Serialize;

use super::start;
use crate::languages::Language;
use crate::{media, site};

const CONTENT_SECURITY_POLICY: &str = "default-src 'none'; style-src 'self'; font-src 'self'; img-src 'self'; \
    base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// How many posts the front page shows at once.
const POSTS: u32 = 10;

const STYLE: &str = include_str!("../../../resources/site/style.css");
/// Its address changes with it, so that browsers can keep it for good.
static STYLE_PATH: LazyLock<String> = LazyLock::new(|| format!("/site/{:016x}.css", hash(STYLE)));

pub fn routes(route: &mut Router) {
    route.get("/", front);
    route.get("/site/{name}", style);
    route.get("/media/{key}/{name}", picture);
    route.fallback(other);
}

/// A copy of a picture. An address that isn't one, isn't one any more or never was all get the same answer as any
/// other page that isn't there.
async fn picture(Params((key, name)): Params<(String, String)>, request: Request) -> laravel::Result<Response> {
    match media::visit(&request, &key, &name).await? {
        Some(copy) => Ok(copy),
        None => not_found(&request).await,
    }
}

/// Also under the address that another version has for its own. A page from before a change of version, or from the server
/// beside this one, gets a style all the same. Only browsers may not keep that one.
async fn style(Params(name): Params<String>, request: Request) -> laravel::Result<Response> {
    let digits = name.strip_suffix(".css").unwrap_or_default();
    if digits.len() != 16 || !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return not_found(&request).await;
    }
    let is_ours = request.uri().path() == *STYLE_PATH;
    let keep = if is_ours {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    Ok(STYLE
        .with_headers([("content-type", "text/css; charset=utf-8"), ("cache-control", keep)])
        .into_response())
}

fn hash(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

async fn front(request: Request) -> laravel::Result<Response> {
    answer(&request, &[]).await
}

async fn other(request: Request) -> laravel::Result<Response> {
    let path = request.path();
    // `/about/` is `/about`.
    let path = path.strip_suffix('/').unwrap_or(path);
    let parts: Result<Vec<String>, _> = path
        .split('/')
        .skip(1)
        .map(|part| percent_decode_str(part).decode_utf8().map(Into::into))
        .collect();
    let is_read = matches!(*request.method(), Method::GET | Method::HEAD);
    match parts {
        Ok(parts) if is_read => answer(&request, &parts).await,
        _ => not_found(&request).await,
    }
}

async fn answer(request: &Request, parts: &[String]) -> laravel::Result<Response> {
    let storage = LaravelStore::new();
    let Some(visitors) = Visitors::new(&storage).await? else {
        // Not set up yet.
        return if parts.is_empty() {
            start::show()
        } else {
            start::not_found()
        };
    };
    match visitors.at(parts).await {
        Ok(At::Entry(shown)) => {
            let canonical = encoded(&shown.address);
            if request.path() != canonical {
                return Ok(moved(&canonical));
            }
            let page = entry(&visitors, &shown).await?;
            Ok(cached(request, page, StatusCode::OK))
        }
        Ok(At::Front(tag)) => {
            let canonical = encoded(&visitors.front(&tag).unwrap_or_default());
            if request.path() != canonical {
                return Ok(moved(&canonical));
            }
            newest(request, &visitors, &tag).await
        }
        Err(Error::NotFound) => not_found(request).await,
        Err(error) => Err(error.into()),
    }
}

fn moved(to: &str) -> Response {
    Redirect::to(to)
        .status(StatusCode::MOVED_PERMANENTLY)
        .into_response()
        .with_header("cache-control", "no-cache")
}

/// A page that any cache may keep, but asks about before it's shown again. So what was taken off the site is
/// gone at once.
fn cached(request: &Request, html: String, status: StatusCode) -> Response {
    // Weak, because compression changes the bytes and not what they say.
    let tag = format!("W/\"{:016x}\"", hash(&html));
    let has_it = status == StatusCode::OK
        && request
            .header("if-none-match")
            .is_some_and(|tags| tags.split(',').any(|known| known.trim() == tag));
    let headers = [
        ("content-security-policy", CONTENT_SECURITY_POLICY),
        ("referrer-policy", "strict-origin-when-cross-origin"),
        ("x-content-type-options", "nosniff"),
        ("cache-control", "public, no-cache"),
        ("content-type", "text/html; charset=utf-8"),
    ];
    let response = if has_it {
        StatusCode::NOT_MODIFIED.with_headers(headers).into_response()
    } else {
        html.with_status(status).with_headers(headers).into_response()
    };
    if status == StatusCode::OK {
        response.with_header("etag", tag)
    } else {
        response.with_header("x-robots-tag", "noindex")
    }
}

/// An address as it's written in a link. Only what is special in a path is encoded, and what isn't ASCII.
#[must_use]
pub fn encoded(address: &str) -> String {
    const SPECIAL: &AsciiSet = &NON_ALPHANUMERIC
        .remove(b'/')
        .remove(b'-')
        .remove(b'_')
        .remove(b'.')
        .remove(b'~');
    utf8_percent_encode(address, SPECIAL).to_string()
}

/// The whole address, for those who need it from elsewhere.
fn whole(path: &str) -> String {
    format!("{}{path}", config().app.url.trim_end_matches('/'))
}

/// What is around the content of every page.
#[derive(Debug, Serialize)]
struct Frame {
    language: String,
    /// Which way it's written: `ltr` or `rtl`.
    direction: &'static str,
    site: String,
    home: String,
    header: Option<menu::Shown>,
    footer: Option<menu::Shown>,
    style: &'static str,
}

/// `here` is the address of this page, if it has one. `instead` is the draft of a menu that somebody previews.
async fn frame(
    visitors: &Visitors<'_, LaravelStore>,
    tag: &LanguageTag,
    here: Option<&str>,
    instead: Option<(&str, &[MenuItem])>,
) -> laravel::Result<Frame> {
    let mut menus = visitors.menus(tag, instead).await?;
    let here = here.map(encoded);
    let mut shown = |location| {
        let links = menus.remove(location)?;
        Some(menu::Shown::new(links, here.as_deref(), words(tag)))
    };
    Ok(Frame {
        language: tag.as_str().to_owned(),
        direction: if tag.is_right_to_left() { "rtl" } else { "ltr" },
        site: site::title().await?,
        home: encoded(&visitors.front(tag).unwrap_or_else(|| "/".into())),
        header: shown("header"),
        footer: shown("footer"),
        style: &STYLE_PATH,
    })
}

/// The language of the few words around the content.
fn words(tag: &LanguageTag) -> Language {
    Language::preferred(tag.as_str())
}

fn day(language: Language, at: Option<Timestamp>) -> Option<(String, String)> {
    let time = laravel::time::Timestamp::from_millisecond(at?.unix_millis())
        .ok()?
        .to_string();
    let date = language.date(&time)?;
    Some((time, date))
}

fn render(name: &str, language: Language, data: impl Serialize) -> laravel::Result<String> {
    let page = view(format!("server::site.{name}"), data! { page => data }).with_value("t", language.for_templates());
    Ok(page.render()?.into_string())
}

/// How wide a picture is on a screen: as the text, and wider. It says what the style does with them.
const SIZES: [&str; 2] = [
    "(min-width: 46rem) 43.5rem, calc(100vw - 2.5rem)",
    "(min-width: 64.5rem) 62rem, calc(100vw - 2.5rem)",
];

/// The pictures of an entry in the site's look: its page, and the main picture above it.
fn pictured(page: &Page, main: Option<Placed<'_>>, pictures: &Pictures, language: Language) -> (String, String) {
    let stop = language.text("picture-stop", &FluentArgs::new()).unwrap_or_default();
    let mut look = Look {
        pictures,
        sizes: SIZES,
        stop: Some(&stop),
        first_at_once: true,
        ids: false,
    };
    let main = main
        .map(|main| picture_html(&main, &look, "main", true))
        .unwrap_or_default();
    look.first_at_once = main.is_empty();
    (page.to_html(&look), main)
}

/// One entry in the site's look.
async fn entry(visitors: &Visitors<'_, LaravelStore>, shown: &Shown) -> laravel::Result<String> {
    let tag = &shown.post.language;
    let mut names = Vec::new();
    let languages = language::list(&LaravelStore::new()).await?;
    for (other, address) in visitors.versions(&shown.post).await? {
        let name = languages.iter().find(|language| language.tag == other);
        let path = encoded(&address);
        names.push(data! {
            tag => other.as_str(), name => name.map(|language| language.name.clone()), whole => whole(&path),
            href => path,
        });
    }
    let path = encoded(&shown.address);
    let language = words(tag);
    // A page is about something that lasts. Everything else has a date.
    let date = day(language, shown.post.published_at).filter(|_| shown.post.post_type != "page");
    let (html, picture) = pictured(&shown.page, shown.main_picture(), &shown.pictures, language);
    let shared = shown.shared().map(|shared| {
        data! {
            address => whole(&shared.address), width => shared.width, height => shared.height,
            description => shared.description,
        }
    });
    render(
        "entry",
        language,
        data! {
            frame => frame(visitors, tag, Some(&shown.address), None).await?, title => shown.post.title, date,
            description => shown.description(), canonical => whole(&path),
            html, picture, shared, versions => names,
        },
    )
}

/// A working copy, for someone who may see it.
#[derive(Debug, Clone, Copy)]
pub struct Previewed<'a> {
    pub post: &'a Post,
    pub title: &'a str,
    pub page: &'a Page,
    pub main_picture: Option<Placed<'a>>,
    pub pictures: &'a Pictures,
    /// The date it shows.
    pub at: Timestamp,
    /// What the line above the page says, in the person's own language, and the way back.
    pub note: &'a str,
    pub back: (&'a str, &'a str),
    pub language: &'a str,
}

/// A working copy in the site's look. The dashboard has asked whether this person may see it.
pub async fn preview(previewed: Previewed<'_>) -> laravel::Result<String> {
    let storage = LaravelStore::new();
    let visitors = Visitors::new(&storage).await?.ok_or(Error::NotFound)?;
    let tag = &previewed.post.language;
    let language = words(tag);
    let date = day(language, Some(previewed.at)).filter(|_| previewed.post.post_type != "page");
    let (html, picture) = pictured(previewed.page, previewed.main_picture, previewed.pictures, language);
    render(
        "entry",
        language,
        data! {
            frame => frame(&visitors, tag, None, None).await?, title => previewed.title, date, html, picture,
            preview => data! {
                note => previewed.note, language => previewed.language, text => previewed.back.0,
                href => previewed.back.1,
            },
        },
    )
}

async fn newest(
    request: &Request,
    visitors: &Visitors<'_, LaravelStore>,
    tag: &LanguageTag,
) -> laravel::Result<Response> {
    let older = form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes())
        .find(|(name, _)| name == "older")
        .map(|(_, value)| value.into_owned());
    let found = match visitors.newest(tag, older.as_deref(), POSTS).await {
        Ok(found) => found,
        Err(Error::NotFound) => return not_found(request).await,
        Err(error) => return Err(error.into()),
    };
    if found.posts.is_empty() && older.is_none() && !visitors.has_pages(tag).await? {
        return start::show();
    }
    let front = visitors.front(tag).filter(|_| older.is_none());
    let frame = frame(visitors, tag, front.as_deref(), None).await?;
    let path = match &older {
        Some(older) => format!("{}?older={older}", frame.home),
        None => frame.home.clone(),
    };
    let page = render(
        "front",
        words(tag),
        data! {
            canonical => whole(&path), is_first => older.is_none(), posts => listed(&found.posts, tag),
            older => found.older.map(|older| format!("{}?older={older}", frame.home)), frame,
        },
    )?;
    Ok(cached(request, page, StatusCode::OK))
}

/// A post on the front page.
#[derive(Debug, Serialize)]
struct Listed<'a> {
    picture: Option<String>,
    title: &'a str,
    href: String,
    date: Option<(String, String)>,
    start: String,
}

fn listed<'a>(posts: &'a [Shown], tag: &LanguageTag) -> Vec<Listed<'a>> {
    let one = |(index, shown): (usize, &'a Shown)| {
        // Nothing moves in a list, and the title says where the picture goes.
        let look = Look {
            sizes: SIZES,
            stop: None,
            ..Look::plain(&shown.pictures)
        };
        let main = shown.main_picture().map(|main| Placed {
            description: "",
            ..main
        });
        Listed {
            picture: main.map(|main| picture_html(&main, &look, "", index == 0)),
            title: &shown.post.title,
            href: encoded(&shown.address),
            date: day(words(tag), shown.post.published_at),
            start: shown.description(),
        }
    };
    posts.iter().enumerate().map(one).collect()
}

/// The draft of a menu, for someone who may see it.
#[derive(Debug, Clone, Copy)]
pub struct PreviewedMenu<'a> {
    pub items: &'a [MenuItem],
    /// The place it's shown in.
    pub location: &'a str,
    /// The language of the page around it.
    pub tag: &'a LanguageTag,
    /// The same as of [`Previewed`].
    pub note: &'a str,
    pub back: (&'a str, &'a str),
    pub language: &'a str,
}

/// The front page with the draft of a menu. The dashboard has asked whether this person may see it.
pub async fn preview_menu(previewed: PreviewedMenu<'_>) -> laravel::Result<String> {
    let storage = LaravelStore::new();
    let visitors = Visitors::new(&storage).await?.ok_or(Error::NotFound)?;
    let tag = previewed.tag;
    let found = visitors.newest(tag, None, POSTS).await?;
    let instead = Some((previewed.location, previewed.items));
    render(
        "front",
        words(tag),
        data! {
            is_first => true, posts => listed(&found.posts, tag),
            frame => frame(&visitors, tag, visitors.front(tag).as_deref(), instead).await?,
            preview => data! {
                note => previewed.note, language => previewed.language, text => previewed.back.0,
                href => previewed.back.1,
            },
        },
    )
}

/// Nothing visitors can see is here, whatever the reason.
async fn not_found(request: &Request) -> laravel::Result<Response> {
    let storage = LaravelStore::new();
    let Some(visitors) = Visitors::new(&storage).await? else {
        return start::not_found();
    };
    let tag = visitors.main().clone();
    let page = render(
        "not-found",
        words(&tag),
        data! { frame => frame(&visitors, &tag, None, None).await? },
    )?;
    Ok(cached(request, page, StatusCode::NOT_FOUND))
}

#[cfg(test)]
mod tests {
    use super::encoded;

    #[test]
    fn addresses_are_written_as_links() {
        assert_eq!(encoded("/om/åpent-10"), "/om/%C3%A5pent-10");
        assert_eq!(encoded("/a\"b c"), "/a%22b%20c");
    }
}
