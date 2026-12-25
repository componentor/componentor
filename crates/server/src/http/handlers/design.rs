//! The design language of the dashboard on one page (record 0006, step 1): every part in every
//! state, and two examples made of the parts. `/dev/design/media` has the design of the library and of
//! pictures in pages (record 0009), with drawn sample pictures. `DesignServiceProvider` adds it all on a
//! developer's own machine only.

use std::sync::LazyLock;

use laravel::prelude::*;

use crate::languages::Language;

/// Only files from this server, and nothing inline.
const CONTENT_SECURITY_POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; \
    img-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

const PARTS: &str = include_str!("../../../resources/dashboard/parts.css");

/// What the page looks like. In the dashboard, both belong to the person who is signed in.
#[derive(Debug)]
#[laravel::query]
pub struct Look {
    language: Option<String>,
    theme: Option<String>,
}

/// The sample pictures. `sign` is a drawing and `snow` moves; the rest are photos in two sizes.
const SAMPLES: [&str; 14] = [
    "workshop", "snow", "boots", "buttons", "mug", "threads", "bag", "sign", "fjord", "birches", "tools", "evening",
    "forest", "aurora",
];

pub fn routes(route: &mut Router) {
    route.get("/dev/design", parts);
    route.get("/dev/design/pages", list);
    route.get("/dev/design/edit", edit);
    route.get("/dev/design/media", media);
    route.get("/dev/design/media/library", library);
    route.get("/dev/design/media/uploading", uploading);
    route.get("/dev/design/media/empty", empty_library);
    route.get("/dev/design/media/trash", trash);
    route.get("/dev/design/media/post", post);
    route.get("/dev/design/media/picture/{name}", picture);
    route.get("/dev/design/pictures/{file}", sample);
    route.get("/dev/design/media.css", media_style);
    route.get("/dev/design/media.js", media_script);
    route.get("/dev/design/design.css", page_style);
    route.get("/dev/design/design.js", page_script);
    route.get("/dev/design/parts.css", style_with_states);
}

async fn parts(Query(look): Query<Look>) -> laravel::Result<Response> {
    page("server::design.parts", &look)
}

async fn list(Query(look): Query<Look>) -> laravel::Result<Response> {
    page("server::design.list", &look)
}

async fn edit(Query(look): Query<Look>) -> laravel::Result<Response> {
    page("server::design.edit", &look)
}

async fn media(Query(look): Query<Look>) -> laravel::Result<Response> {
    page("server::design.media.index", &look)
}

async fn library(Query(look): Query<Look>) -> laravel::Result<Response> {
    page("server::design.media.library", &look)
}

async fn uploading(Query(look): Query<Look>) -> laravel::Result<Response> {
    page("server::design.media.uploading", &look)
}

async fn empty_library(Query(look): Query<Look>) -> laravel::Result<Response> {
    page("server::design.media.empty", &look)
}

async fn trash(Query(look): Query<Look>) -> laravel::Result<Response> {
    page("server::design.media.trash", &look)
}

async fn post(Query(look): Query<Look>) -> laravel::Result<Response> {
    page("server::design.media.post", &look)
}

async fn picture(Params(name): Params<String>, Query(look): Query<Look>) -> laravel::Result<Response> {
    let name = SAMPLES.into_iter().find(|sample| *sample == name).or_abort(404)?;
    page_about("server::design.media.picture", &look, name)
}

/// A sample picture, read from the source folder, so that the program itself doesn't carry them.
async fn sample(Params(file): Params<String>) -> laravel::Result<Response> {
    let (name, content_type) = match file.rsplit_once('.') {
        Some((name, "webp")) => Some((name, "image/webp")),
        Some((name, "svg")) => Some((name, "image/svg+xml")),
        _ => None,
    }
    .or_abort(404)?;
    // Only what starts with the name of a sample, and nothing with a path in it.
    let (start, rest) = name.split_once('-').unwrap_or((name, ""));
    let known = SAMPLES.contains(&start) && matches!(rest, "" | "480" | "1200" | "still" | "before-480");
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/resources/design/pictures");
    let bytes = known
        .then(|| std::fs::read(format!("{folder}/{file}")).ok())
        .flatten()
        .or_abort(404)?;
    Ok(bytes
        .with_headers([("content-type", content_type), ("cache-control", "no-cache")])
        .into_response())
}

fn page(name: &str, look: &Look) -> laravel::Result<Response> {
    page_about(name, look, "")
}

/// `about` is the sample picture that the page is about.
fn page_about(name: &str, look: &Look, about: &str) -> laravel::Result<Response> {
    let language = look
        .language
        .as_deref()
        .and_then(Language::from_tag)
        .unwrap_or_default();
    let theme = match look.theme.as_deref() {
        Some("light") => "light",
        Some("dark") => "dark",
        _ => "system",
    };
    Ok(view(name, data! { language => language.tag(), theme, about })
        .with_value("t", language.for_templates())
        .render()?
        .with_headers([
            ("content-security-policy", CONTENT_SECURITY_POLICY),
            ("referrer-policy", "no-referrer"),
            ("cache-control", "no-cache"),
            ("x-robots-tag", "noindex"),
        ])
        .into_response())
}

/// The parts' own stylesheet, where `data-show="hover"` looks like hovering. That way the page can
/// show every state at once, and can't show a state that differs from the real one.
static WITH_STATES: LazyLock<String> = LazyLock::new(|| {
    ["hover", "focus-visible", "active"]
        .iter()
        .fold(PARTS.to_owned(), |css, state| {
            css.replace(&format!(":{state}"), &format!(":is(:{state}, [data-show=\"{state}\"])"))
        })
});

async fn style_with_states() -> Response {
    file(&WITH_STATES, CSS)
}

async fn page_style() -> Response {
    file(include_str!("../../../resources/design/design.css"), CSS)
}

async fn page_script() -> Response {
    file(include_str!("../../../resources/design/design.js"), JAVASCRIPT)
}

async fn media_style() -> Response {
    file(include_str!("../../../resources/design/media.css"), CSS)
}

async fn media_script() -> Response {
    file(include_str!("../../../resources/design/media.js"), JAVASCRIPT)
}

const CSS: &str = "text/css; charset=utf-8";
const JAVASCRIPT: &str = "text/javascript; charset=utf-8";

/// Checked every time, so a change always shows.
fn file(body: &'static str, content_type: &'static str) -> Response {
    body.with_headers([("content-type", content_type), ("cache-control", "no-cache")])
        .into_response()
}
