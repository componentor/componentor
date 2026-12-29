//! The two addresses that Apple posts to. Neither has a session, so neither can sign anyone in (record 0003, Decisions 39
//! and 40).

use laravel::prelude::*;

use super::visitor::go;
use crate::sign_in::apple::{self, Heard};

/// Where Apple tells us what people changed there.
pub const NOTICES: &str = "/auth/apple/notices";

/// How long a notice can be, in bytes.
pub const LONGEST_NOTICE: usize = 64 * 1024;

/// The page that finishes the sign-in, where the browser brings its cookie.
const RETURN: &str = "/auth/apple/return";

/// Apple's own form, from Apple's own site. Whatever is in it, the browser goes on to the same page.
pub async fn take_reply(request: Request) -> laravel::Result<Response> {
    let form = request.content().or_abort(400)?;
    apple::keep(form.as_ref()).await?;
    go(RETURN)
}

pub async fn take_notice(request: Request) -> laravel::Result<Response> {
    let body = request.content().or_abort(400)?;
    let status = match apple::hear(body.as_ref()).await? {
        Heard::Yes => StatusCode::OK,
        Heard::NotUnderstood => StatusCode::BAD_REQUEST,
        Heard::NotBelieved => StatusCode::FORBIDDEN,
        Heard::CannotTell => StatusCode::SERVICE_UNAVAILABLE,
    };
    Ok(status.into_response())
}
