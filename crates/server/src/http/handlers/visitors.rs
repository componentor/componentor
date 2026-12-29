//! What visitors get: the front page, which is the newest posts or a page (record 0017), and each published entry at its
//! address (record 0006, step 4).
//!
//! These pages have no session and set no cookies, run no scripts, and ask nobody else for anything. They are the same for
//! everyone, unless a menu has items that only some may see. Then the server looks who asks, and what it makes for somebody
//! who is signed in is never stored for anyone else (record 0013, Decision 42). What isn't published answers exactly
//! like an address that never was.

mod document;
mod menu;

use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use componentor_core::content::menu::Viewer;
use componentor_core::content::{MenuItem, Post, language};
use componentor_core::operations::{EntryView, Host as _};
use componentor_core::page::{Elements, Icons, Look, NamedStyles, Page, Pictures, Placed, Rendered, picture_html};
use componentor_core::visitors::{At, Shown, Visitors, top_picture};
use componentor_core::{Error, LanguageTag, Timestamp};
use componentor_store_laravel::LaravelStore;
use fluent_bundle::FluentArgs;
use laravel::config::config;
use laravel::http::Method;
use laravel::prelude::*;
use laravel::view::ViewData;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use serde::Serialize;

pub use document::Document;

use super::start;
use crate::api::ServerHost;
use crate::languages::Language;
use crate::{media, people, site};

/// How many posts the front page shows at once.
const POSTS: u32 = 10;

pub fn routes(route: &mut Router) {
    route.get("/", front);
    route.get("/site/{name}", document::from_before);
    route.get("/media/{key}/{name}", picture);
    route.fallback(other);
}

/// A copy of a picture. An address that isn't one, isn't one any more or never was all get the same answer as any
/// other page that isn't there.
async fn picture(
    Params((key, name)): Params<(String, String)>,
    host: Inject<ServerHost>,
    request: Request,
) -> laravel::Result<Response> {
    match media::visit(&request, &key, &name).await? {
        Some(copy) => Ok(copy),
        None => not_found(&request, host.elements()).await,
    }
}

fn hash(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

async fn front(host: Inject<ServerHost>, request: Request) -> laravel::Result<Response> {
    answer(&request, &[], host.elements()).await
}

async fn other(host: Inject<ServerHost>, request: Request) -> laravel::Result<Response> {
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
        Ok(parts) if is_read => answer(&request, &parts, host.elements()).await,
        _ => not_found(&request, host.elements()).await,
    }
}

/// The elements are the same from here until the page is done.
async fn answer(request: &Request, parts: &[String], elements: Elements) -> laravel::Result<Response> {
    let storage = LaravelStore::new();
    let Some(visitors) = Visitors::new(&storage, elements.clone()).await? else {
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
            // The older posts were here before somebody chose a page.
            if let (true, Some(older)) = (visitors.is_front(&shown.post), asked_older(request)) {
                let posts = visitors.posts(&shown.post.language).unwrap_or_default();
                return Ok(moved(&older_at(&encoded(&posts), &older)));
            }
            let (page, made_for) = entry(request, &visitors, &shown).await?;
            Ok(cached(request, page, StatusCode::OK, made_for))
        }
        Ok(At::Newest(tag)) => {
            let canonical = encoded(&visitors.posts(&tag).unwrap_or_default());
            if request.path() != canonical {
                let older = asked_older(request);
                return Ok(moved(
                    &older.map_or(canonical.clone(), |older| older_at(&canonical, &older)),
                ));
            }
            newest(request, &visitors, &tag).await
        }
        Err(Error::NotFound) => not_found(request, elements).await,
        Err(error) => Err(error.into()),
    }
}

/// Where the older posts start that somebody asks for.
fn asked_older(request: &Request) -> Option<String> {
    let query = request.uri().query().unwrap_or_default();
    let mut asked = form_urlencoded::parse(query.as_bytes());
    asked
        .find(|(name, _)| name == "older")
        .map(|(_, value)| value.into_owned())
}

/// The address of the older posts, from that of the newest.
fn older_at(posts: &str, older: &str) -> String {
    let query = form_urlencoded::Serializer::new(String::new())
        .append_pair("older", older)
        .finish();
    format!("{posts}?{query}")
}

fn moved(to: &str) -> Response {
    Redirect::to(to)
        .status(StatusCode::MOVED_PERMANENTLY)
        .into_response()
        .with_header("cache-control", "no-cache")
}

/// Who gets the same page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MadeFor {
    Everyone,
    /// Everyone who isn't signed in. The others get another one at the same address.
    Visitors,
    /// Whoever asked, and nobody else.
    OneUser,
}

