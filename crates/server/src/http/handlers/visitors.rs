//! What visitors get: the front page, which is the newest posts or a page (record 0017), and each published entry at its
//! address (record 0006, step 4).
//!
//! These pages have no session and set no cookies, run no scripts, and ask nobody else for anything. They are the same for
//! everyone, unless a menu has items that only some may see. Then the server looks who asks, and what it makes for somebody
//! who is signed in is never stored for anyone else (record 0013, Decision 42). What isn't published answers exactly
//! like an address that never was.

mod document;
mod head;
mod menu;
mod programs;

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use componentor_core::content::menu::{LOCATIONS, Viewer};
use componentor_core::content::template::{self, Part, Spot};
use componentor_core::content::{MenuItem, Post};
use componentor_core::operations::{EntryView, Host as _};
use componentor_core::page::{
    Content, Elements, EntryList, Fetch, Given, Icons, Look, NamedStyles, Page, Pictures, Placed, Rendered, Site,
    SiteLink, Together, Value, Values, picture_html,
};
use componentor_core::visitors::{
    At, Link, Newest, OtherVersion, Parts, Shown, Visitors, Wanted, Wording, is_place, top_picture,
};
use componentor_core::{Error, Id, LanguageTag, Timestamp};
use componentor_store_laravel::LaravelStore;
use fluent_bundle::FluentArgs;
use laravel::config::config;
use laravel::http::Method;
use laravel::prelude::*;
use laravel::view::ViewData;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use serde::Serialize;
use serde_json::{Map, Value as Json, json};

pub use document::Document;
use head::Head;
pub use head::Told;

use super::start;
use crate::api::ServerHost;
use crate::changes::SystemRandom;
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
        Ok(_) if is_read && programs::is_one(path) => programs::answer(&request, path, host.elements()).await,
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
            entry(request, &visitors, &shown).await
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
        // It isn't kept by any cache, so an address that somebody else takes is theirs at once.
        Ok(At::Moved(address)) => Ok(moved(&encoded(&address))),
        Err(Error::NotFound) => not_found(request, elements).await,
        Err(error) => Err(error.into()),
    }
}

/// Where a list goes on, by the address. On an entry, one that is no place is as good as none.
fn older(request: &Request) -> Option<String> {
    asked_older(request).filter(|place| is_place(place))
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

/// Whether a page is there, and whether search engines may show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shows {
    /// It's for everyone, also for search engines.
    Everyone,
    /// Search engines are asked to leave it out.
    People,
    /// There's nothing here.
    Nothing,
}

impl Shows {
    const fn on_a_page(is_hidden: bool) -> Self {
        if is_hidden { Self::People } else { Self::Everyone }
    }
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
fn cached(request: &Request, page: Document, shows: Shows, made_for: MadeFor) -> Response {
    let Document { html, policy } = page;
    let answer = kept(
        request,
        html,
        "text/html; charset=utf-8",
        shows,
        made_for != MadeFor::OneUser,
    );
    let answer = answer
        .with_header("content-security-policy", policy)
        .with_header("referrer-policy", "strict-origin-when-cross-origin");
    match made_for {
        MadeFor::Everyone => answer,
        MadeFor::Visitors => answer.with_header("vary", "Cookie"),
        MadeFor::OneUser => answer
            .with_header("cache-control", "private, no-store")
            .with_header("vary", "Cookie"),
    }
}

/// The same for any text, such as a list for programs.
fn kept(request: &Request, text: String, content_type: &'static str, shows: Shows, may_be_kept: bool) -> Response {
    // Weak, because compression changes the bytes and not what they say.
    let tag = format!("W/\"{:016x}\"", hash(&text));
    let is_there = shows != Shows::Nothing;
    let has_it = is_there
        && may_be_kept
        && request
            .header("if-none-match")
            .is_some_and(|tags| tags.split(',').any(|known| known.trim() == tag));
    let headers = [
        ("x-content-type-options", "nosniff"),
        ("cache-control", "public, no-cache"),
        ("content-type", content_type),
    ];
    let status = if is_there {
        StatusCode::OK
    } else {
        StatusCode::NOT_FOUND
    };
    let response = if has_it {
        StatusCode::NOT_MODIFIED.with_headers(headers).into_response()
    } else {
        text.with_status(status).with_headers(headers).into_response()
    };
    let response = if is_there && may_be_kept {
        response.with_header("etag", tag)
    } else {
        response
    };
    match shows {
        Shows::Everyone => response,
        Shows::People | Shows::Nothing => response.with_header("x-robots-tag", "noindex"),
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
    /// The parts that the site has made itself, as HTML.
    built: Built,
    has_parts: bool,
    /// Whether what is between the header and the footer is a template too.
    has_main: bool,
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

#[derive(Debug, Default, Serialize)]
struct Built {
    header: Option<String>,
    footer: Option<String>,
    /// Around the content, or in its place on the front page and where nothing is found.
    main: Option<String>,
    /// Whether that has a heading of the first level.
    has_title: bool,
    /// Whether the header stays at the top of the window.
    stays: bool,
}

/// The draft that somebody looks at, in the place of what visitors have.
#[derive(Debug, Clone, Copy, Default)]
struct Instead<'a> {
    menu: Option<PreviewedMenu<'a>>,
    part: Option<PreviewedPart<'a>>,
}

/// The draft of a menu.
#[derive(Debug, Clone, Copy)]
pub struct PreviewedMenu<'a> {
    pub id: Id,
    pub items: &'a [MenuItem],
    /// The place it's shown in.
    pub location: &'a str,
}

/// The draft of a template.
#[derive(Debug, Clone, Copy)]
pub struct PreviewedPart<'a> {
    pub part: Part,
    pub page: &'a Page,
    pub pictures: &'a Pictures,
    pub icons: &'a Icons,
    /// The fields of the template.
    pub fields: &'a Map<String, Json>,
}

