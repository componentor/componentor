//! The page where somebody builds a page: with the page itself in a frame that can reach nothing around it (record 0005,
//! decision 26), and the core of this program to change it with, right there in the browser.
//!
//! The scripts are in `resources/dashboard/builder`. Those that work inside the frame are in `canvas`, and are sent as a
//! part of the page there.

use std::sync::LazyLock;

use componentor_accounts::http::is_from_our_pages;
use componentor_core::access::Action;
use componentor_core::content::fields;
use componentor_core::content::menu::LOCATIONS;
use componentor_core::content::post_type::{self, Editor};
use componentor_core::content::template::{self, Part, Rule};
use componentor_core::operations::Designs;
use componentor_core::page::{Elements, EntryList, Folder, Offer, design_for};
use componentor_core::schema::{Field, FieldType, Location};
use componentor_core::{Error, Timestamp};
use laravel::prelude::*;
use serde_json::{Value as Json, json};
use sha2::{Digest as _, Sha256};

use super::content::{self, Desk, Details};
use super::menus;
use super::templates::Places;
use super::visit::Visit;
use crate::api::ServerHost;
use crate::changes::{SystemRandom, id};
use crate::http::handlers::visitors;

/// The core, as `build.rs` made it.
const CORE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/core.wasm"));
/// So that a browser that has it already doesn't get it again.
static CORE_TAG: LazyLock<String> = LazyLock::new(|| {
    let hash = Sha256::digest(CORE);
    let hash: String = hash.iter().take(8).map(|byte| format!("{byte:02x}")).collect();
    format!("\"{hash}\"")
});

/// How many lists somebody can ask for at once. The rest are asked for after that.
const MOST_LISTS: usize = 10;

/// Only our own scripts and pictures, and the core, which browsers count as something that is made while it runs.
const POLICY: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; img-src 'self' blob:; media-src 'self' blob:; object-src 'none'; \
                      base-uri 'none'; frame-ancestors 'none'";

/// What works inside the frame, one after another as one script.
const CANVAS: &str = concat!(
    include_str!("../../../../resources/dashboard/builder/canvas/begin.js"),
    include_str!("../../../../resources/dashboard/builder/canvas/show.js"),
    include_str!("../../../../resources/dashboard/builder/canvas/words.js"),
    include_str!("../../../../resources/dashboard/builder/canvas/outlines.js"),
    include_str!("../../../../resources/dashboard/builder/canvas/places.js"),
    include_str!("../../../../resources/dashboard/builder/canvas/motion.js"),
    include_str!("../../../../resources/dashboard/builder/canvas/writing.js"),
    include_str!("../../../../resources/dashboard/builder/canvas/dragging.js"),
    include_str!("../../../../resources/dashboard/builder/canvas/start.js"),
);
/// How the page looks to whoever builds it, besides its own look.
const CANVAS_LOOK: &str = include_str!("../../../../resources/dashboard/builder/canvas/canvas.css");

macro_rules! files {
    ($($name:literal),+ $(,)?) => {
        [$(($name, include_bytes!(concat!("../../../../resources/dashboard/builder/", $name)) as &[u8])),+]
    };
}
/// The page around the frame. `screen.js` begins, and gets the others.
const FILES: [(&str, &[u8]); 38] = files!(
    "screen.js",
    "headline.js",
    "core.js",
    "book.js",
    "catalog.js",
    "frame.js",
    "miniature.js",
    "dragging.js",
    "add.js",
    "panel.js",
    "motion.js",
    "values.js",
    "where.js",
    "controls.js",
    "marks.js",
    "pictures.js",
    "details.js",
    "ai.js",
    "kinds.js",
    "paste.js",
    "tree.js",
    "waiting.js",
    "design.js",
    "tokens.js",
    "named.js",
    "looks.js",
    "fill.js",
    "more.js",
    "find.js",
    "code.js",
    "code-field.js",
    "css.js",
    "css-words.js",
    "fonts.js",
    "highlight.js",
    "complete.js",
    "icons.js",
    "builder.css",
);

pub fn routes(route: &mut Router) {
    route.get("/dashboard/entries/{id}/build", show);
    route.get("/dashboard/entries/{id}/build/page", canvas);
    route.post("/dashboard/entries/{id}/build/from-plugins", from_plugins);
    route.get("/dashboard/entries/{id}/build/lists", lists);
    route.get("/dashboard/builder/core.wasm", core);
    route.get("/dashboard/builder/{name}", |Params(name): Params<String>| async move {
        let found = FILES.iter().find(|(known, _)| *known == name);
        found.map(|(name, body)| file(name, body)).ok_or(StatusCode::NOT_FOUND)
    });
}

