//! What plugins have under `/p/<plugin>/` (record 0018, Decision 41): forms that visitors send, and calls from other servers.
//!
//! - **A plugin never gets a cookie,** and gets who is signed in only when it may. Of the headers, it gets only those that an
//!   administrator has seen when they approved it.
//! - **It can't answer with HTML or a script of its own.** A page is only words, in the look of the site.
//! - **A form comes from the site's own pages.** What it asks for is read from the page as everybody can see it, and not from
//!   what the browser sends.
//! - **Strangers can make a function fail,** so that doesn't pause the plugin.
//!
//! What isn't there answers like every other address where nothing is.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use componentor_accounts::http::{is_from_our_pages, with_session_for_api};
use componentor_accounts::rate_limits::{self, Limit};
use componentor_core::content::menu::Viewer;
use componentor_core::content::template::{Part, Spot};
use componentor_core::operations::Host as _;
use componentor_core::page::{Element, Site, Values};
use componentor_core::visitors::Visitors;
use componentor_core::{Error, Id, LanguageTag};
use componentor_plugin_host::Failed;
use componentor_plugin_host::limits::Purpose;
use componentor_plugin_package::{Address, Does, Manifest, Permission, Takes, Text};
use componentor_plugin_sdk::addresses::{Answer, Came, From, Inside, Page, Visitor, What};
use componentor_store_laravel::LaravelStore;
use fluent_bundle::FluentArgs;
use laravel::http::middleware::LimitBody;
use laravel::http::{Method, Next, middleware};
use laravel::prelude::*;
use serde::Serialize;
use serde_json::Value;

use super::changed::entry;
use super::{Asks, Changed, Document, Instead, Scene, Who, around, encoded, other, page_of_plugin, values_of, words};
use crate::api::ServerHost;
use crate::plugins::remembered::Known;
use crate::plugins::set::{How, Ready};
use crate::plugins::{self};
use crate::{people, site};

/// A form or what another server tells, in bytes.
const LARGEST_BODY: usize = 1024 * 1024;
/// Fields that somebody can fill in at once.
const MOST_FIELDS: usize = 500;
/// The most that a page can say.
const LONGEST_LINE: usize = 5_000;
const MOST_LINES: usize = 200;

const FORMS: Limit = Limit::new("plugin-form", 60, Duration::from_mins(10));
/// Whoever sends reports for many sites does so from few addresses.
const CALLS: Limit = Limit::new("plugin-call", 1_200, Duration::from_mins(10));

pub fn routes(route: &mut Router) {
    let group = (LimitBody::bytes(LARGEST_BODY), without_who);
    route.middleware(group).group(|route| {
        route.middleware(with_session_for_api()).group(|route| {
            route.get("/p/{plugin}/{name}", answer);
            route.post("/p/{plugin}/{name}", answer);
        });
    });
}

fn plugin_of(request: &Request) -> Option<Arc<Ready>> {
    let slug = request.path().strip_prefix("/p/")?.split('/').next()?;
    plugins::of(request).plugin(slug).cloned()
}

/// For a plugin that may not know who is signed in, nobody is. Then nothing asks the database for it either.
///
/// A page made of elements isn't asked for from the plugin. It's as all other pages of the site, which have no session around
/// them, and is drawn here: a session would take away the cookies that others have made.
#[middleware]
async fn without_who(mut request: Request, next: Next) -> laravel::Result<Response> {
    let plugin = plugin_of(&request).filter(|plugin| plugin.running().is_some());
    if let Some(plugin) = &plugin
        && matches!(*request.method(), Method::GET | Method::HEAD)
        && let Some(name) = request.path().strip_prefix("/p/")
        && let Some(title) = plugin.manifest().and_then(|manifest| title_of(manifest, name))
    {
        let elements = laravel::resolve::<ServerHost>().await?.elements();
        return page_of_plugin(&request, elements, (name, title)).await;
    }
    if plugin
        .as_ref()
        .is_some_and(|plugin| plugin.may(&Permission::ReadVisitor))
    {
        return Ok(next.run(request).await);
    }
    if let Some(known) = plugin.and_then(|plugin| Known::read(&plugin, request.headers())) {
        request.extensions_mut().insert(known);
    }
    request.headers_mut().remove("cookie");
    let mut response = next.run(request).await;
    response.headers_mut().remove("set-cookie");
    if let Some(cookie) = response
        .extensions_mut()
        .remove::<Remembers>()
        .and_then(|one| one.0.parse().ok())
    {
        response.headers_mut().insert("set-cookie", cookie);
    }
    Ok(response)
}