/// What is shown, for what is around it.
struct Scene<'a> {
    tag: &'a LanguageTag,
    spot: Spot,
    /// The address of this page, if it has one.
    here: Option<&'a str>,
    /// The entry that it's about.
    about: Option<&'a Post>,
    /// Its content, which can show menus and lists too.
    page: Option<&'a Page>,
    /// The other languages that it's in, with the addresses there.
    versions: Vec<(LanguageTag, String)>,
    /// Where a list goes on.
    older: Option<&'a str>,
    /// The address that it goes on at, when that isn't `here`.
    goes_on_at: Option<&'a str>,
}

impl<'a> Scene<'a> {
    /// The newest posts.
    fn posts(visitors: &Visitors<'_, LaravelStore>, tag: &'a LanguageTag, here: Option<&'a str>) -> Self {
        let spot = visitors.spot_of_posts(tag);
        let others = visitors.fronts(tag);
        let versions = others.filter_map(|(tag, _, front)| {
            // From the front page to the front page, and from the posts to the posts.
            let address = if spot == Spot::Posts {
                visitors.posts(tag)?
            } else {
                front
            };
            Some((tag.clone(), address))
        });
        Self {
            tag,
            versions: versions.collect(),
            spot,
            here,
            about: None,
            page: None,
            older: None,
            goes_on_at: None,
        }
    }

    fn entry(visitors: &Visitors<'_, LaravelStore>, post: &'a Post, page: &'a Page) -> Self {
        Self {
            tag: &post.language,
            spot: visitors.spot(post),
            here: None,
            about: Some(post),
            page: Some(page),
            versions: Vec::new(),
            older: None,
            goes_on_at: None,
        }
    }
}

/// What somebody is building, where a page is drawn for that.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Building {
    /// The page itself.
    Page,
    /// The template in [`Instead`].
    Part,
}

/// Everything around the content of a page, before any of it is HTML.
struct Around {
    frame: Frame,
    parts: Parts,
    site: Site,
    given: Given,
    /// The pictures that only the values of entries have.
    more: Pictures,
}

async fn around(
    who: Who<'_>,
    visitors: &Visitors<'_, LaravelStore>,
    scene: &Scene<'_>,
    instead: Instead<'_>,
) -> laravel::Result<Around> {
    let tag = scene.tag;
    let parts = visitors.parts(tag, &scene.spot).await?;
    let here = scene.here.map(encoded);
    let pages = parts.all().map(|shown| &shown.page);
    let pages: Vec<&Page> = pages
        .chain(scene.page)
        .chain(instead.part.map(|part| part.page))
        .collect();
    // The usual header and footer have a menu each. A template has those that its elements name.
    let is_usual = |part: Part| parts.get(part).is_none() && instead.part.is_none_or(|draft| draft.part != part);
    let mut names: BTreeSet<&str> = pages.iter().flat_map(|page| page.menu_names()).collect();
    names.extend(is_usual(Part::Header).then_some("header"));
    names.extend(is_usual(Part::Footer).then_some("footer"));
    let draft = instead.menu.map(|menu| (menu.id, menu.items, menu.location));
    let Menus {
        links: mut menus,
        pictures,
        made_for,
    } = menus_for(who, visitors, tag, &names, draft).await?;
    let site = site_of(visitors, tag, here.as_deref(), &menus).await?;
    let on = scene.goes_on_at.map(encoded).or_else(|| here.clone());
    let on = on.as_deref().unwrap_or(&site.home);
    let (mut given, mut more) = given(visitors, scene, pages, None, false, on).await?;
    given.languages = scene
        .versions
        .iter()
        .map(|(tag, address)| SiteLink {
            name: visitors.name_of(tag).unwrap_or_else(|| tag.as_str()).to_owned(),
            href: encoded(address),
            tag: tag.to_string(),
            ..SiteLink::default()
        })
        .collect();
    let mut usual = |part| menus.remove(part);
    let header = usual("header").filter(|_| is_usual(Part::Header));
    let header = header.map(|links| menu::Shown::header(links, &pictures, here.as_deref(), words(tag)));
    let footer = usual("footer").filter(|_| is_usual(Part::Footer));
    let footer = footer.map(|links| menu::Shown::footer(links, here.as_deref(), words(tag)));
    more.extend(pictures);
    let is_plain = [&header, &footer].into_iter().flatten().all(menu::Shown::is_plain);
    let frame = Frame {
        language: tag.as_str().to_owned(),
        direction: if tag.is_right_to_left() { "rtl" } else { "ltr" },
        site: site.name.clone(),
        home: site.home.clone(),
        header,
        footer,
        colors: visitors.design().page_color(),
        built: Built::default(),
        has_parts: false,
        has_main: false,
        has_more: !is_plain,
        made_for,
    };
    Ok(Around {
        frame,
        parts,
        site,
        given,
        more,
    })
}

