use laravel::config::{Config, config};
use laravel::cookie::EncryptCookies;
use laravel::http::middleware::PreventRequestForgery;
use laravel::http::{
    HeaderMap, HeaderValue, IntoMiddleware, MiddlewareGroup, Next, Request, Response, header, middleware,
};
use laravel::session::StartSession;

use super::account_page;
use crate::session::{Outcome, by_itself, outcome};

/// What a route that knows who is signed in needs. Every other route has no session and no
/// cookies, so it can be cached.
///
/// ```ignore
/// route.middleware(with_session()).group(|route| { … });
/// ```
///
/// A request that changes something must come from our own pages (record 0003, Decision 20).
#[must_use]
pub fn with_session() -> MiddlewareGroup {
    behind(known_browser())
}

/// [`with_session`], with a `gate` that sees the session before anything else does.
#[must_use]
pub fn with_session_behind(gate: impl IntoMiddleware) -> MiddlewareGroup {
    behind(known_browser().with(gate))
}

fn behind(group: MiddlewareGroup) -> MiddlewareGroup {
    group
        .with(PreventRequestForgery::new().origin_only())
        .with(notice_who_asks)
}

/// The same for an API, where a cookie is only one way to say who is calling. It doesn't look at where a request
/// comes from, so whoever believes the session there must ask [`is_from_our_pages`] first.
#[must_use]
pub fn with_session_for_api() -> MiddlewareGroup {
    known_browser().with(notice_who_asks)
}

/// Whether a browser sent this from a page of ours, or for a request that changes nothing, whether no other site
/// sent it. A browser adds its cookies also when another site makes it send something, but says so in a header
/// that no page can change. Browsers leave it out without HTTPS, except on `localhost`.
#[must_use]
pub fn is_from_our_pages(request: &Request) -> bool {
    match request.header("sec-fetch-site") {
        Some("same-origin") => true,
        // Typed in the address bar, or sent by a program.
        Some("none") | None => request.method().is_safe(),
        Some(_) => false,
    }
}

/// Whether a page asks on its own, with nobody using it.
#[must_use]
pub fn is_by_itself(request: &Request) -> bool {
    request.header("x-by-itself").is_some()
}

fn known_browser() -> MiddlewareGroup {
    MiddlewareGroup::new()
        .with(account_page)
        .with(EncryptCookies::default())
        .with(answer_with_the_right_cookie)
        .with(StartSession)
}

/// Laravel sends the session cookie with every response. Sending it for a session that isn't saved
/// would replace a good one: when two requests are under way and the first gets a new token, the
/// answer to the second must not put the old token back.
#[middleware]
async fn answer_with_the_right_cookie(request: Request, next: Next) -> laravel::Result<Response> {
    let mut response = next.run(request).await;
    let outcome = outcome().await;
    if outcome == Outcome::Saved {
        return Ok(response);
    }

    let config = config();
    remove_cookie(response.headers_mut(), &config.session.cookie);
    if outcome == Outcome::Ended {
        response.headers_mut().append(header::SET_COOKIE, forget(&config)?);
    }
    Ok(response)
}

/// Runs inside the session, before the handler. It never gives a new token: only a handler does, in its answer to
/// what the person has just done (see `session`).
#[middleware]
async fn notice_who_asks(request: Request, next: Next) -> Response {
    if is_by_itself(&request) {
        by_itself().await;
    }
    next.run(request).await
}

fn remove_cookie(headers: &mut HeaderMap, name: &str) {
    let others: Vec<HeaderValue> = headers
        .get_all(header::SET_COOKIE)
        .iter()
        .filter(|value| {
            !value
                .as_bytes()
                .strip_prefix(name.as_bytes())
                .is_some_and(|rest| rest.starts_with(b"="))
        })
        .cloned()
        .collect();
    headers.remove(header::SET_COOKIE);
    for value in others {
        headers.append(header::SET_COOKIE, value);
    }
}

/// Browsers ignore a `__Host-` cookie without these attributes, also when it's being removed.
fn forget(config: &Config) -> laravel::Result<HeaderValue> {
    let secure = if config.session.secure == Some(true) {
        "; Secure"
    } else {
        ""
    };
    let name = &config.session.cookie;
    Ok(HeaderValue::try_from(format!(
        "{name}=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax{secure}"
    ))?)
}