/// The title of a page that the plugin has here, by its slug and the name of the address.
fn title_of<'a>(manifest: &'a Manifest, name: &str) -> Option<&'a Text> {
    let (_, name) = name.split_once('/')?;
    match &manifest.addresses.get(name)?.does {
        Does::Show(page) => Some(&page.title),
        Does::Ask { .. } => None,
    }
}

/// The cookie for somebody whom the plugin wants to know again.
#[derive(Debug, Clone)]
struct Remembers(String);

/// Why nothing of a form came to the plugin.
#[derive(Debug, Clone, Copy)]
enum No {
    /// The plugin doesn't run, or has failed.
    Away,
    /// The form isn't on the page like this any more.
    Changed,
    Elsewhere,
    Slow,
}

impl No {
    const fn status(self) -> StatusCode {
        match self {
            Self::Away => StatusCode::SERVICE_UNAVAILABLE,
            Self::Changed => StatusCode::CONFLICT,
            Self::Elsewhere => StatusCode::FORBIDDEN,
            Self::Slow => StatusCode::TOO_MANY_REQUESTS,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Away => "away",
            Self::Changed => "changed",
            Self::Elsewhere => "elsewhere",
            Self::Slow => "slow",
        }
    }
}

async fn answer(
    Params((slug, name)): Params<(String, String)>,
    host: Inject<ServerHost>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let set = plugins::of(&request);
    let is_post = request.method() == laravel::http::Method::POST;
    let Some(plugin) = set.plugin(&slug).filter(|plugin| plugin.running().is_some()) else {
        // Somebody may have had the page open since before it was turned off.
        if is_post && (set.plugin(&slug).is_some() || set.own_elements(&slug).is_some()) {
            return refuse(&host, &request, None, No::Away).await;
        }
        return other(host, request).await;
    };
    let address = plugin.manifest().and_then(|manifest| manifest.addresses.get(&name));
    let Some(address) = address else {
        return other(host, request).await;
    };
    let (function, is_form) = match &address.does {
        Does::Ask { function, takes } if is_post || *takes == Takes::Call => (function, *takes == Takes::Form),
        _ => return other(host, request).await,
    };
    let limit = if is_form { FORMS } else { CALLS };
    if rate_limits::attempt(limit, request.ip()).await?.is_err() {
        return match is_form {
            true => refuse(&host, &request, None, No::Slow).await,
            false => Ok(StatusCode::TOO_MANY_REQUESTS
                .with_header("retry-after", "600")
                .into_response()),
        };
    }
    let query = form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes());
    let known = request.extension::<Known>().cloned();
    let known = known.or_else(|| Known::read(plugin, request.headers()));
    let known = match known {
        // A call comes from a server, and not from a visitor.
        _ if !is_form || !plugin.may(&Permission::RememberVisitors) => None,
        Some(known) => Some(known),
        None => Some(Known::new(plugin)?),
    };
    let mut came = Came {
        key: known.as_ref().map(Known::key),
        method: request.method().to_string(),
        query: query.into_owned().collect(),
        language: words_of(&request).to_owned(),
        visitor: who(plugin, &session, &request).await?,
        ..Came::default()
    };
    let mut back = None;
    if is_form {
        if !is_from_a_page_here(&request) {
            return refuse(&host, &request, None, No::Elsewhere).await;
        }
        let Some(fields) = fields(&request) else {
            return refuse(&host, &request, None, No::Changed).await;
        };
        came.fields = fields;
        let from = came.fields.remove("_from").and_then(|all| all.into_iter().next());
        let Some((from, tag, href)) = find(&host, &slug, &name, &from.unwrap_or_default()).await? else {
            return refuse(&host, &request, None, No::Changed).await;
        };
        tag.as_str().clone_into(&mut came.language);
        back = Some((href, from.title.clone()));
        came.from = Some(from);
    } else {
        let Ok(body) = std::str::from_utf8(request.content().map(|body| &body[..]).unwrap_or_default()) else {
            return Ok(StatusCode::BAD_REQUEST.into_response());
        };
        body.clone_into(&mut came.body);
        came.headers = headers(&request, address);
    }
    let how = How {
        is_strangers: true,
        ..How::new(if is_post { Purpose::Saving } else { Purpose::Visitor })
    };
    let input = serde_json::to_value(&came)?;
    let read = |answer: Value| {
        let answer: Answer = serde_json::from_value(answer).map_err(|error| error.to_string())?;
        check(&answer, plugin).map(|()| answer)
    };
    match plugin.ask(how, function, &input, read, |_| {}).await {
        Ok(answer) => {
            let cookie = known.filter(|_| answer.remember).map(|known| known.cookie());
            let mut response = draw(&host, &came.language, back, answer).await?;
            if let Some(cookie) = cookie {
                // Whether the site's own cookies go along is decided outside of this.
                response.extensions_mut().insert(Remembers(cookie.clone()));
                response.headers_mut().append("set-cookie", cookie.parse()?);
            }
            Ok(response)
        }
        Err(why) => {
            if !matches!(why, Failed::Paused(_) | Failed::CannotStart(_)) {
                tracing::warn!(plugin = slug, address = name, %why, "a plugin gave no answer");
            }
            match is_form {
                true => refuse(&host, &request, back, No::Away).await,
                // Whoever sends reports tries again then.
                false => Ok(StatusCode::SERVICE_UNAVAILABLE.into_response()),
            }
        }
    }
}