/// Some menus, as whoever asks sees them.
struct Menus {
    links: BTreeMap<String, Vec<Link>>,
    /// Those of their panels.
    pictures: Pictures,
    made_for: MadeFor,
}

/// The menus with these names: a place, or the id of one. `draft` is one that somebody previews: its id, its items, and the
/// place it's shown in.
async fn menus_for(
    who: Who<'_>,
    visitors: &Visitors<'_, LaravelStore>,
    tag: &LanguageTag,
    names: &BTreeSet<&str>,
    draft: Option<(Id, &[MenuItem], &str)>,
) -> laravel::Result<Menus> {
    let trees = visitors.trees(tag, names, draft).await?;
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
    let (mut links, pictures) = visitors.menus(tag, trees, &viewer).await?;
    if let Some(address) = posts {
        let header = links.entry("header".to_owned()).or_default();
        header.push(menu::posts(address, words(tag)));
    }
    Ok(Menus {
        links,
        pictures,
        made_for,
    })
}

/// The values and the lists that these pages show. With `lists`, only those. With `all`, every value there is.
async fn given(
    visitors: &Visitors<'_, LaravelStore>,
    scene: &Scene<'_>,
    pages: Vec<&Page>,
    lists: Option<Vec<EntryList>>,
    all: bool,
    here: &str,
) -> laravel::Result<(Given, Pictures)> {
    let language = words(scene.tag);
    let wanted = Wanted {
        tag: scene.tag,
        about: scene.about,
        address: scene.here,
        pages,
        lists,
        all,
        after: scene.older,
        here,
        wording: Wording {
            day: &|at| day(language, Some(at)).map(|(_, day)| day),
            date: &|date| language.date(date),
            number: &|number| language.number(number),
            link: &encoded,
        },
    };
    Ok(visitors.given(&wanted).await?)
}

/// What a page can show of its site, with these menus.
async fn site_of(
    visitors: &Visitors<'_, LaravelStore>,
    tag: &LanguageTag,
    here: Option<&str>,
    menus: &BTreeMap<String, Vec<Link>>,
) -> laravel::Result<Site> {
    let links = |(name, links): (&String, &Vec<Link>)| (name.clone(), menu::links(links, here));
    Ok(Site {
        name: site::title().await?,
        home: encoded(&visitors.front(tag).unwrap_or_else(|| "/".into())),
        menus: menus.iter().map(links).collect(),
    })
}

impl Around {
    /// Whether there's a template between the header and the footer.
    const fn has_main(&self, instead: Instead<'_>) -> bool {
        self.parts.main.is_some() || matches!(instead.part, Some(part) if part.part.is_main())
    }

