//! Where installations of Componentor say that they're there, and what staff see of it (record 0008, Decision 17).

use laravel::config::config;
use laravel::prelude::*;
use laravel::resolve;

use super::visitor::page;
use crate::config::installations::Installations;
use crate::installations::{self, Counted, Report};

pub const ADDRESS: &str = "/installations";

/// It has no session and sets no cookie, and what is wrong with a call isn't explained: only our own program calls.
pub async fn call(request: Request) -> laravel::Result<Response> {
    let body = request.content().or_abort(400)?;
    let Some(report) = Report::read(body.as_ref()) else {
        return Ok(StatusCode::BAD_REQUEST.into_response());
    };
    // Also whoever isn't counted hears about a new version.
    installations::count(&report, request.ip()).await?;
    let answer = match config().section::<Installations>().newest {
        Some(newest) => Json(data! { newest => newest.to_string() }).into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    };
    Ok(answer.with_header("cache-control", "no-store"))
}

pub async fn show(session: Session) -> laravel::Result<Response> {
    let Counted(is_open) = *resolve::<Counted>().await?;
    let config = config();
    let settings = config.section::<Installations>();
    let numbers = installations::numbers().await?;
    page(
        &session,
        "staff-installations",
        data! {
            is_open, newest => settings.newest.map(|newest| newest.to_string()), numbers,
            kept_for => installations::KEPT_FOR_DAYS,
        },
    )
    .await
}
