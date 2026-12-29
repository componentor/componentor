//! Signing in with a passkey, a password, a recovery code, or a link from the server, and signing out.

use componentor_accounts::audit::Action;
use componentor_accounts::http::return_path;
use componentor_accounts::passkeys::{self, Purpose};
use componentor_accounts::people::{TRIES, round};
use componentor_accounts::second_step::{self, Tried};
use componentor_accounts::{audit, session};
use componentor_core::access::users::address;
use laravel::db;
use laravel::prelude::*;
use laravel::str::Uuid;

use super::passkey::{self, Used, answer, problem, too_many_questions};
use super::profile::{PAGE as PROFILE, PASSWORD};
use super::visit::{HOME, SIGN_IN, Visit, go};
use crate::people::links::{self, Link};
use crate::people::passwords::{self, Typed};
use crate::people::{self, from_there, passkeys_work, setup, with_email};

const CODE: &str = "/dashboard/sign-in/code";
pub const LINK: &str = "/dashboard/sign-in/link";

/// The link that this browser opened.
pub const OPENED: &str = "dashboard.sign_in_link";

#[derive(Debug)]
#[laravel::input]
pub struct Next {
    pub next: Option<String>,
}

impl Next {
    /// One of our own paths, or nothing.
    pub fn path(&self) -> Option<&str> {
        self.next.as_deref().and_then(return_path)
    }
}

/// The same, in the address of a page.
#[derive(Debug)]
#[laravel::query]
pub struct Wanted {
    next: Option<String>,
}

impl From<Wanted> for Next {
    fn from(Wanted { next }: Wanted) -> Self {
        Self { next }
    }
}

pub async fn show(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let form: Next = visit.request.query::<Wanted>().await?.into();
    if visit.person.is_some() {
        return go(form.path().unwrap_or(HOME));
    }
    if !setup::is_done().await? {
        return go("/dashboard/setup");
    }
    page(&visit, form.path(), None, None).await
}

/// The page with what was typed, and what is wrong with it.
async fn page(
    visit: &Visit,
    next: Option<&str>,
    email: Option<&str>,
    error: Option<&str>,
) -> laravel::Result<Response> {
    let error = error.map(|name| visit.text(name)).transpose()?;
    let failed = error.is_some();
    let from_there = from_there::there().is_some();
    let page = visit
        .page(
            "sign-in",
            data! { next, email, error, from_there, passkeys_work => passkeys_work() },
        )
        .await?;
    Ok(if failed {
        page.with_status(StatusCode::UNPROCESSABLE_ENTITY)
    } else {
        page
    })
}

#[derive(Debug)]
#[laravel::input]
pub struct WithPassword {
    email: Option<String>,
    password: Option<Typed>,
    next: Option<String>,
}

/// The answer never says whether the address is known, and neither does the time it takes.
pub async fn with_password(session: Session, request: Request) -> laravel::Result<Response> {
    let mut visit = Visit::begin(session, request).await?;
    let form: WithPassword = visit.request.parse()?;
    let next = Next { next: form.next };
    let email = form.email.unwrap_or_default();
    let password = form.password.unwrap_or_else(|| Typed::new(""));
    match passwords::sign_in(&email, &password, visit.request.ip()).await? {
        passwords::Tried::Right(entry) => {
            visit.signed_in(entry.person, entry.round, passwords::KEY).await?;
            go(next.path().unwrap_or(HOME))
        }
        passwords::Tried::Wrong => page(&visit, next.path(), Some(&email), Some("password-wrong")).await,
        passwords::Tried::TooMany(too_many) => visit.slow_down(too_many).await,
    }
}

pub async fn ask(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    if too_many_questions(&visit).await? {
        return problem(&visit, "passkey-wait");
    }
    let form: Next = visit.request.parse()?;
    let next = form.path().map(str::to_owned);
    answer(passkeys::ask_anyone(&visit.session, Purpose::SignIn, next)?)
}

pub async fn with_passkey(session: Session, request: Request) -> laravel::Result<Response> {
    let mut visit = Visit::begin(session, request).await?;
    match passkey::check(&visit, Purpose::SignIn).await? {
        Used::By(entry, next) => {
            visit.signed_in(entry.person, entry.round, passkeys::KEY).await?;
            go(next.as_deref().unwrap_or(HOME))
        }
        Used::TooLate => visit.go_warning(SIGN_IN, "passkey-too-late").await,
        Used::No(_) => go(SIGN_IN),
        Used::Refused(page) => Ok(page),
    }
}

