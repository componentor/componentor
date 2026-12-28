//! How someone signs in, and what happened to that lately (record 0003, Decisions 17 and 41 to 45).

use laravel::prelude::*;
use laravel::resolve;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use super::visitor::{current, go, page};
use crate::audit;
use crate::changes::describe;
use crate::safety::{self, Period};
use crate::second_step::{self, FEW};
use crate::sign_in::Providers;
use crate::{passkeys, people};

pub const SECURITY: &str = "/account/security";
const SIGN_IN_PAGE: &str = "/sign-in";

/// Something that changed in the account, in words.
#[derive(Debug, Serialize)]
pub struct Change {
    text: String,
    times: i64,
    pub at: Timestamp,
}

/// The changes of the last 30 days, with the latest first.
pub async fn changes_of(person: Uuid, providers: &Providers) -> laravel::Result<Vec<Change>> {
    let changes = audit::changes(person).await?.into_iter();
    Ok(changes
        .map(|change| Change {
            text: describe(
                &change.action,
                &change.provider.map(|key| providers.name(&key)).unwrap_or_default(),
            ),
            times: change.times,
            at: change.last_at,
        })
        .collect())
}

/// Someone who couldn't show that they are this person.
#[derive(Debug, Serialize)]
pub struct Failure {
    /// The login that they got past, if they did.
    login: Option<String>,
    days: usize,
    pub at: Timestamp,
}

/// Those of the last 30 days.
pub async fn failures_of(person: Uuid, providers: &Providers) -> laravel::Result<Vec<Failure>> {
    let failures = audit::failures(person).await?.into_iter();
    Ok(failures
        .map(|failures| Failure {
            login: failures.provider.map(|key| providers.name(&key)),
            days: failures.days,
            at: failures.last_at,
        })
        .collect())
}

pub async fn show(session: Session) -> laravel::Result<Response> {
    #[derive(Serialize)]
    struct Login {
        id: Uuid,
        provider: String,
        email: Option<String>,
    }

    let Some(person) = current(&session).await? else {
        return go(SIGN_IN_PAGE);
    };
    let providers = resolve::<Providers>().await?;
    let logins: Vec<_> = people::logins(person.id)
        .await?
        .into_iter()
        .map(|login| Login {
            id: login.id,
            provider: providers.name(&login.provider),
            email: login.email,
        })
        .collect();
    let codes_left = second_step::codes_left(person.id).await?;
    let data = data! {
        logins, codes_left,
        few_codes => codes_left <= FEW,
        passkeys => passkeys::list(person.id).await?,
        second_step => second_step::of(person.id).await?,
        changes => changes_of(person.id, &providers).await?,
        failures => failures_of(person.id, &providers).await?,
        undo_until => safety::period(person.id).await?.map(Period::until),
    };
    page(&session, "security", data).await
}