/// A page that any cache may keep, but asks about before it's shown again. So what was taken off the site is
/// gone at once. One that was made for somebody who is signed in is kept nowhere, and has no name that a cache could ask
/// about it by.
fn cached(request: &Request, page: Document, status: StatusCode, made_for: MadeFor) -> Response {
    let answer = answered(request, page, status, made_for != MadeFor::OneUser);
    match made_for {
        MadeFor::Everyone => answer,
        MadeFor::Visitors => answer.with_header("vary", "Cookie"),
        MadeFor::OneUser => answer
            .with_header("cache-control", "private, no-store")
            .with_header("vary", "Cookie"),
    }
}

fn answered(request: &Request, page: Document, status: StatusCode, may_be_kept: bool) -> Response {
    // Weak, because compression changes the bytes and not what they say.
    let Document { html, policy } = page;
    let tag = format!("W/\"{:016x}\"", hash(&html));
    let has_it = status == StatusCode::OK
        && may_be_kept
        && request
            .header("if-none-match")
            .is_some_and(|tags| tags.split(',').any(|known| known.trim() == tag));
    let headers = [
        ("content-security-policy", policy.as_str()),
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
    if status != StatusCode::OK {
        response.with_header("x-robots-tag", "noindex")
    } else if may_be_kept {
        response.with_header("etag", tag)
    } else {
        response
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
    /// The color of the page in light and in dark, for the parts of the browser around it.
    colors: (String, String),
    /// Whether its menus need more than the usual look.
    #[serde(skip)]
    has_more: bool,
    #[serde(skip)]
    made_for: MadeFor,
}

/// Who a page is made for.
#[derive(Clone, Copy)]
enum Who<'a> {
    /// Whoever sent this. The cookie is only looked at when it matters, so every other page takes no longer for it.
    Asks(&'a Request),
    /// Somebody like this, in a preview.
    Like(&'a Viewer),
}

/// `here` is the address of this page, if it has one. `instead` is the draft of a menu that somebody previews.
async fn frame(
    who: Who<'_>,
    visitors: &Visitors<'_, LaravelStore>,
    tag: &LanguageTag,
    here: Option<&str>,
    instead: Option<(&str, &[MenuItem])>,
) -> laravel::Result<Frame> {
    let trees = visitors.trees(tag, instead).await?;
    let viewer = match who {
        Who::Like(viewer) => viewer.clone(),
        Who::Asks(request) if trees.differ() => people::viewer(request).await?,
        Who::Asks(_) => Viewer::Visitor,
    };
    let made_for = match viewer {
        _ if !trees.differ() => MadeFor::Everyone,
        Viewer::Visitor => MadeFor::Visitors,
        Viewer::User(_) => MadeFor::OneUser,
    };
    let posts = trees.posts.clone();
    let (mut menus, pictures) = visitors.menus(tag, trees, &viewer).await?;
    let here = here.map(encoded);
    let mut header = menus.remove("header");
    if let Some(address) = posts {
        header.get_or_insert_default().push(menu::posts(address, words(tag)));
    }
    let header = header.map(|links| menu::Shown::header(links, &pictures, here.as_deref(), words(tag)));
    let footer = menus.remove("footer");
    let footer = footer.map(|links| menu::Shown::footer(links, here.as_deref(), words(tag)));
    let is_plain = [&header, &footer].into_iter().flatten().all(menu::Shown::is_plain);
    Ok(Frame {
        language: tag.as_str().to_owned(),
        direction: if tag.is_right_to_left() { "rtl" } else { "ltr" },
        site: site::title().await?,
        home: encoded(&visitors.front(tag).unwrap_or_else(|| "/".into())),
        header,
        footer,
        colors: visitors.design().page_color(),
        has_more: !is_plain,
        made_for,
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

/// How wide a picture is on a screen: as the text, and wider. It says what the style does with them.
const SIZES: [&str; 2] = [
    "(min-width: 46rem) 43.5rem, calc(100vw - 2.5rem)",
    "(min-width: 64.5rem) 62rem, calc(100vw - 2.5rem)",
];

/// The pictures of an entry in the site's look: its page, and the main picture above it.
fn pictured(
    page: &Page,
    main: Option<Placed<'_>>,
    (pictures, icons): (&Pictures, &Icons),
    styles: &NamedStyles,
    language: Language,
) -> (Rendered, String) {
    let stop = language.text("picture-stop", &FluentArgs::new()).unwrap_or_default();
    let mut look = Look {
        pictures,
        icons,
        sizes: SIZES,
        stop: Some(&stop),
        first_at_once: true,
        ids: false,
        language: language.tag(),
        styles,
    };
    let main = main
        .map(|main| picture_html(&main, &look, "main", true))
        .unwrap_or_default();
    look.first_at_once = main.is_empty();
    (page.render(&look), main)
}

/// One entry in the site's look.
async fn entry(
    request: &Request,
    visitors: &Visitors<'_, LaravelStore>,
    shown: &Shown,
) -> laravel::Result<(Document, MadeFor)> {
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
    let frame = frame(Who::Asks(request), visitors, tag, Some(&shown.address), None).await?;
    let made_for = frame.made_for;
    let page = entry_in(visitors, shown, frame, names, None)?;
    Ok((page, made_for))
}

/// One entry inside `frame`. `preview` is what a preview says above it.
fn entry_in(
    visitors: &Visitors<'_, LaravelStore>,
    shown: &Shown,
    frame: Frame,
    versions: Vec<ViewData>,
    preview: Option<ViewData>,
) -> laravel::Result<Document> {
    let path = encoded(&shown.address);
    let language = words(&shown.post.language);
    // A page is about something that lasts. Everything else has a date.
    let date = day(language, shown.post.published_at).filter(|_| shown.post.post_type != "page");
    let (rendered, picture) = pictured(
        &shown.page,
        top_picture(&shown.post.fields),
        (&shown.pictures, &shown.icons),
        visitors.design().styles(),
        language,
    );
    let shared = shown.shared().map(|shared| {
        data! {
            address => whole(&shared.address), width => shared.width, height => shared.height,
            description => shared.description,
        }
    });
    Document::new(
        "entry",
        language,
        visitors.design(),
        frame.has_more,
        &rendered,
        data! {
            frame, title => shown.post.title, date,
            description => shown.description(), canonical => whole(&path),
            html => rendered.html, picture, shared, versions, preview,
            is_built => shown.page.is_built(), has_title => shown.page.has_title(),
        },
    )
}

/// A working copy, for someone who may see it.
#[derive(Debug, Clone, Copy)]
pub struct Previewed<'a> {
    pub post: &'a Post,
    pub title: &'a str,
    pub page: &'a Page,
    /// At the top of it.
    pub picture: Option<Placed<'a>>,
    pub pictures: &'a Pictures,
    pub icons: &'a Icons,
    /// The date it shows.
    pub at: Timestamp,
    /// What the line above the page says, in the person's own language, and the way back.
    pub note: &'a str,
    pub back: (&'a str, &'a str),
    pub language: &'a str,
}

/// A working copy in the site's look. The dashboard has asked whether this person may see it.
pub async fn preview(previewed: Previewed<'_>) -> laravel::Result<Document> {
    let storage = LaravelStore::new();
    let visitors = Visitors::new(&storage, previewed.page.set().clone())
        .await?
        .ok_or(Error::NotFound)?;
    let tag = &previewed.post.language;
    let language = words(tag);
    let date = day(language, Some(previewed.at)).filter(|_| previewed.post.post_type != "page");
    let (rendered, picture) = pictured(
        previewed.page,
        previewed.picture,
        (previewed.pictures, previewed.icons),
        visitors.design().styles(),
        language,
    );
    let frame = frame(Who::Like(&Viewer::Visitor), &visitors, tag, None, None).await?;
    Document::new(
        "entry",
        language,
        visitors.design(),
        frame.has_more,
        &rendered,
        data! {
            frame, title => previewed.title, date, html => rendered.html, picture,
            is_built => previewed.page.is_built(), has_title => previewed.page.has_title(),
            preview => data! {
                note => previewed.note, language => previewed.language, text => previewed.back.0,
                href => previewed.back.1,
            },
        },
    )
}

/// A working copy in the site's look, for the frame where somebody builds it: each element says which it is.
pub async fn canvas(entry: &EntryView, at: Timestamp, language: &str) -> laravel::Result<Document> {
    let storage = LaravelStore::new();
    let visitors = Visitors::new(&storage, entry.page.set().clone())
        .await?
        .ok_or(Error::NotFound)?;
    let tag = &entry.post.language;
    let words = words(tag);
    let look = Look {
        stop: None,
        ids: true,
        language: words.tag(),
        styles: visitors.design().styles(),
        icons: &entry.icons,
        ..Look::plain(&entry.pictures)
    };
    let picture = top_picture(&entry.fields).map(|main| picture_html(&main, &look, "main", true));
    let is_page = entry.post.post_type == "page";
    let rendered = entry.page.render(&look);
    let frame = frame(Who::Like(&Viewer::Visitor), &visitors, tag, None, None).await?;
    Document::new(
        "entry",
        words,
        visitors.design(),
        frame.has_more,
        &rendered,
        data! {
            frame, title => entry.title, date => day(words, Some(at)).filter(|_| !is_page),
            html => rendered.html, picture => picture.unwrap_or_default(),
            is_built => entry.page.is_built(), has_title => entry.page.has_title(),
            // Nothing for search engines, and no line above the page.
            preview => data! { note => "", language },
        },
    )
}

async fn newest(
    request: &Request,
    visitors: &Visitors<'_, LaravelStore>,
    tag: &LanguageTag,
) -> laravel::Result<Response> {
    let older = asked_older(request);
    let found = match visitors.newest(tag, older.as_deref(), POSTS).await {
        Ok(found) => found,
        Err(Error::NotFound) => return not_found(request, visitors.elements().clone()).await,
        Err(error) => return Err(error.into()),
    };
    if found.posts.is_empty() && older.is_none() && !visitors.has_pages(tag).await? {
        return start::show();
    }
    let posts = visitors.posts(tag).unwrap_or_else(|| "/".into());
    let here = older.is_none().then_some(posts.as_str());
    let frame = frame(Who::Asks(request), visitors, tag, here, None).await?;
    let made_for = frame.made_for;
    let posts = encoded(&posts);
    let is_list = posts != frame.home;
    let path = match &older {
        Some(older) => older_at(&posts, older),
        None => posts.clone(),
    };
    let page = Document::new(
        "front",
        words(tag),
        visitors.design(),
        frame.has_more,
        &Rendered::default(),
        data! {
            canonical => whole(&path), is_first => older.is_none() && !is_list, is_older => older.is_some(), is_list,
            posts => listed(&found.posts, tag), older => found.older.map(|older| older_at(&posts, &older)),
            newest => posts, frame,
        },
    )?;
    Ok(cached(request, page, StatusCode::OK, made_for))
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
    /// Who sees it so.
    pub viewer: &'a Viewer,
    /// Those who see something else, with the address of the page for each, and whether it's the one that is shown. Empty
    /// when everyone sees the same.
    pub viewers: &'a [(String, String, bool)],
    /// What is said in front of them.
    pub seen_by: &'a str,
    /// The same as of [`Previewed`].
    pub note: &'a str,
    pub back: (&'a str, &'a str),
    pub language: &'a str,
}

/// The front page with the draft of a menu. The dashboard has asked whether this person may see it.
pub async fn preview_menu(previewed: PreviewedMenu<'_>, elements: Elements) -> laravel::Result<Document> {
    let storage = LaravelStore::new();
    let visitors = Visitors::new(&storage, elements).await?.ok_or(Error::NotFound)?;
    let tag = previewed.tag;
    let instead = Some((previewed.location, previewed.items));
    let here = visitors.front(tag);
    let mut frame = frame(Who::Like(previewed.viewer), &visitors, tag, here.as_deref(), instead).await?;
    frame.has_more |= !previewed.viewers.is_empty();
    let preview = data! {
        viewers => previewed.viewers, seen_by => previewed.seen_by,
        note => previewed.note, language => previewed.language, text => previewed.back.0,
        href => previewed.back.1,
    };
    let front = here
        .as_deref()
        .unwrap_or("/")
        .split('/')
        .filter(|part| !part.is_empty());
    let front: Vec<String> = front.map(str::to_owned).collect();
    if let At::Entry(shown) = visitors.at(&front).await? {
        return entry_in(&visitors, &shown, frame, Vec::new(), Some(preview));
    }
    let found = visitors.newest(tag, None, POSTS).await?;
    Document::new(
        "front",
        words(tag),
        visitors.design(),
        frame.has_more,
        &Rendered::default(),
        data! {
            is_first => true, posts => listed(&found.posts, tag), frame, preview,
        },
    )
}

/// Nothing visitors can see is here, whatever the reason.
async fn not_found(request: &Request, elements: Elements) -> laravel::Result<Response> {
    let storage = LaravelStore::new();
    let Some(visitors) = Visitors::new(&storage, elements).await? else {
        return start::not_found();
    };
    let tag = visitors.main().clone();
    let frame = frame(Who::Asks(request), &visitors, &tag, None, None).await?;
    let made_for = frame.made_for;
    let page = Document::new(
        "not-found",
        words(&tag),
        visitors.design(),
        frame.has_more,
        &Rendered::default(),
        data! { frame },
    )?;
    Ok(cached(request, page, StatusCode::NOT_FOUND, made_for))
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
