//! The staff pages don't exist for anyone else (record 0003, Decision 49).
//!
//! Someone who isn't staff gets exactly what an address without a page gives: the same status, headers and
//! page, and no cookie. So the two parts here fail closed. [`for_staff`] marks the answers that staff may see,
//! and [`hide_staff_pages`] replaces every other answer under `/staff`, whatever made it.

use componentor_accounts::http::with_session_behind;
use laravel::http::{HeaderValue, IntoResponse, Method, MiddlewareGroup, Next, Request, Response, header, middleware};
use laravel::session::Session;

use crate::http::handlers::pages;
use crate::people;
use crate::session::{self, Proof};
use crate::staff;

/// An answer that staff may see.
#[derive(Clone, Copy)]
struct ForStaff;

/// What the staff pages need instead of [`super::with_session`].
#[must_use]
pub fn for_staff() -> MiddlewareGroup {
    with_session_behind(only_staff)
}

/// The gate comes first, so nothing happens in a request whose answer is replaced.
#[middleware]
async fn only_staff(session: Session, request: Request, next: Next) -> laravel::Result<Response> {
    if !is_staff(&session).await? {
        return pages::not_found().await;
    }
    let mut response = next.run(request).await;
    response.extensions_mut().insert(ForStaff);
    Ok(response)
}

/// Whether a member of staff is signed in here, and showed a passkey or a second step when they signed in. One
/// they showed later doesn't count.
pub async fn is_staff(session: &Session) -> laravel::Result<bool> {
    let Some(person) = session::person(session) else {
        return Ok(false);
    };
    if session::began_with(session) != Some(Proof::Strong) {
        return Ok(false);
    }
    let round = people::find(person).await?.map(|person| person.session_round);
    Ok(round.is_some() && round == session::round(session) && staff::is_staff(person).await?)
}

/// For every request, also those that no route takes: a wrong method would tell that there is a page. The test
/// `nobody_else_can_tell_that_there_are_staff_pages` compares each answer here with that of the router.
#[middleware]
pub async fn hide_staff_pages(request: Request, next: Next) -> laravel::Result<Response> {
    if request.uri().path().split('/').nth(1) != Some("staff") {
        return Ok(next.run(request).await);
    }
    let method = request.method().clone();
    let mut response = next.run(request).await;
    if response.extensions_mut().remove::<ForStaff>().is_some() {
        return Ok(response);
    }
    // As the router does it for an address without a route.
    match method {
        Method::GET => pages::not_found().await,
        Method::HEAD => {
            let mut response = pages::not_found().await?;
            *response.body_mut() = Default::default();
            Ok(response)
        }
        _ => {
            let mut response = laravel::abort(404).into_response();
            // The router adds this one to it, because there's a page for those methods that says "not found".
            let allowed = HeaderValue::from_static("GET,HEAD");
            response.headers_mut().insert(header::ALLOW, allowed);
            Ok(response)
        }
    }
}