    /// The content of the page as HTML, if it's made of elements, with the CSS of everything that is. The parts around it are in
    /// the frame after this.
    fn draw(
        &mut self,
        content: Option<(&Page, Look<'_>)>,
        styles: &NamedStyles,
        instead: Instead<'_>,
        building: Option<Building>,
    ) -> Rendered {
        let language = Language::preferred(&self.frame.language);
        let stop = stop(language);
        let (site, parts, given) = (&self.site, &self.parts, &self.given);
        // What is above and below is about the site, and not about what is between.
        let of_site = Given {
            languages: given.languages.clone(),
            lists: given.lists.clone(),
            ..Given::default()
        };
        let chosen = |part: Part| {
            let live = parts.get(part).filter(|live| Part::of(&live.post.fields) == Some(part));
            let draft = instead.part.filter(|draft| draft.part == part);
            let (page, pictures, icons) = match (draft, live) {
                (Some(draft), _) => (draft.page, draft.pictures, draft.icons),
                (None, Some(live)) => (&live.page, &live.pictures, &live.icons),
                (None, None) => return None,
            };
            let mut pictures = pictures.clone();
            pictures.extend(self.more.clone());
            let ids = building == Some(Building::Part) && draft.is_some();
            Some((page, pictures, icons, ids))
        };
        let main = [Part::Single, Part::List, Part::NotFound].into_iter();
        let main = main
            .clone()
            .find(|part| instead.part.is_some_and(|draft| draft.part == *part))
            .or_else(|| {
                let live = parts.main.as_ref()?;
                Part::of(&live.post.fields)
            });
        let (header, main, footer) = (chosen(Part::Header), main.and_then(chosen), chosen(Part::Footer));
        let look = |pictures, icons, ids: bool, given| Look {
            icons,
            sizes: SIZES,
            stop: (!ids).then_some(stop.as_str()),
            first_at_once: false,
            ids,
            language: language.tag(),
            styles,
            site,
            given,
            ..Look::plain(pictures)
        };
        let mut built = Built::default();
        let own = content.as_ref().map(|(page, look)| {
            let mut pictures = look.pictures.clone();
            pictures.extend(self.more.clone());
            (*page, *look, pictures)
        });
        let own_given = Given {
            content: None,
            ..given.clone()
        };
        let (html, inside);
        let mut together = Together::default();
        built.header = header
            .as_ref()
            .map(|(page, pictures, icons, ids)| together.add(page, look(pictures, icons, *ids, &of_site)));
        html = own.as_ref().map(|(page, own, pictures)| {
            let look = Look {
                site,
                pictures,
                given: &own_given,
                first_at_once: own.first_at_once && main.is_none(),
                ..*own
            };
            together.add(page, look)
        });
        let is_edited = building == Some(Building::Page);
        inside = Given {
            content: match (&html, &own) {
                (Some(html), Some((page, ..))) => Some(Content {
                    html: html.clone(),
                    is_built: page.is_built(),
                    is_edited,
                    // Where somebody builds, the script of the page shows the one of the two that counts.
                    has_title: !is_edited && page.has_title(),
                }),
                _ => given.content.clone(),
            },
            ..given.clone()
        };
        built.main = main.as_ref().map(|(page, pictures, icons, ids)| {
            let look = Look {
                first_at_once: true,
                ..look(pictures, icons, *ids, &inside)
            };
            together.add(page, look)
        });
        // A template without the content has no place to build it in.
        built.main = built.main.filter(|main| !is_edited || main.contains(" data-page"));
        built.has_title = built.main.as_ref().is_some_and(|main| main.contains("<h1"));
        built.footer = footer
            .as_ref()
            .map(|(page, pictures, icons, ids)| together.add(page, look(pictures, icons, *ids, &of_site)));
        let mut rendered = together.finish();
        rendered.html = html.unwrap_or_default();
        built.stays = match (instead.part, &parts.header) {
            (Some(draft), _) if draft.part == Part::Header => template::stays(draft.fields),
            (_, live) => live.as_ref().is_some_and(|live| template::stays(&live.post.fields)),
        };
        if let Some((page, pictures, icons, ids)) = header.as_ref().filter(|_| built.stays) {
            rendered
                .css
                .push_str(&page.room_above(&look(pictures, icons, *ids, &of_site)));
        }
        self.frame.has_parts = built.header.is_some() || built.footer.is_some();
        self.frame.has_main = built.main.is_some();
        self.frame.built = built;
        rendered
    }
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

/// The look of the content of an entry, and the main picture above it.
fn pictured<'a>(
    main: Option<Placed<'_>>,
    (pictures, icons): (&'a Pictures, &'a Icons),
    styles: &'a NamedStyles,
    language: Language,
    stop: Option<&'a str>,
) -> (Look<'a>, String) {
    let mut look = Look {
        icons,
        sizes: SIZES,
        stop,
        language: language.tag(),
        styles,
        ..Look::plain(pictures)
    };
    let main = main
        .map(|main| picture_html(&main, &look, "main", Fetch::First))
        .unwrap_or_default();
    look.first_at_once = main.is_empty();
    (look, main)
}

/// What the button says that stops a moving picture.
fn stop(language: Language) -> String {
    language.text("picture-stop", &FluentArgs::new()).unwrap_or_default()
}

/// One entry in the site's look.
async fn entry(request: &Request, visitors: &Visitors<'_, LaravelStore>, shown: &Shown) -> laravel::Result<Response> {
    let older = older(request);
    let versions = visitors.versions(&shown.post).await?;
    let scene = Scene {
        here: Some(&shown.address),
        versions: by_address(&versions),
        older: older.as_deref(),
        ..Scene::entry(visitors, &shown.post, &shown.page)
    };
    let instead = Instead::default();
    let around = around(Who::Asks(request), visitors, &scene, instead).await?;
    // The older posts were here before somebody chose a page, unless there's a list on it that goes on here.
    if let (true, true, Some(older)) = (
        visitors.is_front(&shown.post),
        around.given.lists.is_empty(),
        asked_older(request),
    ) {
        let posts = visitors.posts(&shown.post.language).unwrap_or_default();
        return Ok(moved(&older_at(&encoded(&posts), &older)));
    }
    let made_for = around.frame.made_for;
    let head = Head::of_entry(visitors, shown, &versions, &around.frame.site).await?;
    let page = entry_in(
        visitors,
        shown,
        around,
        &scene.versions,
        instead,
        Seen::ByVisitors(head),
    )?;
    let is_hidden = shown.is_hidden() || visitors.search().hidden;
    Ok(cached(request, page, Shows::on_a_page(is_hidden), made_for))
}

/// The other languages of an entry, with its address there. Visitors find those that search engines don't, too.
fn by_address(versions: &[OtherVersion]) -> Vec<(LanguageTag, String)> {
    let versions = versions.iter();
    versions
        .map(|other| (other.language.clone(), other.address.clone()))
        .collect()
}

/// Who looks at an entry.
enum Seen {
    /// Visitors, and those who show links to it.
    ByVisitors(Head),
    /// Somebody who builds it or what is around it, or looks at how it will be. A preview says so above it.
    Before(Option<Building>, Option<ViewData>),
}

/// One entry with what is around it.
fn entry_in(
    visitors: &Visitors<'_, LaravelStore>,
    shown: &Shown,
    mut around: Around,
    versions: &[(LanguageTag, String)],
    instead: Instead<'_>,
    seen: Seen,
) -> laravel::Result<Document> {
    let (head, building, preview) = match seen {
        Seen::ByVisitors(head) => (Some(head), None, None),
        Seen::Before(building, preview) => (None, building, preview),
    };
    let language = words(&shown.post.language);
    // A page is about something that lasts. Everything else has a date.
    let date = day(language, shown.post.published_at).filter(|_| shown.post.post_type != "page");
    let (stop, styles) = (stop(language), visitors.design().styles());
    let (look, picture) = pictured(
        top_picture(&shown.post.fields),
        (&shown.pictures, &shown.icons),
        styles,
        language,
        building.is_none().then_some(stop.as_str()),
    );
    let rendered = around.draw(Some((&shown.page, look)), styles, instead, building);
    let is_built = around.frame.has_main || shown.page.is_built();
    let mut others = Vec::new();
    for (tag, address) in versions.iter().filter(|_| preview.is_none()) {
        others.push(data! { tag => tag.as_str(), name => visitors.name_of(tag), href => encoded(address) });
    }
    let edits = instead
        .part
        .filter(|_| building.is_some())
        .map(|part| part.part.as_str());
    let frame = around.frame;
    Document::new(
        "entry",
        language,
        visitors.design(),
        frame.has_more,
        &rendered,
        data! {
            frame, head, title => shown.post.title, date, edits, html => rendered.html, picture, versions => others,
            preview, is_built, has_title => shown.page.has_title(),
        },
    )
}

/// A working copy, for someone who may see it.
#[derive(Debug, Clone, Copy)]
pub struct Previewed<'a> {
    pub post: &'a Post,
    pub title: &'a str,
    /// Its fields as they are in the draft.
    pub fields: &'a Map<String, Json>,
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
    let language = words(&previewed.post.language);
    let date = day(language, Some(previewed.at)).filter(|_| previewed.post.post_type != "page");
    let (stop, styles) = (stop(language), visitors.design().styles());
    let (look, picture) = pictured(
        previewed.picture,
        (previewed.pictures, previewed.icons),
        styles,
        language,
        Some(&stop),
    );
    let instead = Instead::default();
    // What the draft says is what its templates show.
    let post = Post {
        title: previewed.title.to_owned(),
        published_at: Some(previewed.at),
        fields: previewed.fields.clone(),
        ..previewed.post.clone()
    };
    let scene = Scene {
        versions: by_address(&visitors.versions(&post).await?),
        ..Scene::entry(&visitors, &post, previewed.page)
    };
    let mut around = around(Who::Like(&Viewer::Visitor), &visitors, &scene, instead).await?;
    let rendered = around.draw(Some((previewed.page, look)), styles, instead, None);
    let is_built = around.frame.has_main || previewed.page.is_built();
    let frame = around.frame;
    Document::new(
        "entry",
        language,
        visitors.design(),
        frame.has_more,
        &rendered,
        data! {
            frame, title => previewed.title, date, html => rendered.html, picture,
            is_built => is_built, has_title => previewed.page.has_title(),
            preview => data! {
                note => previewed.note, language => previewed.language, text => previewed.back.0,
                href => previewed.back.1,
            },
        },
    )
}

