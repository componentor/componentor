//! Where every link that opens something leads. The code in it stays in the browser, and a script sends it on as
//! a form. Without scripts, people paste it themselves.

use componentor_accounts::rate_limits;
use laravel::prelude::*;

use super::visit::{Visit, go};
use super::{invitation, preview, setup, sign_in};
use crate::people::limits;
use crate::people::links::{self, PAGE, Purpose};

pub async fn show(session: Session, request: Request) -> laravel::Result<Response> {
    Visit::begin(session, request).await?.page("link", data! {}).await
}

#[derive(Debug)]
#[laravel::input]
pub struct Form {
    code: Option<String>,
}

/// Remember in this browser which link was opened. Nobody is signed in by it, and nothing is used up.
///
/// Only wrong codes count, and a right one works however many were wrong before it. Otherwise a stranger who shares an
/// address with the owner, as all do behind a proxy that isn't trusted, could keep the owner out of the site. That's safe
/// because a code has 256 random bits: whoever tries a billion in each second until the sun is gone still has no chance
/// that can be measured. The limit only tells programs that try to slow down.
pub async fn open(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let form: Form = visit.request.parse()?;
    // Someone may paste the whole link.
    let code = form.code.as_deref().unwrap_or_default().trim();
    let code = code.rsplit('#').next().unwrap_or_default();
    let (key, page, link) = match links::find(code).await? {
        Some((Purpose::Setup, link)) => (setup::OPENED, setup::FIRST, link),
        Some((Purpose::SignIn, link)) => (sign_in::OPENED, sign_in::LINK, link),
        Some((Purpose::Invitation, link)) => (invitation::OPENED, invitation::PAGE, link),
        Some((Purpose::Preview, link)) => return go(&preview::remember(&visit.session, link.id)),
        // An address for a picture is for the tool that asked for it.
        Some((Purpose::Upload, _)) | None => {
            return match rate_limits::attempt(limits::OPEN_LINK, visit.request.ip()).await? {
                Ok(_) => visit.go_warning(PAGE, "link-over").await,
                Err(too_many) => visit.slow_down(too_many).await,
            };
        }
    };
    visit.session.put(key, link.id);
    go(page)
}
