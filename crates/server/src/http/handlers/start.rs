//! What a new site shows until it can show its own content (record 0003, Decision 9). Everything
//! comes from this server: no scripts, no cookies and no requests to anyone else.

use laravel::prelude::*;

const CONTENT_SECURITY_POLICY: &str = "default-src 'none'; style-src 'self'; font-src 'self'; \
    base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

pub fn show() -> laravel::Result<Response> {
    page("server::pages.start", StatusCode::OK)
}

pub fn not_found() -> laravel::Result<Response> {
    page("server::pages.not-found", StatusCode::NOT_FOUND)
}

pub async fn style() -> Response {
    // Checked every time, so an updated server never shows its page with an old stylesheet.
    file(
        include_bytes!("../../../public/start.css"),
        "text/css; charset=utf-8",
        "no-cache",
    )
}

pub async fn font() -> Response {
    // A changed font gets a new file name. The page that somebody builds is in a frame that counts as another site, and gets
    // it too: it's anybody's to use.
    let font = file(
        include_bytes!("../../../public/fonts/instrument-sans.woff2"),
        "font/woff2",
        "public, max-age=31536000, immutable",
    );
    font.with_headers([("access-control-allow-origin", "*")])
        .into_response()
}

/// The font's license has to travel with it.
pub async fn font_license() -> Response {
    file(
        include_bytes!("../../../public/fonts/OFL.txt"),
        "text/plain; charset=utf-8",
        "public, max-age=3600",
    )
}

fn page(name: &str, status: StatusCode) -> laravel::Result<Response> {
    Ok(view(name, data! {})
        .render()?
        .with_status(status)
        .with_headers([
            ("content-security-policy", CONTENT_SECURITY_POLICY),
            ("referrer-policy", "no-referrer"),
            ("cache-control", "no-cache"),
            ("x-robots-tag", "noindex"),
        ])
        .into_response())
}

fn file(body: &'static [u8], content_type: &'static str, cache: &'static str) -> Response {
    body.with_headers([("content-type", content_type), ("cache-control", cache)])
        .into_response()
}
