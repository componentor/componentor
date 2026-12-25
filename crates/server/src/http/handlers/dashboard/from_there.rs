//! Going to componentor.com to sign in, and coming back. See `crate::people::from_there`.

use componentor_accounts::audit::{self, Action};
use componentor_accounts::http::return_path;
use componentor_accounts::rate_limits;
use componentor_accounts::session::{self, Proof};
use laravel::prelude::*;
use laravel::str::Uuid;

use super::setup::FIRST;
use super::visit::{HOME, SIGN_IN, Visit, confirm_first, go};
use crate::people::from_there::{Came, KEY, Left, Visitor, arrives, there, use_up, who_came};
use crate::people::limits::{SIGN_IN_FROM_THERE, USE_UP_CODE};
use crate::people::{self, setup};

/// The address that the button has. The control plane sends people here too, from its page about a site.
pub const START: &str = "/dashboard/sign-in/componentor";
/// Where they come back. The control plane has the same words.
pub const BACK: &str = "/dashboard/sign-in/componentor/back";

const LEFT: &str = "dashboard.sign_in_from_there";

#[derive(Debug)]
#[laravel::query]
pub struct Wanted {
    next: Option<String>,
    #[serde(default)]
    confirm: bool,
}

pub async fn start(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(there) = there() else {
        return visit.missing().await;
    };
    let wanted: Wanted = visit.request.query().await?;
    let next = wanted.next.as_deref().and_then(return_path);
    let is_check = wanted.confirm && visit.person.is_some();
    if visit.person.is_some() && !is_check {
        return go(next.unwrap_or(HOME));
    }
    let left = Left::now(next.map(str::to_owned), is_check);
    let page = there.page(&left);
    visit.session.put(LEFT, left);
    go(&page)
}

#[derive(Debug)]
#[laravel::query]
pub struct Brought {
    code: String,
    state: String,
}

pub async fn back(session: Session, request: Request) -> laravel::Result<Response> {
    let mut visit = Visit::begin(session, request).await?;
    let Some(there) = there() else {
        return visit.missing().await;
    };
    let brought: Brought = visit.request.query().await?;
    // Taken out, so that it's good for one try. Another browser has none, and so has whoever was sent this link.
    let left: Option<Left> = visit.session.pull(LEFT);
    let Some(left) = left.filter(|left| left.state == brought.state) else {
        // Somebody's code for this site is on its way to nowhere. Whoever sent it here may have more plans with it.
        if rate_limits::attempt(USE_UP_CODE, visit.request.ip()).await?.is_ok() {
            use_up(&there, &brought.code).await;
        }
        // They're in already when the page was opened twice.
        return match visit.person {
            Some(_) => go(HOME),
            None => refused(&visit, "from-there-again").await,
        };
    };
    let counted = match rate_limits::attempt(SIGN_IN_FROM_THERE, visit.request.ip()).await? {
        Ok(counted) => counted,
        Err(too_many) => return visit.slow_down(too_many).await,
    };
    let Some(visitor) = who_came(&there, &left, &brought.code).await else {
        if left.is_check {
            visit.warn("from-there-again")?;
            return confirm_first(left.next.as_deref().unwrap_or(HOME));
        }
        return refused(&visit, "from-there-again").await;
    };
    counted.take_back().await?;
    match (arrives(&visitor, visit.request.ip()).await?, left.is_check) {
        (Came::First(person), _) => {
            signed_in(&visit, person, &visitor).await?;
            visit.language = visitor.language;
            visit.say("setup-done")?;
            go(HOME)
        }
        (Came::User(person), false) => {
            signed_in(&visit, person, &visitor).await?;
            go(left.next.as_deref().unwrap_or(HOME))
        }
        (Came::User(person), true) => confirmed(&visit, person, &visitor, left.next.as_deref().unwrap_or(HOME)).await,
        (Came::Stranger, _) => refused(&visit, "from-there-stranger").await,
    }
}

/// Say why, on the page that has the button.
async fn refused(visit: &Visit, why: &str) -> laravel::Result<Response> {
    let page = if setup::is_done().await? { SIGN_IN } else { FIRST };
    visit.go_warning(page, why).await
}

async fn signed_in(visit: &Visit, person: Uuid, visitor: &Visitor) -> laravel::Result<()> {
    let round = people::find(person).await?.map_or(0, |person| person.round);
    session::signed_in(&visit.session, person, round, KEY, Proof::Login).await?;
    // Somebody who signed in there last week isn't checked by coming here.
    session::login_proved(&visit.session, not_later_than_now(visitor.proved_at.unwrap_or(0)));
    people::note_sign_in(visit.by(person), KEY).await
}

async fn confirmed(visit: &Visit, person: Uuid, visitor: &Visitor, next: &str) -> laravel::Result<Response> {
    let is_same = visit.person.as_ref().is_some_and(|here| here.id == person);
    let (true, Some(at)) = (is_same, visitor.proved_at) else {
        visit.warn("from-there-again")?;
        return confirm_first(next);
    };
    session::proved_again(&visit.session, Proof::Login)?;
    session::login_proved(&visit.session, not_later_than_now(at));
    audit::record(visit.by(person), Action::Confirmed, None, Some(KEY)).await?;
    go(next)
}

/// The clock over there can be a little ahead of ours.
fn not_later_than_now(at: i64) -> i64 {
    at.min(session::now().as_second())
}