/// What a page in this language can show of its site, for the core in the browser, and the pictures of the menus: with every
/// menu in `menus` too, because somebody can choose another one there. It's what somebody sees who isn't signed in.
pub async fn site_for_building(
    tag: &LanguageTag,
    menus: BTreeSet<Id>,
    elements: Elements,
) -> laravel::Result<(Site, Pictures)> {
    let storage = LaravelStore::new();
    let visitors = Visitors::new(&storage, elements).await?.ok_or(Error::NotFound)?;
    let ids: Vec<String> = menus.iter().map(ToString::to_string).collect();
    let places = LOCATIONS.iter().map(|location| location.name);
    let names = ids.iter().map(String::as_str).chain(places).collect();
    let menus = menus_for(Who::Like(&Viewer::Visitor), &visitors, tag, &names, None).await?;
    Ok((site_of(&visitors, tag, None, &menus.links).await?, menus.pictures))
}

/// What a page can show of its entry and of others, for the core in the browser: every value, because somebody can choose
/// another one there. With `lists`, only what those have.
pub async fn given_for_building(
    entry: &EntryView,
    lists: Option<Vec<EntryList>>,
    at: Timestamp,
) -> laravel::Result<Json> {
    let storage = LaravelStore::new();
    let visitors = Visitors::new(&storage, entry.page.set().clone())
        .await?
        .ok_or(Error::NotFound)?;
    let tag = &entry.post.language;
    let example = example(&visitors, tag, &entry.fields).await?;
    let draft = draft_of(entry, at);
    let scene = match (&example, Part::of(&entry.fields)) {
        (_, None) => Scene::entry(&visitors, &draft, &entry.page),
        (Some(Example::Found(shown)), Some(_)) => Scene {
            here: Some(&shown.address),
            versions: by_address(&visitors.versions(&shown.post).await?),
            ..Scene::entry(&visitors, &shown.post, &shown.page)
        },
        _ => Scene::posts(&visitors, tag, None),
    };
    let home = encoded(&visitors.front(tag).unwrap_or_else(|| "/".into()));
    let (mut given, mut pictures) = given(&visitors, &scene, vec![&entry.page], lists, true, &home).await?;
    match &example {
        Some(Example::Found(shown)) => {
            let language = words(tag);
            let mut all = shown.pictures.clone();
            all.extend(pictures);
            pictures = all;
            let look = Look {
                icons: &shown.icons,
                stop: None,
                language: language.tag(),
                styles: visitors.design().styles(),
                ..Look::plain(&pictures)
            };
            given.content = Some(Content {
                html: shown.page.to_html(&look),
                is_built: shown.page.is_built(),
                has_title: shown.page.has_title(),
                ..Content::default()
            });
        }
        Some(Example::MadeUp(made_up)) => {
            given.entry.clone_from(&made_up.entry);
            given.content.clone_from(&made_up.content);
        }
        None => {}
    }
    given.languages = around(Who::Like(&Viewer::Visitor), &visitors, &scene, Instead::default())
        .await?
        .given
        .languages;
    given.example = Some(made_up(words(tag)));
    Ok(json!({ "given": given.to_json(), "pictures": pictures.to_json(false) }))
}

