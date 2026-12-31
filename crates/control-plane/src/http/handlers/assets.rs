//! The files in `public/`, built into the binary, so the server stays a single file.
//!
//! Laravel would serve the folder by itself, but without our cache rules, and only where the folder
//! exists. So each file has a route of its own, and a test checks that none is forgotten.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, LazyLock};

use laravel::prelude::*;
use serde::Serialize;

use crate::guide::Facts;

#[derive(Debug)]
pub struct File {
    pub path: &'static str,
    content_type: &'static str,
    cache: &'static str,
    body: &'static [u8],
}

const AN_HOUR: &str = "public, max-age=3600";
/// A summary for AI tools.
pub const FOR_AI_TOOLS: &str = "/llms.txt";
/// For files whose address changes with their contents.
const FOREVER: &str = "public, max-age=31536000, immutable";

macro_rules! file {
    ($path:literal, $content_type:literal, $cache:expr) => {
        File {
            path: $path,
            content_type: $content_type,
            cache: $cache,
            body: include_bytes!(concat!("../../../public", $path)),
        }
    };
}

/// Small, and read before the first paint.
static ENTER: File = file!("/enter.js", "text/javascript; charset=utf-8", FOREVER);
static CSS: File = file!("/site.css", "text/css; charset=utf-8", FOREVER);
/// For the pages of [`super::pages::TOPICS`], on top of the site's own.
static TOPICS_CSS: File = file!("/topics.css", "text/css; charset=utf-8", FOREVER);
static JS: File = file!("/site.js", "text/javascript; charset=utf-8", FOREVER);
/// The colors and sizes of the sign-in and account pages, which are those of every Componentor app that people sign
/// in to. These and the next aren't in `public/`, because they're served only when there's a way to sign in.
pub static TOKENS_CSS: File = File {
    path: "/tokens.css",
    content_type: "text/css; charset=utf-8",
    cache: FOREVER,
    body: componentor_design::TOKENS.as_bytes(),
};
/// The parts that those pages are made of.
pub static PARTS_CSS: File = File {
    path: "/parts.css",
    content_type: "text/css; charset=utf-8",
    cache: FOREVER,
    body: componentor_design::PARTS.as_bytes(),
};
/// Their menus, in browsers that need help with them.
pub static FRAME_JS: File = File {
    path: "/frame.js",
    content_type: "text/javascript; charset=utf-8",
    cache: FOREVER,
    body: componentor_design::FRAME.as_bytes(),
};
/// What only the sign-in and account pages have, on top of the parts.
pub static ACCOUNT_CSS: File = File {
    path: "/account-pages.css",
    content_type: "text/css; charset=utf-8",
    cache: FOREVER,
    body: include_bytes!("../../../resources/account-pages.css"),
};
/// Passkeys, which browsers only offer to scripts.
pub static ACCOUNT_JS: File = File {
    path: "/account.js",
    content_type: "text/javascript; charset=utf-8",
    cache: FOREVER,
    body: componentor_accounts::http::PASSKEY_SCRIPT,
};
/// Whether a site name is free, while someone types.
pub static NAMES_JS: File = File {
    path: "/names.js",
    content_type: "text/javascript; charset=utf-8",
    cache: FOREVER,
    body: include_bytes!("../../../resources/names.js"),
};
/// How it goes with a site that is being made, stopped or deleted. Served only where there is hosting.
pub static HOSTING_JS: File = File {
    path: "/hosting.js",
    content_type: "text/javascript; charset=utf-8",
    cache: FOREVER,
    body: include_bytes!("../../../resources/hosting.js"),
};
/// Sends the code in an invitation link on, and copies a new one.
pub static INVITATION_JS: File = File {
    path: "/invitation.js",
    content_type: "text/javascript; charset=utf-8",
    cache: FOREVER,
    body: include_bytes!("../../../resources/invitation.js"),
};
/// For the pages of the guide, on top of the site's own. Served only while the guide is open.
pub static GUIDE_CSS: File = File {
    path: "/guide.css",
    content_type: "text/css; charset=utf-8",
    cache: FOREVER,
    body: include_bytes!("../../../resources/guide.css"),
};
/// Copies the commands in the guide.
pub static GUIDE_JS: File = File {
    path: "/guide.js",
    content_type: "text/javascript; charset=utf-8",
    cache: FOREVER,
    body: include_bytes!("../../../resources/guide.js"),
};
/// Google Analytics, for visitors who agree to it.
static GA: File = file!("/ga.js", "text/javascript; charset=utf-8", FOREVER);
static FONT: File = file!("/fonts/instrument-sans.woff2", "font/woff2", FOREVER);
static OTHERS: [File; 5] = [
    file!("/fonts/OFL.txt", "text/plain; charset=utf-8", AN_HOUR),
    file!("/favicon.svg", "image/svg+xml", AN_HOUR),
    file!("/social.png", "image/png", AN_HOUR),
    file!("/robots.txt", "text/plain; charset=utf-8", AN_HOUR),
    file!("/llms.txt", "text/plain; charset=utf-8", AN_HOUR),
];