/// The language that a browser prefers, of those that we have words in.
fn words_of(request: &Request) -> &'static str {
    crate::languages::Language::preferred(request.header("accept-language").unwrap_or_default()).tag()
}

/// Whether a page of this site sent it. Nothing is done for whoever is signed in because of this, so a program may also send
/// it, and can say what it wants.
fn is_from_a_page_here(request: &Request) -> bool {
    if request.header("sec-fetch-site").is_some() {
        return is_from_our_pages(request);
    }
    // Without HTTPS, browsers only say this.
    let Some(origin) = request.header("origin") else {
        return true;
    };
    let whose = origin.split_once("://").map(|(_, host)| host);
    whose.is_some_and(|whose| Some(whose) == request.header("host") || whose == request.host())
}

/// Only a browser that is on one of our pages says who is signed in.
async fn who(plugin: &Ready, session: &Session, request: &Request) -> laravel::Result<Option<Visitor>> {
    if !plugin.may(&Permission::ReadVisitor) || !is_from_our_pages(request) {
        return Ok(None);
    }
    let Some(person) = people::signed_in(session).await? else {
        return Ok(None);
    };
    Ok(people::find(person).await?.map(|person| Visitor {
        id: person.id.to_string(),
        name: person.name,
        email: person.email,
    }))
}

fn fields(request: &Request) -> Option<BTreeMap<String, Vec<String>>> {
    let ty = request.header("content-type")?.split(';').next()?.trim();
    if !ty.eq_ignore_ascii_case("application/x-www-form-urlencoded") {
        return None;
    }
    let mut fields = BTreeMap::<String, Vec<String>>::new();
    let body = request.content().map(|body| &body[..]).unwrap_or_default();
    for (number, (name, value)) in form_urlencoded::parse(body).enumerate() {
        if number == MOST_FIELDS {
            return None;
        }
        fields.entry(name.into_owned()).or_default().push(value.into_owned());
    }
    Some(fields)
}