/// What a template is shown around where somebody builds it.
enum Example {
    Found(Box<Shown>),
    /// There's nothing yet that it could be around.
    MadeUp(Box<Given>),
}

/// `None` for a page, and for a template that isn't around an entry.
async fn example(
    visitors: &Visitors<'_, LaravelStore>,
    tag: &LanguageTag,
    fields: &Map<String, Json>,
) -> laravel::Result<Option<Example>> {
    if Part::of(fields) != Some(Part::Single) {
        return Ok(None);
    }
    if let Some(shown) = visitors.example(tag, fields).await? {
        return Ok(Some(Example::Found(Box::new(shown))));
    }
    let text = words(tag)
        .text("site-example-text", &FluentArgs::new())
        .unwrap_or_default();
    let page = json!({ "root": [{ "type": "core/paragraph", "props": { "text": text } }] });
    let page = Page::from_new_json(&page, visitors.elements(), &SystemRandom)?;
    Ok(Some(Example::MadeUp(Box::new(Given {
        entry: Some(made_up(words(tag))),
        content: Some(Content {
            html: page.to_html(&Look::plain(&Pictures::default())),
            ..Content::default()
        }),
        ..Given::default()
    }))))
}

/// An entry that isn't there, to show what one looks like.
fn made_up(language: Language) -> Values {
    let text = |name: &str| Value::Text(language.text(name, &FluentArgs::new()).unwrap_or_default());
    let now = Timestamp::from_unix_millis(laravel::now().timestamp().as_millisecond());
    let date = day(language, Some(now)).map_or_else(String::new, |(_, day)| day);
    let entry = [
        ("entry.title", text("site-example-title")),
        ("entry.start", text("site-example-text")),
        ("entry.author", text("site-example-author")),
        ("entry.date", Value::Text(date)),
        ("entry.link", Value::Link("#".into())),
    ];
    Values(
        entry
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value))
            .collect(),
    )
}

/// The entry with what its draft says.
fn draft_of(entry: &EntryView, at: Timestamp) -> Post {
    Post {
        title: entry.title.clone(),
        published_at: Some(entry.post.published_at.unwrap_or(at)),
        fields: entry.fields.clone(),
        ..entry.post.clone()
    }
}

/// The front page in a language, when it's a page that somebody chose.
async fn chosen_front(visitors: &Visitors<'_, LaravelStore>, tag: &LanguageTag) -> laravel::Result<Option<Shown>> {
    let Some(front) = visitors.front(tag).filter(|_| visitors.front_page(tag).is_some()) else {
        return Ok(None);
    };
    let parts = front.split('/').filter(|part| !part.is_empty());
    let parts: Vec<String> = parts.map(str::to_owned).collect();
    Ok(match visitors.at(&parts).await? {
        At::Entry(shown) => Some(*shown),
        At::Newest(_) | At::Moved(_) => None,
    })
}

/// How the front page is told to search engines in each language, when the site is about what comes with it.
pub async fn fronts_told(elements: Elements, languages: &[(LanguageTag, &str)]) -> laravel::Result<Vec<Told>> {
    let storage = LaravelStore::new();
    let visitors = Visitors::new(&storage, elements).await?.ok_or(Error::NotFound)?;
    let site = site::title().await?;
    let mut all = Vec::new();
    for (tag, of_site) in languages {
        let page = chosen_front(&visitors, tag).await?;
        all.push(page.map_or_else(
            || Told::newest(&site, of_site),
            |page| Told::entry(&visitors, &page, &site, of_site),
        ));
    }
    Ok(all)
}

