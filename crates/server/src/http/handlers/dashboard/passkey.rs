//! What the passkey script gets, and what a device's answer proves.

use componentor_accounts::audit::{self, Action};
use componentor_accounts::passkeys::{self, NewPasskey, Owner, Proved, Purpose, Question};
use componentor_accounts::people::Entry;
use componentor_accounts::rate_limits::{self, PASSKEY, PASSKEY_START};
use laravel::prelude::*;
use laravel::str::Uuid;
use serde::Serialize;

use super::visit::Visit;
use crate::{changes, site};

/// The ID of someone who isn't a user yet, while their device makes a passkey.
const NEWCOMER: &str = "dashboard.newcomer";

/// What the device's answer comes back in.
#[derive(Debug)]
#[laravel::input]
pub struct Answer {
    pub reply: Option<String>,
}

pub fn answer(what: impl Serialize) -> laravel::Result<Response> {
    Ok(Json(what).into_response())
}

/// The script shows this text next to the button.
pub fn problem(visit: &Visit, name: &str) -> laravel::Result<Response> {
    answer(data! { problem => visit.text(name)? })
}

/// The script goes to this page.
pub fn elsewhere(path: &str) -> laravel::Result<Response> {
    answer(data! { go => path })
}

/// Count one more question from this address. Says whether there are too many.
pub async fn too_many_questions(visit: &Visit) -> laravel::Result<bool> {
    let counted = rate_limits::attempt(PASSKEY_START, visit.request.ip()).await?;
    Ok(counted.is_err())
}

/// Ask a device to make the first passkey of someone who isn't a user yet.
pub async fn ask_newcomer(visit: &Visit, name: &str, email: &str, title: Option<&str>) -> laravel::Result<Response> {
    let id = changes::uuid(changes::new_id()?);
    visit.session.put(NEWCOMER, id);
    let site = match title {
        Some(title) => title.to_owned(),
        None => site::title().await?,
    };
    let owner = Owner {
        id,
        name,
        email,
        site: &site,
    };
    answer(passkeys::ask_for_new(&visit.session, owner).await?)
}

/// The answer to [`ask_newcomer`], and whom it's for. It can be used once.
pub fn newcomer(visit: &Visit, reply: &str) -> Option<(Uuid, NewPasskey, Question)> {
    let id: Uuid = visit.session.pull(NEWCOMER)?;
    let question = Question::take(&visit.session).filter(|question| question.person == Some(id))?;
    Some((id, serde_json::from_str(reply).ok()?, question))
}

/// What came of a passkey that someone used.
pub enum Used {
    /// Whose it is, and where they were going.
    By(Entry, Option<String>),
    /// No question waited for it here, also when nobody asked one.
    TooLate,
    /// It proved nothing, and the next page says why.
    No(Option<String>),
    /// Too many tries.
    Refused(Response),
}

/// Check an answer that was asked for `purpose`.
pub async fn check(visit: &Visit, purpose: Purpose) -> laravel::Result<Used> {
    if let Err(too_many) = rate_limits::attempt(PASSKEY, visit.request.ip()).await? {
        return Ok(Used::Refused(visit.slow_down(too_many).await?));
    }
    let form: Answer = visit.request.parse()?;
    let Some(question) = Question::take(&visit.session).filter(|question| question.purpose == purpose) else {
        return Ok(Used::TooLate);
    };
    let proved = match serde_json::from_str(form.reply.as_deref().unwrap_or_default()) {
        Ok(reply) => passkeys::check(&reply, &question).await?,
        Err(_) => Proved::Nothing,
    };
    match proved {
        Proved::Person(entry) => return Ok(Used::By(entry, question.next)),
        Proved::Copied { person, passkey } => {
            audit::record(visit.by(person), Action::PasskeyRefused, Some(passkey), None).await?;
            visit.warn("passkey-copied")?;
        }
        Proved::Nothing => {
            if let Some(person) = question.person {
                audit::record_failure(visit.by(person), Action::ConfirmFailed, None).await?;
            }
            visit.warn("passkey-wrong")?;
        }
    }
    Ok(Used::No(question.next))
}