pub async fn code(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    visit.page("sign-in-code", data! {}).await
}

#[derive(Debug)]
#[laravel::input]
pub struct WithCode {
    email: Option<String>,
    code: Option<String>,
}

/// A recovery code for someone who has lost their passkey, or forgotten their password. The answer never says whether the address is known.
pub async fn with_code(session: Session, request: Request) -> laravel::Result<Response> {
    let mut visit = Visit::begin(session, request).await?;
    let form: WithCode = visit.request.parse()?;
    let person = match address(form.email.as_deref().unwrap_or_default()) {
        Some(email) => with_email(&email).await?,
        None => None,
    };
    // Nobody has this ID, so an unknown address takes the same way as a known one.
    let person = person.unwrap_or_else(Uuid::nil);
    // Read before the code is checked, so that a change at the same moment ends this session too.
    let round = round(person).await?;
    let code = form.code.as_deref().unwrap_or_default();
    match (second_step::try_recovery_code(visit.by(person), code).await?, round) {
        (Tried::Right(used), Some(round)) => {
            visit.signed_in(person, round, used.key()).await?;
            // Straight to what they must have forgotten, or to where they can replace what they lost.
            let (say, path) = match (passkeys::has_any(person).await?, passwords::has(person).await?) {
                (false, true) => ("signed-in-with-code-password", PASSWORD),
                (true, true) => ("signed-in-with-code-both", PROFILE),
                _ => ("signed-in-with-code", PROFILE),
            };
            visit.say(say)?;
            go(path)
        }
        (Tried::TooMany(too_many), _) => visit.slow_down(too_many).await,
        _ => visit.go_warning(CODE, "code-wrong").await,
    }
}

async fn opened(visit: &Visit) -> laravel::Result<Option<(Link, people::Person)>> {
    let Some(id) = visit.session.get::<Uuid>(OPENED) else {
        return Ok(None);
    };
    let Some(link) = links::get(links::Purpose::SignIn, id).await? else {
        return Ok(None);
    };
    let person = match link.person_id {
        Some(person) => people::find(person).await?,
        None => None,
    };
    Ok(person.map(|person| (link, person)))
}

pub async fn link(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    match opened(&visit).await? {
        Some((_, person)) => {
            visit
                .page("sign-in-link", data! { name => person.name, email => person.email })
                .await
        }
        None => go(SIGN_IN),
    }
}

pub async fn with_link(session: Session, request: Request) -> laravel::Result<Response> {
    let mut visit = Visit::begin(session, request).await?;
    let used = match opened(&visit).await? {
        Some((link, person)) if links::use_up(links::Purpose::SignIn, link.id).await? => Some(person),
        _ => None,
    };
    visit.session.forget(OPENED);
    let Some(person) = used else {
        return visit.go_warning(SIGN_IN, "sign-in-link-over").await;
    };
    visit.signed_in(person.id, person.round, "server_link").await?;
    // Whoever needed a link has no other way in at this moment, so they get one before anything else.
    if passwords::has(person.id).await? {
        visit.say("signed-in-new-password")?;
        return go(PASSWORD);
    }
    if passkeys_work() {
        if passkeys::has_any(person.id).await? {
            return go(HOME);
        }
        visit.say("add-a-passkey")?;
        return go("/dashboard/profile/passkeys/new");
    }
    visit.say("add-a-password")?;
    go(PASSWORD)
}

pub async fn sign_out(session: Session) -> laravel::Result<Response> {
    session::sign_out(&session)?;
    go(SIGN_IN)
}

/// Take away every sign-in of this person but the one that asks.
pub async fn end_others(visit: &Visit, person: &people::Person) -> laravel::Result<bool> {
    let asker = visit.asker(person);
    let done = db::transaction_with_attempts(TRIES, async |_| {
        if !componentor_accounts::people::lock_for(asker).await? {
            return Ok(false);
        }
        componentor_accounts::people::start_new_round(asker).await?;
        audit::record(asker.by, Action::SignedOutEverywhere, None, None).await?;
        Ok(true)
    })
    .await?;
    if done {
        session::only_this_one(&visit.session, asker.next_round()).await?;
    }
    Ok(done)
}
