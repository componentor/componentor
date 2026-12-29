//! The page where somebody builds a page: with the page itself in a frame that can reach nothing around it (record 0005,
//! decision 26), and the core of this program to change it with, right there in the browser.
//!
//! The scripts are in `resources/dashboard/builder`. Those that work inside the frame are in `canvas`, and are sent as a
//! part of the page there.

use std::sync::LazyLock;

use componentor_core::Timestamp;
use componentor_core::access::Action;
use componentor_core::content::post_type::Editor;
use componentor_core::operations::Designs;
use componentor_core::page::Elements;
use laravel::prelude::*;
use serde_json::{Value as Json, json};
use sha2::{Digest as _, Sha256};

use super::content::{self, Desk, Details};
use super::visit::Visit;
use crate::api::ServerHost;
use crate::changes::id;
use crate::http::handlers::visitors;

/// The core, as `build.rs` made it.
const CORE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/core.wasm"));
/// So that a browser that has it already doesn't get it again.
static CORE_TAG: LazyLock<String> = LazyLock::new(|| {
    let hash = Sha256::digest(CORE);
    let hash: String = hash.iter().take(8).map(|byte| format!("{byte:02x}")).collect();
    format!("\"{hash}\"")
});

/// Only our own scripts and pictures, and the core, which browsers count as something that is made while it runs.
const POLICY: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; img-src 'self' blob:; object-src 'none'; \
                      base-uri 'none'; frame-ancestors 'none'";

/// What works inside the frame, one after another as one script.
const CANVAS: &str = concat!(
    include_str!("../../../../resources/dashboard/builder/canvas/begin.js"),
    include_str!("../../../../resources/dashboard/builder/canvas/show.js"),
    include_str!("../../../../resources/dashboard/builder/canvas/words.js"),
    include_str!("../../../../resources/dashboard/builder/canvas/outlines.js"),
    include_str!("../../../../resources/dashboard/builder/canvas/places.js"),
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
const FILES: [(&str, &[u8]); 28] = files!(
    "screen.js",
    "core.js",
    "book.js",
    "catalog.js",
    "frame.js",
    "miniature.js",
    "dragging.js",
    "add.js",
    "panel.js",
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
    "find.js",
    "code.js",
    "highlight.js",
    "complete.js",
    "icons.js",
    "builder.css",
);

pub fn routes(route: &mut Router) {
    route.get("/dashboard/entries/{id}/build", show);
    route.get("/dashboard/entries/{id}/build/page", canvas);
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
        "leads-list",
    ];
    let names = ALL.lines().filter_map(|line| line.split_once(" = "));
    let ours = names.map(|(name, _)| name).filter(|name| name.starts_with("build-"));
    let mut texts = content::texts(visit, ours.chain(MORE.iter().copied()))?;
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
    let details = Details::of(&visit, person, &desk, &opened).await?;
    let design = Designs::new(desk.storage(), desk.host())
        .get(&content::caller(person))
        .await?;
    let content::Opened { entry, .. } = &opened;
    let mut data = details.for_page;
    data.insert("builds", true);
    data.insert("widths", &Elements::built_in().catalog(visit.language.tag())["widths"]);
    data.insert("may_design", design.allowed.contains(&Action::ChangeDesign));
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
            "core": "/dashboard/builder/core.wasm",
            "design": design.to_json(),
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
    let now = Timestamp::from_unix_millis(laravel::now().timestamp().as_millisecond());
    let page = visitors::canvas(&entry, entry.post.published_at.unwrap_or(now), visit.language.tag()).await?;
    Ok(page.for_building(CANVAS, CANVAS_LOOK))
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