/// What it's about, and the ones that the plugin has said it needs. The others can say who somebody is or where, and which
/// those are depends on what is in front of the site. One that is there twice isn't told: nobody can say which one counts.
fn headers(request: &Request, address: &Address) -> BTreeMap<String, String> {
    let told = ["content-type"]
        .into_iter()
        .chain(address.headers.iter().map(String::as_str));
    let one = |name: &str| {
        let mut all = request.headers().get_all(name).iter();
        let (value, None) = (all.next()?, all.next()) else {
            return None;
        };
        Some((name.to_owned(), value.to_str().ok()?.to_owned()))
    };
    told.filter_map(one).collect()
}

/// An element as visitors see it: with the values of the entry that it's shown for.
fn with_all_inside(element: &Element, entry: Option<&Values>, site: &Site) -> Inside {
    let inside = element.children();
    Inside {
        id: element.id().to_string(),
        ty: element.ty().to_owned(),
        props: element.settings_with(entry, site),
        inside: inside.map(|one| with_all_inside(one, entry, site)).collect(),
    }
}

/// Where a form says that it was: `<page>/<element>`, or `<page>/<entry>/<element>` for one that is in a list, beside that
/// entry. The page is the id of its entry. In a template it's `<template>@<page>`, and that page can also be a language, for
/// one that is about no entry. What a plugin brings has no id, so it's `~<type>` or `~<plugin>.<address>` there.
#[derive(Debug, PartialEq, Eq)]
struct Place<'a> {
    template: Option<Template>,
    page: Result<Id, LanguageTag>,
    listed: Option<Id>,
    element: &'a str,
}

#[derive(Debug, PartialEq, Eq)]
enum Template {
    /// One that the site has made.
    Own(Id),
    /// One that a plugin brings, by the type that it's around, or by `<plugin>/<address>`.
    Brought(String),
}

impl Template {
    fn read(name: &str) -> Option<Self> {
        match name.strip_prefix('~') {
            Some(name) => Some(Self::Brought(name.replace('.', "/"))),
            None => name.parse().ok().map(Self::Own),
        }
    }
}

impl<'a> Place<'a> {
    fn read(from: &'a str) -> Option<Self> {
        let (page, rest) = from.split_once('/')?;
        let (listed, element) = match rest.split_once('/') {
            Some((listed, element)) => (Some(listed.parse().ok()?), element),
            None => (None, rest),
        };
        let (template, page) = match page.split_once('@') {
            Some((template, page)) => (Some(Template::read(template)?), page),
            None => (None, page),
        };
        let page = match page.parse::<Id>() {
            Ok(id) => Ok(id),
            // Only a template is on a page without an entry.
            Err(_) if template.is_some() => Err(page.parse().ok()?),
            Err(_) => return None,
        };
        Some(Self {
            template,
            page,
            listed,
            element,
        })
    }
}

