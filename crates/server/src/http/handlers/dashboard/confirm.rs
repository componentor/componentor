//! "Is it still you?", before a change that matters (record 0003, Decision 44).

use componentor_accounts::audit::{self, Action};
use componentor_accounts::passkeys::{self, Purpose};
use componentor_accounts::second_step::{self, CONFIRMING, Tried};
use componentor_accounts::session::{self, Proof};
use laravel::prelude::*;

use super::passkey::{self, Used, answer, elsewhere, problem, too_many_questions};
use super::sign_in::{Next, Wanted};
use super::visit::{HOME, SIGN_IN, Visit, confirm_first, go, has_passkey};
use crate::people::from_there;
use crate::people::passwords::{self, Typed};

pub async fn show(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return go(SIGN_IN);
    };
    let form: Next = visit.request.query::<Wanted>().await?.into();
    let next = form.path().unwrap_or(HOME);
    if visit.is_fresh().await? {
        return go(next);
    }
    let has_codes = second_step::codes_left(person.id).await? > 0;
    let has_passkey = has_passkey(person.id).await?;
    let has_password = passwords::has(person.id).await?;
    // Whoever can do better isn't asked for less.
    let from_there = !has_passkey && !has_password && !has_codes && from_there::has_account(person.id).await?;
    visit
        .page(
            "confirm",
            data! { next, has_passkey, has_password, has_codes, from_there, email => person.email },
        )
        .await
}

pub async fn ask(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return elsewhere(SIGN_IN);
    };
    if too_many_questions(&visit).await? {
        return problem(&visit, "passkey-wait");
    }
    let form: Next = visit.request.parse()?;
    let next = form.path().map(str::to_owned);
    match passkeys::ask(&visit.session, Purpose::Confirm, person.id, next).await? {
        Some(options) => answer(options),
        None => problem(&visit, "passkey-none"),
    }
}

pub async fn with_passkey(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return go(SIGN_IN);
    };
    match passkey::check(&visit, Purpose::Confirm).await? {
        Used::By(entry, next) if entry.person == person.id => {
            session::proved_again(&visit.session, Proof::Strong)?;
            audit::record(visit.by(person.id), Action::Confirmed, None, Some(passkeys::KEY)).await?;
            go(next.as_deref().unwrap_or(HOME))
        }
        Used::By(..) => go(SIGN_IN),
        Used::TooLate => {
            visit.warn("passkey-too-late")?;
            confirm_first(HOME)
        }
        Used::No(next) => confirm_first(next.as_deref().unwrap_or(HOME)),
        Used::Refused(page) => Ok(page),
    }
}

#[derive(Debug)]
#[laravel::input]
pub struct WithPassword {
    password: Option<Typed>,
    next: Option<String>,
}

pub async fn with_password(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return go(SIGN_IN);
    };
    let form: WithPassword = visit.request.parse()?;
    let next = Next { next: form.next };
    let next = next.path().unwrap_or(HOME);
    let by = visit.by(person.id);
    let password = form.password.unwrap_or_else(|| Typed::new(""));
    match passwords::confirm(by, &password).await? {
        // Whatever changed the password since then has signed this browser out, unless it's the one that did.
        passwords::Tried::Right(entry) if entry.round == person.round => {
            session::proved_again(&visit.session, Proof::Strong)?;
            audit::record(by, Action::Confirmed, None, Some(passwords::KEY)).await?;
            go(next)
        }
        passwords::Tried::Right(_) => go(SIGN_IN),
        passwords::Tried::TooMany(too_many) => visit.slow_down(too_many).await,
        passwords::Tried::Wrong => {
            visit.warn("password-wrong-here")?;
            confirm_first(next)
        }
    }
}

#[derive(Debug)]
#[laravel::input]
pub struct WithCode {
    code: Option<String>,
    next: Option<String>,
}

pub async fn with_code(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return go(SIGN_IN);
    };
    let form: WithCode = visit.request.parse()?;
    let next = Next { next: form.next };
    let next = next.path().unwrap_or(HOME);
    let by = visit.by(person.id);
    match second_step::try_code(by, form.code.as_deref().unwrap_or_default(), CONFIRMING).await? {
        Tried::Right(used) => {
            session::proved_again(&visit.session, Proof::Strong)?;
            audit::record(by, Action::Confirmed, None, Some(used.key())).await?;
            go(next)
        }
        Tried::TooMany(too_many) => visit.slow_down(too_many).await,
        Tried::Wrong | Tried::Paused => {
            audit::record_failure(by, Action::ConfirmFailed, None).await?;
            visit.warn("code-wrong")?;
            confirm_first(next)
        }
    }
}