fn file(name: &str, body: &'static [u8]) -> Response {
    let content_type = if name.ends_with(".css") {
        "text/css; charset=utf-8"
    } else {
        "text/javascript; charset=utf-8"
    };
    body.with_headers([("content-type", content_type), ("cache-control", "no-cache")])
        .into_response()
}

async fn core(request: Request) -> Response {
    let known = request.headers().get("if-none-match").and_then(|tag| tag.to_str().ok());
    let headers = [
        ("content-type", "application/wasm"),
        ("cache-control", "no-cache"),
        ("etag", CORE_TAG.as_str()),
    ];
    // What packs an answer makes the tag of it a weak one.
    if known.is_some_and(|known| known.trim_start_matches("W/") == CORE_TAG.as_str()) {
        return StatusCode::NOT_MODIFIED.with_headers(headers).into_response();
    }
    CORE.with_headers(headers).into_response()
}

/// Every text that the scripts can say: those in the file that are about building.
fn texts(visit: &Visit) -> laravel::Result<serde_json::Map<String, Json>> {
    const ALL: &str = include_str!("../../../../languages/en.ftl");
    const MORE: &[&str] = &[
        "saved",
        "saving",
        "undo",
        "preview",
        "history",
        "publish",
        "publish-changes",
        "publish-without",
        "offline-title",
        "offline-text",
        "not-saved",
        "offline-kept",
        "stopped-title",
        "other-person-text",
        "may-not-text",
        "gone-text",
        "in-trash-text",
        "save-failed-text",
        "too-much-text",
        "disk-full-title",
        "disk-full-text",
        "disk-full-kept",
        "restored-text",
        "heard-change",
        "overwritten-title",
        "overwritten-text",
        "overwritten-ai",
        "overwritten-own",
        "overwritten-someone",
        "overwritten-removed",
        "stranded-title",
        "stranded-text",
        "offline-unkept",
        "done",
        "try-again",
        "address-taken",
        "address-taken-now",
        "address-wrong",
        "needs-title",
        "above-unpublished",
        "in-trash-first",
        "refused-text",
        "field-missing",
        "ai",
        "keep",
        "kept",
        "link-goes-to",
        "link-none",
        "link-on",
        "format-link",
        "mark-added",
        "is-now",
        "was",
        "mark-by",
        "mark-by-in-browser",
        "mark-clash-text",
        "mark-clash-title",
        "mark-link",
        "mark-moved",
        "mark-removed",
        "mark-setting",
        "mark-text",
        "mark-value",
        "undone-by-you",
        "close",
        "color-wrong",
        "no-title",
        "page-details",
        "picture",
        "menu-icon-gone",
        "menu-icons-ours",
        "menu-icons-manage",
        "menu-add-find",
        "menu-add-more",
        "menu-add-found-nothing",
        "one-front-page",
        "one-front-posts",
        "one-front-waits",
        "leads-list",
    ];
    let names = ALL.lines().filter_map(|line| line.split_once(" = "));
    let ours = names.map(|(name, _)| name).filter(|name| name.starts_with("build-"));
    let mut texts = content::texts(visit, ours.chain(MORE.iter().copied()).chain(content::ROW_TEXTS))?;
    texts.extend(content::review_texts(visit)?);
    // Here everything is about building.
    Ok(texts
        .into_iter()
        .map(|(name, text)| (name.trim_start_matches("build-").to_owned(), text))
        .collect())
}

