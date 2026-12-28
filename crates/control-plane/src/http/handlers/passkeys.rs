//! Passkeys: for signing in, as the second step and for a fresh check, and adding and removing them
//! (record 0003, Decisions 42 to 44).
//!
//! The passkey script asks here what to ask the device, and then sends the device's answer as a
//! form, so everything after that is an ordinary page.

use std::net::IpAddr;

use laravel::prelude::*;
use laravel::resolve;
use laravel::str::Uuid;
use serde::Serialize;

use super::account::confirmed;
use super::blocked;
use super::second_step::{complete, halfway, too_late};
use super::security::SECURITY;
use super::sign_in::onward;
use super::visitor::{
    RECOVERY_CODES, TooLate, asker, confirm_first, current, go, go_too_late, is_fresh, page, say, slow_down, warn,
};
use crate::audit::{self, Action, By};
use crate::bans;
use crate::http::return_path;
use crate::passkeys::{self, Added, MOST, Proved, Purpose, Question};
use crate::people::{self, Entry, Removed};
use crate::rate_limits::{self, PASSKEY, PASSKEY_START};
use crate::second_step;
use crate::session::{self, Proof};
use crate::sign_in::{Half, NewLogin, Providers, readable};

const ACCOUNT: &str = "/account";
const SIGN_IN_PAGE: &str = "/sign-in";
const NEW_LOGIN: &str = "/sign-in/new-login";
const SECOND_STEP: &str = "/sign-in/second-step";
const NEW: &str = "/account/passkeys/new";

/// The longest name for a passkey, in letters.
const NAME: usize = 60;

#[derive(Debug)]
#[laravel::input]
pub struct Ask {
    #[serde(rename = "for")]
    purpose: Purpose,
    next: Option<String>,
}

/// What the script gets.
fn answer(what: impl Serialize) -> laravel::Result<Response> {
    Ok(Json(what).into_response())
}

/// The script shows this text next to the button.
fn problem(text: &str) -> laravel::Result<Response> {
    answer(data! { problem => text })
}

/// The script goes to this page.
fn elsewhere(path: &str) -> laravel::Result<Response> {
    answer(data! { go => path })
}

const NONE: &str = "There’s no passkey on this account.";
const WAIT: &str = "You’ve tried many times. Please wait a few minutes, or use another way.";

pub async fn ask(session: Session, request: Request) -> laravel::Result<Response> {
    if rate_limits::attempt(PASSKEY_START, request.ip()).await?.is_err() {
        return problem(WAIT);
    }
    let form: Ask = request.parse()?;
    let next = form.next.as_deref().and_then(return_path).map(str::to_owned);
    if let Some(person) = session::person(&session)
        && form.purpose != Purpose::Confirm
        && bans::is_blocked(person).await?
    {
        return elsewhere(blocked::PAGE);
    }
    let person = match form.purpose {
        Purpose::SignIn => {
            // Neither a login that someone left waiting here, nor half a sign-in, has to do with this.
            NewLogin::forget(&session);
            Half::forget(&session);
            return answer(passkeys::ask_anyone(&session, form.purpose, next)?);
        }
        Purpose::Join => return answer(passkeys::ask_anyone(&session, form.purpose, next)?),
        Purpose::SecondStep => halfway(&session).await?.map(|half| half.person),
        Purpose::Confirm => current(&session).await?.map(|person| person.id),
        Purpose::Add => return elsewhere(NEW),
    };
    let Some(person) = person else {
        return elsewhere(SIGN_IN_PAGE);
    };
    match passkeys::ask(&session, form.purpose, person, next).await? {
        Some(options) => answer(options),
        None => problem(NONE),
    }
}

#[derive(Debug)]
#[laravel::input]
pub struct Answer {
    reply: Option<String>,
}

pub async fn finish(session: Session, request: Request) -> laravel::Result<Response> {
    if let Err(too_many) = rate_limits::attempt(PASSKEY, request.ip()).await? {
        return slow_down(&session, too_many).await;
    }
    let form: Answer = request.parse()?;
    let Some(question) = Question::take(&session) else {
        return go_too_late(&session, ACCOUNT, TooLate::Passkey).await;
    };
    let proved = match serde_json::from_str(form.reply.as_deref().unwrap_or_default()) {
        Ok(reply) => passkeys::check(&reply, &question).await?,
        Err(_) => Proved::Nothing,
    };
    let Entry { person, round } = match proved {
        Proved::Person(entry) => entry,
        Proved::Copied { person, passkey } => {
            let by = By {
                person,
                ip: request.ip(),
            };
            audit::record(by, Action::PasskeyRefused, Some(passkey), None).await?;
            warn(
                &session,
                "This passkey was refused, because it may have been copied. Use another way, and then remove it from your account.",
            );
            return back(&question);
        }
        Proved::Nothing => {
            note_failure(&session, &question, request.ip()).await?;
            warn(
                &session,
                "That passkey didn’t work here. Please try again, or use another way.",
            );
            return back(&question);
        }
    };

    let by = By {
        person,
        ip: request.ip(),
    };
    match question.purpose {
        // It counts as both steps, because the device has checked who holds it (Decision 43).
        Purpose::SignIn | Purpose::Join => {
            Half::forget(&session);
            session::signed_in(&session, person, round, passkeys::KEY, Proof::Strong).await?;
            people::note_sign_in(by, passkeys::KEY).await?;
            onward(&session, question.purpose == Purpose::Join, question.next.as_deref()).await
        }
        Purpose::SecondStep => match halfway(&session).await? {
            Some(half) if half.person == person => complete(&session, by, half, passkeys::KEY).await,
            _ => too_late(&session).await,
        },
        Purpose::Confirm => match current(&session).await? {
            Some(current) if current.id == person => {
                let next = question.next.as_deref().unwrap_or(ACCOUNT);
                confirmed(&session, by, passkeys::KEY, next).await
            }
            _ => go(SIGN_IN_PAGE),
        },
        Purpose::Add => go(NEW),
    }
}

