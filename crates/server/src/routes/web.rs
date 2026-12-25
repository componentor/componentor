use laravel::cookie::EncryptCookies;
use laravel::http::middleware::PreventRequestForgery;
use laravel::prelude::*;
use laravel::session::StartSession;

use crate::http::handlers::{start, visitors};

/// What visitors get is the same for everyone, so it skips the session, cookie and CSRF middleware and
/// sets no cookies.
pub fn routes(route: &mut Router) {
    route
        .without_middleware::<StartSession>()
        .without_middleware::<EncryptCookies>()
        .without_middleware::<PreventRequestForgery>()
        .group(|route| {
            route.get("/start.css", start::style);
            route.get("/fonts/instrument-sans.woff2", start::font);
            route.get("/fonts/OFL.txt", start::font_license);
            visitors::routes(route);
        });
}