async fn show(
    Params(entry): Params<String>,
    host: Inject<ServerHost>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    visit.follow().await?;
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let opened = match content::open(&visit, person, &desk, &entry).await? {
        Ok(opened) => opened,
        Err(response) => return Ok(response),
    };
    if opened.ty.editor != Editor::Builds || !opened.can_be_changed() {
        // It's written, or can be read, on its own page.
        return super::visit::go(&visit.with_query(&content::page_of(opened.entry.id)));
    }
    let details = match Details::of(&visit, person, &desk, &opened).await? {
        Ok(details) => details,
        Err(response) => return Ok(response),
    };
    let design = Designs::new(desk.storage(), desk.host())
        .get(&content::caller(person))
        .await?;
    let menus = match desk.menus().list(&content::caller(person), false).await {
        Ok(menus) => menus,
        // Whoever may not see them can't choose one, and still sees those that visitors see.
        Err(Error::Refused(_)) => Vec::new(),
        Err(error) => return Err(error.into()),
    };
    let (site, in_menus) = visitors::site_for_building(
        &opened.entry.post.language,
        menus.iter().map(|view| view.menu.id).collect(),
        desk.elements().clone(),
    )
    .await?;
    let places = LOCATIONS
        .iter()
        .map(|place| Ok((place.name.to_owned(), menus::name_of_place(&visit, place.name)?)));
    let mut names = places.collect::<laravel::Result<Vec<_>>>()?;
    names.extend(
        menus
            .iter()
            .map(|view| (view.menu.id.to_string(), view.menu.name.clone())),
    );
    let content::Opened { entry, .. } = &opened;
    let mut given = visitors::given_for_building(entry, None, now()).await?;
    if let (Some(all), Json::Array(more)) = (given["pictures"].as_array_mut(), in_menus.to_json(false)) {
        all.extend(more);
    }
    let mut data = details.for_page;
    let part = Part::of(&entry.fields).map(Part::as_str);
    let types = types_of(&visit, &desk).await?;
    // Only a template says where it's used.
    let places = if part.is_some() {
        let places = Places::of(&visit, &desk, std::iter::once(&entry.fields)).await?;
        let rules = Rule::all(&entry.fields);
        json!({ "languages": places.languages.iter().map(|(tag, name)| [tag.as_str(), name]).collect::<Json>(), "entries": places.titles(&rules) })
    } else {
        Json::Null
    };
    data.insert("builds", true);
    data.insert("part", part);
    data.insert(
        "widths",
        &Elements::built_in().catalog(visit.language.tag(), "en")["widths"],
    );
    for (name, action) in [
        ("may_design", Action::ChangeDesign),
        ("may_css", Action::WriteCss),
        ("may_site_css", Action::ChangeSiteCss),
    ] {
        data.insert(name, design.allowed.contains(&action));
    }
    data.insert(
        "brings_icons",
        desk.icons().may_add(&content::caller(person)).await.is_ok(),
    );
    data.insert(
        "for_script",
        json!({
            "entry": entry.to_json(), "me": id(person.id).to_string(), "names": details.names.for_script(&visit),
            "labels": details.labels, "marks": details.marks, "texts": texts(&visit)?,
            "language": visit.language.tag(), "contentLanguage": entry.post.language.as_str(),
            "files": content::files(&visit)?, "address": format!("{}/page", content::build_of(entry.id)),
            "lists": format!("{}/lists", content::build_of(entry.id)),
            "core": "/dashboard/builder/core.wasm",
            "askPlugins": format!("{}/from-plugins", content::build_of(entry.id)),
            "packs": crate::plugins::here().await?.folders().iter().map(Folder::to_json).collect::<Json>(),
            "design": design.to_json(), "site": site.to_json(), "menus": names, "part": part,
            "given": given, "types": types, "places": places,
        }),
    );
    let page = visit.page("build", data).await?;
    Ok(page.with_headers([("content-security-policy", POLICY)]).into_response())
}

/// The page itself, for the frame. It's what visitors get, with the scripts to change it.
async fn canvas(
    Params(entry): Params<String>,
    host: Inject<ServerHost>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let opened = match content::open(&visit, person, &desk, &entry).await? {
        Ok(opened) => opened,
        Err(response) => return Ok(response),
    };
    // The same as for the page around it: whoever may only read it does that in the preview.
    if opened.ty.editor != Editor::Builds || !opened.can_be_changed() {
        return Ok(StatusCode::FORBIDDEN.into_response());
    }
    let entry = opened.entry;
    let page = visitors::canvas(
        &entry,
        entry.post.published_at.unwrap_or_else(now),
        visit.language.tag(),
    )
    .await?;
    Ok(page.for_building(CANVAS, CANVAS_LOOK))
}

fn now() -> Timestamp {
    Timestamp::from_unix_millis(laravel::now().timestamp().as_millisecond())
}