/// What is there, if visitors can see it.
fn seen<One>(found: Result<One, Error>) -> laravel::Result<Option<One>> {
    match found {
        Ok(one) => Ok(Some(one)),
        Err(Error::NotFound) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// The element with the form, as everybody can see it now, the language, and the address of its page.
async fn find(
    host: &ServerHost,
    slug: &str,
    address: &str,
    from: &str,
) -> laravel::Result<Option<(From, LanguageTag, String)>> {
    let Some(place) = Place::read(from) else {
        return Ok(None);
    };
    let storage = LaravelStore::new();
    let elements = componentor_core::operations::Host::elements(host);
    let Some(visitors) = Visitors::new(&storage, elements).await? else {
        return Ok(None);
    };
    let page = match &place.page {
        Ok(id) => match seen(visitors.with_id(*id).await)? {
            Some(page) => Some(page),
            None => return Ok(None),
        },
        Err(_) => None,
    };
    let tag = match (&page, place.page) {
        (Some(page), _) => page.post.language.clone(),
        (None, Err(tag)) if visitors.front(&tag).is_some() => tag,
        (None, _) => visitors.main().clone(),
    };
    let mut own_page = None;
    let template = match place.template {
        Some(template) => {
            let found = match &template {
                Template::Own(id) => seen(visitors.template_with_id(*id).await)?,
                Template::Brought(name) => {
                    own_page = title_of_page(slug, name, &tag).await?;
                    match (&own_page, &page) {
                        (Some(title), None) => visitors.page_of_plugin(&tag, name, title)?,
                        (None, Some(page)) if page.post.post_type == *name => visitors.usual_around(&tag, name)?,
                        _ => None,
                    }
                }
            };
            let Some(found) = found else { return Ok(None) };
            Some(found)
        }
        None => None,
    };
    let Some(holder) = template.as_ref().or(page.as_ref()) else {
        return Ok(None);
    };
    let goes_there = |ty: &str| {
        let mut forms = visitors.elements().forms_in(slug);
        forms.any(|(one, to)| one == ty && to.contains(&address))
    };
    let mut all = holder.page.elements();
    let Some(element) = all.find(|one| one.id().as_str() == place.element && goes_there(one.ty())) else {
        return Ok(None);
    };
    let listed = match (place.listed, holder.page.list_around(element.id())) {
        // Beside an entry of the kind that its list has.
        (Some(id), Some(list)) => match seen(visitors.with_id(id).await)? {
            Some(listed) if listed.post.post_type == list.ty => Some(listed),
            _ => return Ok(None),
        },
        (None, None) => None,
        _ => return Ok(None),
    };
    let href = match (&page, &own_page, &template) {
        (Some(page), ..) => encoded(&page.address),
        (None, Some(_), Some(shown)) => format!("/p/{}?language={tag}", shown.post.slug),
        _ => encoded(&visitors.front(&tag).unwrap_or_else(|| "/".to_owned())),
    };
    let about = listed.as_ref().or(page.as_ref());
    // What is above and below every page shows nothing of the one that somebody is on.
    let is_of_site = template
        .as_ref()
        .and_then(|template| Part::of(&template.post.fields))
        .is_some_and(|part| !part.is_main());
    let values = match about.filter(|_| listed.is_some() || !is_of_site) {
        Some(about) => values_of(&visitors, about, &holder.page).await?,
        None => None,
    };
    let site = Site {
        name: site::title().await?,
        home: encoded(&visitors.front(&tag).unwrap_or_else(|| "/".to_owned())),
        ..Site::default()
    };
    let from = From {
        entry: about.map(|shown| entry(&shown.post, Some(shown.address.clone()))),
        title: about.map_or_else(
            || own_page.unwrap_or_else(|| site.name.clone()),
            |shown| shown.post.title.clone(),
        ),
        address: href.clone(),
        element: with_all_inside(element, values.as_ref(), &site),
    };
    Ok(Some((from, tag, href)))
}

/// The title of the page that a plugin has at an address of its own. A form there goes only to the same plugin.
async fn title_of_page(slug: &str, name: &str, tag: &LanguageTag) -> laravel::Result<Option<String>> {
    let Some(name) = name.split_once('/').filter(|(of, _)| *of == slug).map(|(_, name)| name) else {
        return Ok(None);
    };
    let set = plugins::here().await?;
    let address = set
        .plugin(slug)
        .and_then(|plugin| plugin.manifest()?.addresses.get(name));
    Ok(match address.map(|address| &address.does) {
        Some(Does::Show(page)) => Some(page.title.in_language(super::words(tag).tag()).to_owned()),
        _ => None,
    })
}

/// Whether the site can say this for a plugin.
fn check(answer: &Answer, plugin: &Ready) -> Result<(), String> {
    let status = answer.status;
    if answer.remember && !plugin.may(&Permission::RememberVisitors) {
        return Err("the plugin isn't allowed `remember-visitors`".to_owned());
    }
    match &answer.what {
        What::Redirect(to) => return goes_to(to, plugin),
        What::Page(Page { title, text, list }) => {
            let mut lines = [title].into_iter().chain(text).chain(list);
            if text.len() + list.len() > MOST_LINES || lines.any(|line| line.chars().count() > LONGEST_LINE) {
                return Err("the page is too long".to_owned());
            }
            if title.trim().is_empty() {
                return Err("the page has no title".to_owned());
            }
        }
        What::Text(_) | What::Json(_) => {}
    }
    if (200..600).contains(&status) && !(300..400).contains(&status) {
        Ok(())
    } else {
        Err(format!("the status {status} can't go with this"))
    }
}

fn goes_to(to: &str, plugin: &Ready) -> Result<(), String> {
    let is_plain = to.len() <= 2_000 && to.bytes().all(|byte| (b'!'..=b'~').contains(&byte) && byte != b'\\');
    if is_plain && to.starts_with('/') && !to.starts_with("//") {
        return Ok(());
    }
    let host = to.strip_prefix("https://").filter(|_| is_plain);
    let host = host.and_then(|rest| rest.split(['/', '?', '#']).next());
    match host {
        Some(host) if plugin.may(&Permission::Network(host.to_owned())) => Ok(()),
        _ => Err("it can't send people there".to_owned()),
    }
}

/// Nothing keeps these, and no search engine shows them.
fn only_once(response: Response) -> Response {
    response
        .with_header("cache-control", "no-store")
        .with_header("x-robots-tag", "noindex")
        .with_header("x-content-type-options", "nosniff")
        .with_header("referrer-policy", "strict-origin-when-cross-origin")
}

async fn draw(
    host: &ServerHost,
    language: &str,
    back: Option<(String, String)>,
    answer: Answer,
) -> laravel::Result<Response> {
    const NOTHING_ELSE: &str = "default-src 'none'; frame-ancestors 'none'; sandbox";
    let status = StatusCode::from_u16(answer.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    Ok(only_once(match answer.what {
        What::Page(page) => return draw_page(host, language, back, status, &page, None).await,
        What::Text(text) => text
            .with_status(status)
            .with_headers([
                ("content-type", "text/plain; charset=utf-8"),
                ("content-security-policy", NOTHING_ELSE),
            ])
            .into_response(),
        What::Json(json) => Json(json)
            .with_status(status)
            .with_header("content-security-policy", NOTHING_ELSE)
            .into_response(),
        // A form stays on this site: its page says so, and browsers hold on to that. So the visitor is told where it goes, and
        // goes there themselves.
        What::Redirect(to) if back.is_some() && to.starts_with("https://") => {
            return draw_way_on(host, language, back, &to).await;
        }
        What::Redirect(to) => Redirect::to(to).status(StatusCode::SEE_OTHER).into_response(),
    }))
}

/// Where the visitor goes on to, outside this site.
#[derive(Debug, Serialize)]
struct On<'a> {
    to: &'a str,
    /// Whose place it is.
    host: &'a str,
}

/// The page that says where it goes on, with the way there.
async fn draw_way_on(
    host: &ServerHost,
    language: &str,
    back: Option<(String, String)>,
    to: &str,
) -> laravel::Result<Response> {
    let whose = to
        .trim_start_matches("https://")
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    let page = {
        let words = crate::languages::Language::preferred(language);
        let about = FluentArgs::from_iter([("host", whose.to_owned())]);
        let text = |name: &str| words.text(name, &about).map_err(laravel::Error::msg);
        Page {
            title: text("site-form-on-title")?,
            text: vec![text("site-form-on-text")?],
            list: Vec::new(),
        }
    };
    draw_page(
        host,
        language,
        back,
        StatusCode::OK,
        &page,
        Some(On { to, host: whose }),
    )
    .await
}

/// A page with words, in the look of the site.
async fn draw_page(
    host: &ServerHost,
    language: &str,
    back: Option<(String, String)>,
    status: StatusCode,
    page: &Page,
    on: Option<On<'_>>,
) -> laravel::Result<Response> {
    let storage = LaravelStore::new();
    let elements = componentor_core::operations::Host::elements(host);
    let Some(visitors) = Visitors::new(&storage, elements).await? else {
        return super::start::not_found();
    };
    let tag = language.parse::<LanguageTag>().ok();
    let tag = tag.filter(|tag| visitors.front(tag).is_some());
    let tag = tag.unwrap_or_else(|| visitors.main().clone());
    let (href, title) = back.unzip();
    // Nothing here says who is signed in, and most plugins may not even know. So the menus are those of any visitor.
    let scene = Scene {
        // It looks like a page of the site.
        spot: Spot::Entry("page".to_owned(), None),
        versions: Vec::new(),
        ..Scene::posts(&visitors, &tag, None)
    };
    let (changed, instead) = (Changed::here().await?, Instead::default());
    let mut around = around(Who::Like(&Viewer::Visitor), &visitors, &changed, &scene, instead).await?;
    // What is around the content of pages would have nothing to be around here.
    around.parts.main = None;
    around.sends_from = Some(tag.to_string());
    let from = (&changed, visitors.elements(), Asks::default());
    let styles = visitors.design().styles();
    let (rendered, _) = around.draw(None, styles, instead, None, from).await?;
    let frame = around.frame;
    let Document { html, policy, .. } = Document::new(
        "plugin",
        words(&tag),
        visitors.design(),
        &frame.beside.clone(),
        &rendered,
        data! {
            title => &page.title, text => &page.text, list => &page.list, back => href, back_to => title, on,
            frame,
        },
    )?;
    Ok(only_once(
        html.with_status(status)
            .with_headers([
                ("content-type", "text/html; charset=utf-8"),
                ("content-security-policy", policy.as_str()),
            ])
            .into_response(),
    ))
}

async fn refuse(
    host: &ServerHost,
    request: &Request,
    back: Option<(String, String)>,
    why: No,
) -> laravel::Result<Response> {
    let tag = words_of(request);
    let language = crate::languages::Language::from_tag(tag).unwrap_or_default();
    let text = |end: &str| {
        let name = format!("site-form-{}-{end}", why.name());
        language.text(&name, &FluentArgs::new()).map_err(laravel::Error::msg)
    };
    let page = Page {
        title: text("title")?,
        text: vec![text("text")?],
        list: Vec::new(),
    };
    draw_page(host, tag, back, why.status(), &page, None).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_headers_that_are_named_are_told() {
        let address = Address {
            does: Does::Ask {
                function: "a".to_owned(),
                takes: Takes::Call,
            },
            headers: ["x-signature", "x-twice", "x-missing"].map(str::to_owned).into(),
        };
        let mut request = http::Request::post("/p/shop/paid");
        for (name, value) in [
            ("Content-Type", "text/plain"),
            ("X-Signature", "abc"),
            ("x-twice", "one"),
            ("x-twice", "two"),
            ("x-new-proxy", "secret"),
            ("cookie", "a=b"),
        ] {
            request = request.header(name, value);
        }
        let told = headers(&Request::from_http(request.body(Default::default()).unwrap()), &address);
        let told: Vec<_> = told
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        assert_eq!(told, [("content-type", "text/plain"), ("x-signature", "abc")]);
    }

    #[test]
    fn a_form_is_sent_from_a_page_of_the_site() {
        for (headers, is_ours) in [
            (
                &[("sec-fetch-site", "same-origin"), ("origin", "https://garden.example")][..],
                true,
            ),
            (
                &[("sec-fetch-site", "cross-site"), ("origin", "https://garden.example")],
                false,
            ),
            (&[("sec-fetch-site", "same-site")], false),
            // Without HTTPS.
            (&[("origin", "http://garden.example")], true),
            (&[("origin", "http://evil.example")], false),
            (&[("origin", "null")], false),
            // A program.
            (&[], true),
        ] {
            let mut request = http::Request::post("/p/shop/order").header("host", "garden.example");
            for (name, value) in headers {
                request = request.header(*name, *value);
            }
            let request = Request::from_http(request.body(Default::default()).unwrap());
            assert_eq!(is_from_a_page_here(&request), is_ours, "{headers:?}");
        }
    }
}
