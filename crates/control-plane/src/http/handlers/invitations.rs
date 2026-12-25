//! Where an invitation link leads (record 0003, Decision 14). What someone is invited to is on the page before they
//! join, also for someone who has yet to sign in.
//!
//! The code in a link comes after the `#`, so this page has it only when a script sends it on. Without scripts, people
//! paste the link into the form. After that the browser's session knows which invitation it has opened, and the code is
//! gone from everywhere here.

use laravel::prelude::*;
use laravel::str::Uuid;

use super::organizations::address_of;
use super::visitor::{asker, current, go, page, say, slow_down, warn};
use crate::http::middleware::{said, saying};
use crate::organizations::invitations::{Accepted, Leads};
use crate::organizations::{self, invitations};
use crate::rate_limits::{self, OPEN_INVITATION};
use crate::roles::Role;
use crate::second_step;

/// The page that every link leads to.
pub const PAGE: &str = "/invitation";
pub const OPENED_PAGE: &str = "/invitation/opened";
const SIGN_IN_PAGE: &str = "/sign-in";

/// The invitation that this browser has opened.
const OPENED: &str = "opened_invitation";

/// Said in the address, because someone who isn't signed in may have no session.
const OVER: &str = "over";
const CLOSED: &str = "closed";

/// Longer than any link that we make.
const LONGEST: usize = 1000;

pub async fn show(session: Session, request: Request) -> laravel::Result<Response> {
    let said = said(&request, &[OVER, CLOSED]);
    let data = data! { is_over => said == Some(OVER), is_closed => said == Some(CLOSED) };
    page(&session, "invitation", data).await
}

#[derive(Debug)]
#[laravel::input]
pub struct Code {
    /// The code, or the whole link.
    code: Option<String>,
}

/// Every link that doesn't work gets the same answer, whatever the reason.
fn over(session: &Session) -> laravel::Result<Response> {
    session.forget(OPENED);
    go(&saying(PAGE, OVER))
}

/// Nobody can join the organization right now. It doesn't say why, or which one it is.
fn closed(session: &Session) -> laravel::Result<Response> {
    session.forget(OPENED);
    go(&saying(PAGE, CLOSED))
}

/// A `POST`, so that no log has the code.
pub async fn open(session: Session, request: Request) -> laravel::Result<Response> {
    // Before the code is looked at, so that nobody can guess for free.
    if let Err(too_many) = rate_limits::attempt(OPEN_INVITATION, request.ip()).await? {
        return slow_down(&session, too_many).await;
    }
    let form: Code = request.parse()?;
    let typed = form.code.unwrap_or_default();
    let code = typed.trim().rsplit('#').next().unwrap_or_default();
    if code.is_empty() || typed.len() > LONGEST {
        return over(&session);
    }
    match invitations::open(code).await? {
        Leads::To(id) => {
            session.put(OPENED, id);
            go(OPENED_PAGE)
        }
        Leads::Closed => closed(&session),
        Leads::Over => over(&session),
    }
}

/// Where someone goes who opened an invitation and has signed in or got an account since.
pub fn waiting(session: &Session) -> Option<&'static str> {
    session.get::<Uuid>(OPENED).map(|_| OPENED_PAGE)
}

pub async fn opened(session: Session) -> laravel::Result<Response> {
    let Some(id) = session.get::<Uuid>(OPENED) else {
        return go(PAGE);
    };
    let invitation = match invitations::opened(id).await? {
        Leads::To(invitation) => invitation,
        Leads::Closed => return closed(&session),
        Leads::Over => return over(&session),
    };
    let person = current(&session).await?;
    let (mut role_now, mut has_two_factor) = (None, false);
    if let Some(person) = &person {
        let organization = organizations::find(person.id, invitation.organization).await?;
        role_now = organization.map(|organization| organization.role.map(Role::as_str));
        has_two_factor = second_step::is_on(person.id).await?;
    }
    let data = data! {
        id, organization => invitation.organization, name => invitation.name, role => invitation.role.as_str(),
        needs_two_factor => invitation.needs_two_factor, until => invitation.expires_at, has_two_factor,
        is_member => role_now.is_some(), role_now => role_now.flatten(),
        person => person.map(|person| data! { name => person.name, email => person.email }),
        next => OPENED_PAGE,
    };
    page(&session, "invitation-opened", data).await
}

#[derive(Debug)]
#[laravel::input]
pub struct Accept {
    /// The invitation that the page showed. Another window may have opened another one since.
    invitation: Option<Uuid>,
}

pub async fn accept(session: Session, request: Request) -> laravel::Result<Response> {
    let Some(id) = session.get::<Uuid>(OPENED) else {
        return go(PAGE);
    };
    let Some(person) = current(&session).await? else {
        return go(&format!("{SIGN_IN_PAGE}?next={OPENED_PAGE}"));
    };
    let form: Accept = request.parse()?;
    if form.invitation != Some(id) {
        warn(
            &session,
            "You’ve opened another invitation since, in another window. This is the last one. Nothing has changed.",
        );
        return go(OPENED_PAGE);
    }
    match invitations::accept(asker(&person, &request), id).await? {
        Accepted::Done(organization) => {
            session.forget(OPENED);
            say(&session, "Welcome. You’re a member now.");
            go(&address_of(organization))
        }
        Accepted::Already(organization) => {
            session.forget(OPENED);
            say(
                &session,
                "You belonged to this organization already. Nothing has changed.",
            );
            go(&address_of(organization))
        }
        Accepted::Closed => closed(&session),
        Accepted::Over => over(&session),
        Accepted::Nobody => go(SIGN_IN_PAGE),
    }
}

/// "Not now". The link still works.
pub async fn forget(session: Session) -> laravel::Result<Response> {
    session.forget(OPENED);
    match current(&session).await? {
        Some(_) => go("/account"),
        None => go("/"),
    }
}