/// A draft of what is around pages, with what it's shown around: the front page, an entry, or nothing.
async fn draw_part(
    viewer: &Viewer,
    visitors: &Visitors<'_, LaravelStore>,
    tag: &LanguageTag,
    instead: Instead<'_>,
    building: Option<Building>,
    preview: Option<ViewData>,
    says_more: bool,
) -> laravel::Result<Document> {
    let who = Who::Like(viewer);
    let styles = visitors.design().styles();
    let part = instead.part;
    let edits = part.filter(|_| building.is_some()).map(|part| part.part.as_str());
    let mut example = match part {
        Some(part) => example(visitors, tag, part.fields).await?,
        None => None,
    };
    if part.is_none_or(|part| !part.part.is_main()) {
        let front = chosen_front(visitors, tag).await?;
        example = front.map(|shown| Example::Found(Box::new(shown)));
    }
    let language = words(tag);
    if let Some(Example::Found(shown)) = &example {
        let scene = Scene {
            here: Some(&shown.address),
            versions: by_address(&visitors.versions(&shown.post).await?),
            ..Scene::entry(visitors, &shown.post, &shown.page)
        };
        let mut around = around(who, visitors, &scene, instead).await?;
        around.frame.has_more |= says_more;
        if building.is_some() {
            around.given.example = Some(made_up(language));
        }
        return entry_in(
            visitors,
            shown,
            around,
            &scene.versions,
            instead,
            Seen::Before(building, preview),
        );
    }
    let is_missing = part.is_some_and(|part| part.part == Part::NotFound);
    let address = visitors.posts(tag);
    let mut scene = Scene::posts(
        visitors,
        tag,
        address.as_deref().filter(|_| building.is_none() && !is_missing),
    );
    if is_missing {
        scene.spot = Spot::NotFound;
    } else if example.is_some() {
        scene.spot = Spot::Entry("post".into(), None);
    }
    let mut around = around(who, visitors, &scene, instead).await?;
    if let Some(Example::MadeUp(values)) = example {
        around.given.entry = values.entry;
        around.given.content = values.content;
    }
    if building.is_some() {
        around.given.example = Some(made_up(language));
    }
    let posts = if around.has_main(instead) {
        Vec::new()
    } else {
        visitors.newest(tag, None, POSTS).await?.posts
    };
    let rendered = around.draw(None, styles, instead, building);
    let mut frame = around.frame;
    frame.has_more |= says_more;
    let is_built = frame.has_main;
    let has_more = frame.has_more;
    let data = data! { is_first => true, posts => listed(&posts, tag), edits, is_built, frame, preview };
    Document::new("front", language, visitors.design(), has_more, &rendered, data)
}

/// A working copy in the site's look, for the frame where somebody builds it: each element says which it is.
pub async fn canvas(entry: &EntryView, at: Timestamp, language: &str) -> laravel::Result<Document> {
    let storage = LaravelStore::new();
    let visitors = Visitors::new(&storage, entry.page.set().clone())
        .await?
        .ok_or(Error::NotFound)?;
    let tag = &entry.post.language;
    let words = words(tag);
    let styles = visitors.design().styles();
    // Nothing for search engines, and no line above the page.
    let preview = Some(data! { note => "", language });
    if let Some(part) = Part::of(&entry.fields) {
        let instead = Instead {
            part: Some(PreviewedPart {
                part,
                page: &entry.page,
                pictures: &entry.pictures,
                icons: &entry.icons,
                fields: &entry.fields,
            }),
            ..Instead::default()
        };
        let building = Some(Building::Part);
        return draw_part(&Viewer::Visitor, &visitors, tag, instead, building, preview, false).await;
    }
    let look = Look {
        stop: None,
        ids: true,
        language: words.tag(),
        styles,
        icons: &entry.icons,
        ..Look::plain(&entry.pictures)
    };
    let picture = top_picture(&entry.fields).map(|main| picture_html(&main, &look, "main", Fetch::First));
    let is_page = entry.post.post_type == "page";
    let instead = Instead::default();
    let mut draft = draft_of(entry, at);
    if draft.title.trim().is_empty() {
        // Somebody who begins a page sees where its title is.
        draft.title = words.text("no-title", &FluentArgs::new()).unwrap_or_default();
    }
    let scene = Scene {
        versions: by_address(&visitors.versions(&draft).await?),
        ..Scene::entry(&visitors, &draft, &entry.page)
    };
    let mut around = around(Who::Like(&Viewer::Visitor), &visitors, &scene, instead).await?;
    around.given.example = Some(made_up(words));
    let rendered = around.draw(Some((&entry.page, look)), styles, instead, Some(Building::Page));
    let is_built = around.frame.has_main || entry.page.is_built();
    let frame = around.frame;
    Document::new(
        "entry",
        words,
        visitors.design(),
        frame.has_more,
        &rendered,
        data! {
            frame, title => entry.title, title_there => draft.title,
            date => day(words, Some(at)).filter(|_| !is_page),
            html => rendered.html, picture => picture.unwrap_or_default(), edits => "page",
            is_built, has_title => entry.page.has_title(), preview,
        },
    )
}