/// The types that a list can show, each with what there is to show of its fields, and a page around one of them that shows all
/// of that.
async fn types_of(visit: &Visit, desk: &Desk) -> laravel::Result<Json> {
    let mut types = post_type::list(desk.storage()).await?;
    types.retain(|ty| !ty.hidden && ty.name != template::TYPE);
    let at: Vec<_> = types.iter().map(|ty| Location::PostType(ty.name.clone())).collect();
    let fields = fields::of_each(desk.storage(), &at).await?;
    let mut all = Vec::new();
    for (ty, fields) in types.iter().zip(fields) {
        let filters: Json = fields.0.iter().filter_map(filter).collect();
        let offers = fields.offers();
        let design = match offers.is_empty() && desk.elements().around(&ty.name).is_none() {
            true => None,
            false => Some(design_for(&ty.name, &offers, desk.elements(), &SystemRandom)?.to_text(false)),
        };
        all.push(json!({
            "value": ty.name, "label": content::name_of(visit, ty)?, "filters": filters, "design": design,
            "fields": Offer::all_to_json(&offers),
        }));
    }
    Ok(all.into())
}

/// A field that a list can choose by, with what it can be when that isn't any text.
fn filter(field: &Field) -> Option<Json> {
    let choices: Json = match &field.ty {
        FieldType::Text { multiline: false, .. }
        | FieldType::Date { time: false }
        | FieldType::Number { whole: true, .. } => Json::Null,
        FieldType::Select {
            choices,
            multiple: false,
        } => choices
            .iter()
            .map(|choice| json!({ "value": choice.value, "label": choice.label }))
            .collect(),
        FieldType::TrueFalse => json!([{ "value": "yes" }, { "value": "no" }]),
        _ => return None,
    };
    Some(json!({ "value": field.name, "label": field.label, "choices": choices }))
}

/// What is in some lists, for somebody who has just put them on the page: `lists` has what each asks for.
async fn lists(
    Params(entry): Params<String>,
    host: Inject<ServerHost>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return Ok(StatusCode::UNAUTHORIZED.into_response());
    };
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let opened = match content::open(&visit, person, &desk, &entry).await? {
        Ok(opened) => opened,
        Err(response) => return Ok(response),
    };
    let query = visit.request.uri().query().unwrap_or_default();
    let asked = form_urlencoded::parse(query.as_bytes()).find(|(name, _)| name == "lists");
    let asked: Option<Json> = asked.and_then(|(_, lists)| serde_json::from_str(&lists).ok());
    let lists = asked.as_ref().and_then(Json::as_array).into_iter().flatten();
    let lists: Vec<_> = lists.filter_map(EntryList::from_json).take(MOST_LISTS).collect();
    Ok(Json(visitors::given_for_building(&opened.entry, Some(lists), now()).await?).into_response())
}

/// The most elements that somebody can ask plugins about at once.
const MOST_ASKED: usize = 200;

/// What plugins give elements that somebody has on the page now, in the order that they're asked about. The page needn't be
/// saved.
async fn from_plugins(
    Params(entry): Params<String>,
    host: Inject<ServerHost>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    if !is_from_our_pages(&request) {
        return Ok(StatusCode::FORBIDDEN.into_response());
    }
    let visit = Visit::begin(session, request).await?;
    let Some(person) = visit
        .person
        .as_ref()
        .filter(|person| visit.request.header("x-person") == Some(id(person.id).to_string().as_str()))
    else {
        return Ok(StatusCode::CONFLICT.into_response());
    };
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let opened = match content::open(&visit, person, &desk, &entry).await? {
        Ok(opened) => opened,
        Err(response) => return Ok(response),
    };
    let body = visit.request.content().map(|body| &body[..]).unwrap_or_default();
    let asks = serde_json::from_slice::<Json>(body).unwrap_or_default();
    let Some(asks) = asks.as_array().filter(|asks| asks.len() <= MOST_ASKED) else {
        return Ok(StatusCode::UNPROCESSABLE_ENTITY.into_response());
    };
    if opened.ty.editor != Editor::Builds || !opened.can_be_changed() {
        return Ok(StatusCode::FORBIDDEN.into_response());
    }
    let Some(given) = visitors::given_on_canvas(&opened.entry, asks).await? else {
        return Ok(StatusCode::UNPROCESSABLE_ENTITY.into_response());
    };
    Ok(([("cache-control", "no-store")], Json(given)).into_response())
}

#[cfg(test)]
mod tests {
    use super::{CANVAS, CANVAS_LOOK, CORE};

    #[test]
    fn what_goes_in_the_frame_can_not_end_its_own_tag() {
        assert!(!CANVAS.contains("</script") && !CANVAS.contains("<!--"));
        assert!(!CANVAS_LOOK.contains("</"));
    }

    #[test]
    fn the_core_says_nothing_about_who_built_it() {
        let home = std::env::var("HOME").unwrap_or_default();
        let is_there = home.len() > 1 && CORE.windows(home.len()).any(|part| part == home.as_bytes());
        assert!(!is_there);
    }
}
