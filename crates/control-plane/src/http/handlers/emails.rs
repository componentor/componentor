//! Whether our emails reach someone (record 0007, Decision 8).

use laravel::prelude::*;

use super::visitor::{current, go, say, slow_down};
use crate::emails::{self, Taken};
use crate::rate_limits::{self, CONTACT, Who};

/// Where the supplier tells us about emails that weren't delivered.
pub const REPORTS: &str = "/email/reports";
const ACCOUNT: &str = "/account";
const SIGN_IN_PAGE: &str = "/sign-in";

/// A call from the supplier. It has no session: the signature says who it's from.
pub async fn report(request: Request) -> laravel::Result<Response> {
    let headers: Vec<(&str, &str)> = request
        .headers()
        .iter()
        .filter_map(|(name, value)| Some((name.as_str(), value.to_str().ok()?)))
        .collect();
    let body = request.content().or_abort(400)?;
    let status = match emails::take(&headers, body.as_ref()).await? {
        Taken::Yes => StatusCode::NO_CONTENT,
        Taken::NotBelieved => StatusCode::FORBIDDEN,
        Taken::NotUnderstood => StatusCode::BAD_REQUEST,
    };
    Ok(status.into_response())
}

/// Someone says that their contact address works now.
pub async fn works_again(session: Session) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    // Each time can make the supplier try an address that takes nothing.
    if let Err(too_many) = rate_limits::attempt(CONTACT, Who::Person(person.id)).await? {
        return slow_down(&session, too_many).await;
    }
    emails::addresses::works_again(person.id).await?;
    say(&session, format!("Thank you. We write to {} again.", person.email));
    go(ACCOUNT)
}