async fn newest(
    request: &Request,
    visitors: &Visitors<'_, LaravelStore>,
    tag: &LanguageTag,
) -> laravel::Result<Response> {
    let older = asked_older(request);
    if older.as_deref().is_some_and(|place| !is_place(place)) {
        return not_found(request, visitors.elements().clone()).await;
    }
    let posts = visitors.posts(tag).unwrap_or_else(|| "/".into());
    let scene = Scene {
        older: older.as_deref(),
        goes_on_at: Some(&posts),
        ..Scene::posts(visitors, tag, older.is_none().then_some(posts.as_str()))
    };
    let instead = Instead::default();
    let mut around = around(Who::Asks(request), visitors, &scene, instead).await?;
    // A template has lists of its own.
    let has_main = around.has_main(instead);
    let found = if has_main {
        Newest::default()
    } else {
        visitors.newest(tag, older.as_deref(), POSTS).await?
    };
    if found.posts.is_empty() && older.is_none() && !has_main && !visitors.has_pages(tag).await? {
        return start::show();
    }
    let rendered = around.draw(None, visitors.design().styles(), instead, None);
    let frame = around.frame;
    let made_for = frame.made_for;
    let words = words(tag);
    let says = |name| words.text(name, &FluentArgs::new()).unwrap_or_default();
    let name = says("site-posts");
    // The posts in a template are its own. The picture that is shared with the site is the same with one and without.
    let shared = if has_main && older.is_none() {
        visitors.newest(tag, None, POSTS).await?.posts
    } else {
        Vec::new()
    };
    let shared = if has_main { &shared } else { &found.posts };
    let head = Head::of_newest(visitors, tag, shared, older.as_deref(), (&frame.site, &name)).await?;
    let posts = encoded(&posts);
    let is_list = posts != frame.home;
    // For whoever listens, when a template says nothing.
    let title = if older.is_some() {
        Some(says("site-older"))
    } else {
        is_list.then_some(name)
    };
    let page = Document::new(
        "front",
        words,
        visitors.design(),
        frame.has_more,
        &rendered,
        data! {
            head, is_first => older.is_none() && !is_list, is_older => older.is_some(), is_list,
            posts => listed(&found.posts, tag), older => found.older.map(|older| older_at(&posts, &older)),
            newest => posts, title, is_built => frame.has_main, frame,
        },
    )?;
    let shows = Shows::on_a_page(visitors.search().hidden);
    Ok(cached(request, page, shows, made_for))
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
            picture: main
                .map(|main| picture_html(&main, &look, "", if index == 0 { Fetch::First } else { Fetch::Near })),
            title: &shown.post.title,
            href: encoded(&shown.address),
            date: day(words(tag), shown.post.published_at),
            start: shown.description(),
        }
    };
    posts.iter().enumerate().map(one).collect()
}

/// The draft of what is around every page, for someone who may see it.
#[derive(Debug, Clone, Copy)]
pub enum Draft<'a> {
    Menu(PreviewedMenu<'a>),
    Part(PreviewedPart<'a>),
}

/// The front page with a draft around it.
#[derive(Debug, Clone, Copy)]
pub struct PreviewedAround<'a> {
    pub draft: Draft<'a>,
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

/// The front page with the draft. The dashboard has asked whether this person may see it.
pub async fn preview_around(previewed: PreviewedAround<'_>, elements: Elements) -> laravel::Result<Document> {
    let storage = LaravelStore::new();
    let visitors = Visitors::new(&storage, elements).await?.ok_or(Error::NotFound)?;
    let instead = match previewed.draft {
        Draft::Menu(menu) => Instead {
            menu: Some(menu),
            part: None,
        },
        Draft::Part(part) => Instead {
            menu: None,
            part: Some(part),
        },
    };
    let preview = data! {
        viewers => previewed.viewers, seen_by => previewed.seen_by,
        note => previewed.note, language => previewed.language, text => previewed.back.0, href => previewed.back.1,
    };
    let says_more = !previewed.viewers.is_empty();
    draw_part(
        previewed.viewer,
        &visitors,
        previewed.tag,
        instead,
        None,
        Some(preview),
        says_more,
    )
    .await
}

/// The title of a page that isn't there.
fn missing(language: Language) -> String {
    language
        .text("site-missing-title", &FluentArgs::new())
        .unwrap_or_default()
}

/// Nothing visitors can see is here, whatever the reason.
async fn not_found(request: &Request, elements: Elements) -> laravel::Result<Response> {
    let storage = LaravelStore::new();
    let Some(visitors) = Visitors::new(&storage, elements).await? else {
        return start::not_found();
    };
    let tag = visitors.main().clone();
    let instead = Instead::default();
    let scene = Scene {
        spot: Spot::NotFound,
        versions: Vec::new(),
        ..Scene::posts(&visitors, &tag, None)
    };
    let mut around = around(Who::Asks(request), &visitors, &scene, instead).await?;
    let rendered = around.draw(None, visitors.design().styles(), instead, None);
    let frame = around.frame;
    let made_for = frame.made_for;
    let page = Document::new(
        "not-found",
        words(&tag),
        visitors.design(),
        frame.has_more,
        &rendered,
        data! { is_built => frame.has_main, title => missing(words(&tag)), frame },
    )?;
    Ok(cached(request, page, Shows::Nothing, made_for))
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