/// Someone who got past a login, or is at a browser that is signed in, had no passkey that fits.
async fn note_failure(session: &Session, question: &Question, ip: IpAddr) -> laravel::Result<()> {
    let Some(person) = question.person else { return Ok(()) };
    let by = By { person, ip };
    match (question.purpose, Half::waiting(session)) {
        (Purpose::SecondStep, Some(half)) if half.person == person => {
            audit::record_failure(by, Action::SecondStepFailed, Some(&half.identity.provider)).await
        }
        (Purpose::Confirm, _) if session::person(session) == Some(person) => {
            audit::record_failure(by, Action::ConfirmFailed, None).await
        }
        _ => Ok(()),
    }
}

/// The page where the question was asked.
fn back(question: &Question) -> laravel::Result<Response> {
    match question.purpose {
        Purpose::SignIn => go(SIGN_IN_PAGE),
        Purpose::Join => go(NEW_LOGIN),
        Purpose::SecondStep => go(SECOND_STEP),
        Purpose::Confirm => confirm_first(question.next.as_deref().unwrap_or(ACCOUNT)),
        Purpose::Add => go(NEW),
    }
}

pub async fn new(session: Session) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    if !is_fresh(&session, &person).await? {
        return confirm_first(NEW);
    }
    let first = !passkeys::has_any(person.id).await?;
    let begins = !second_step::has_strong_proof(person.id).await?;
    page(&session, "new-passkey", data! { first, begins }).await
}

pub async fn ask_for_new(session: Session, request: Request) -> laravel::Result<Response> {
    if rate_limits::attempt(PASSKEY_START, request.ip()).await?.is_err() {
        return problem(WAIT);
    }
    let Some(person) = current(&session).await? else {
        return elsewhere(SIGN_IN_PAGE);
    };
    if !is_fresh(&session, &person).await? {
        return elsewhere(&format!("/account/confirm?next={NEW}"));
    }
    answer(passkeys::ask_for_new(&session, &person).await?)
}

#[derive(Debug)]
#[laravel::input]
pub struct New {
    name: Option<String>,
    reply: Option<String>,
}

pub async fn add(session: Session, request: Request) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    if !is_fresh(&session, &person).await? {
        return confirm_first(NEW);
    }
    if let Err(too_many) = rate_limits::attempt(PASSKEY, request.ip()).await? {
        return slow_down(&session, too_many).await;
    }
    let form: New = request.parse()?;
    let name: String = readable(form.name.as_deref().unwrap_or_default())
        .chars()
        .take(NAME)
        .collect();
    let name = if name.is_empty() { "Passkey" } else { name.trim_end() };

    let added = match (
        Question::take(&session),
        serde_json::from_str(form.reply.as_deref().unwrap_or_default()),
    ) {
        (Some(question), Ok(reply)) => passkeys::add(asker(&person, &request), name, &reply, &question).await?,
        _ => Added::No,
    };
    match added {
        Added::Done => {}
        Added::Full => {
            warn(
                &session,
                format!("An account can have at most {MOST} passkeys. Remove one that you no longer use first."),
            );
            return go(SECURITY);
        }
        Added::No => {
            warn(&session, "The passkey couldn’t be added. Please try again.");
            return go(NEW);
        }
    }
    session::sign_in_methods_changed(&session)?;
    session::proved_again(&session, Proof::Strong)?;
    // Whoever loses their only passkey can't pass a fresh check without them.
    if second_step::codes_left(person.id).await? == 0 {
        say(
            &session,
            "Your passkey is ready. Now save recovery codes, for when you lose it.",
        );
        return go(RECOVERY_CODES);
    }
    say(&session, "Your passkey is ready. You can sign in with it from now on.");
    go(SECURITY)
}

pub async fn remove(Params(id): Params<Uuid>, session: Session, request: Request) -> laravel::Result<Response> {
    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    if !is_fresh(&session, &person).await? {
        return confirm_first(SECURITY);
    }
    let providers = resolve::<Providers>().await?;
    let had_codes = second_step::codes_left(person.id).await? > 0;
    match passkeys::remove(asker(&person, &request), id, &providers.keys()).await? {
        Removed::Done(name) => {
            session::sign_in_methods_changed(&session)?;
            let codes = if had_codes && second_step::codes_left(person.id).await? == 0 {
                " Your recovery codes went with it, because they only stand in for a passkey."
            } else {
                ""
            };
            say(
                &session,
                format!(
                    "“{name}” is removed and no longer opens your account. You can delete it on your device too.{codes}"
                ),
            );
        }
        Removed::LastOne => warn(
            &session,
            "That’s your only way in, so it can’t be removed. Connect a login or add another passkey first.",
        ),
        Removed::LastSecondStep => warn(
            &session,
            "Without this passkey you’d have no second step. Add an authenticator app or another passkey first, or turn two-factor sign-in off.",
        ),
        Removed::NotTheirs | Removed::NotYet { .. } => warn(&session, "That passkey isn’t on your account."),
    }
    go(SECURITY)
}