pub fn files() -> impl Iterator<Item = &'static File> {
    [&ENTER, &CSS, &TOPICS_CSS, &JS, &GA, &FONT].into_iter().chain(&OTHERS)
}

/// In place of `/llms.txt` once there is something to download, people can sign in with Apple, or we host sites.
pub async fn for_ai_tools(facts: Option<Arc<Facts>>, has_apple: bool, has_hosting: bool) -> Response {
    let text = match facts {
        Some(facts) => facts.for_ai_tools(),
        None => include_str!("../../../public/llms.txt").to_owned(),
    };
    let text = if has_apple { with_apple(&text) } else { text };
    let text = if has_hosting { with_hosting(&text) } else { text };
    text.with_headers([
        ("content-type", "text/plain; charset=utf-8"),
        ("cache-control", AN_HOUR),
    ])
    .into_response()
}

/// The same once people can sign in to componentor.com with Apple.
fn with_apple(text: &str) -> String {
    text.replace("Google or GitHub sign-in", "Google, GitHub or Apple sign-in")
        .replace("Sign-in to componentor.com with Apple too. ", "")
}

/// When everyone with an account can have a site here.
fn with_hosting(text: &str) -> String {
    const NAMES: &str = "- Reserving a site name\n";
    const SITES: &str =
        "- Making a site with that name, which Componentor runs. It is a test, and free during the alpha\n";
    text.replace(NAMES, &format!("{NAMES}{SITES}"))
}

pub async fn show(request: Request) -> laravel::Result<Response> {
    let Some(file) = files()
        .chain([
            &TOKENS_CSS,
            &PARTS_CSS,
            &FRAME_JS,
            &ACCOUNT_CSS,
            &ACCOUNT_JS,
            &NAMES_JS,
            &HOSTING_JS,
            &INVITATION_JS,
            &GUIDE_CSS,
            &GUIDE_JS,
        ])
        .find(|file| file.path == request.uri().path())
    else {
        return super::pages::not_found().await;
    };
    // While a new version of the app takes over, a page from one can ask the other for its files. What this one has is
    // then not what that address stands for, so nobody may keep it.
    let cache = match request.uri().query() {
        Some(query) if query.starts_with("v=") && query != version(file) => "no-store",
        _ => file.cache,
    };
    Ok(file
        .body
        .with_headers([("content-type", file.content_type), ("cache-control", cache)])
        .into_response())
}

/// Addresses that change with the file's contents, so browsers can keep the files for good.
#[derive(Debug, Serialize)]
pub struct Assets {
    enter: String,
    css: String,
    topics_css: String,
    tokens_css: String,
    parts_css: String,
    frame_js: String,
    account_css: String,
    account_js: String,
    names_js: String,
    hosting_js: String,
    invitation_js: String,
    guide_css: String,
    guide_js: String,
    js: String,
    ga: String,
    font: &'static str,
}

pub static ASSETS: LazyLock<Assets> = LazyLock::new(|| Assets {
    enter: versioned(&ENTER),
    css: versioned(&CSS),
    topics_css: versioned(&TOPICS_CSS),
    tokens_css: versioned(&TOKENS_CSS),
    parts_css: versioned(&PARTS_CSS),
    frame_js: versioned(&FRAME_JS),
    account_css: versioned(&ACCOUNT_CSS),
    account_js: versioned(&ACCOUNT_JS),
    names_js: versioned(&NAMES_JS),
    hosting_js: versioned(&HOSTING_JS),
    invitation_js: versioned(&INVITATION_JS),
    guide_css: versioned(&GUIDE_CSS),
    guide_js: versioned(&GUIDE_JS),
    js: versioned(&JS),
    ga: versioned(&GA),
    // Named by the stylesheet too, so it has no version: a changed font gets a new file name.
    font: FONT.path,
});

fn versioned(file: &File) -> String {
    format!("{}?{}", file.path, version(file))
}

fn version(file: &File) -> String {
    let mut hasher = DefaultHasher::new();
    file.body.hash(&mut hasher);
    format!("v={:016x}", hasher.finish())
}
