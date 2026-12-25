//! The safety period (record 0003, Decision 44).
//!
//! From the first passkey or second step on, a login is no longer enough to change how someone gets in. So
//! whoever steals a login and adds a passkey first would lock the owner out. For 7 days, a login that was
//! connected before can therefore still undo it: everything that is stronger than a login goes at once,
//! and every other browser is signed out.

use std::time::Duration;

use laravel::db::{self, Builder, col};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::audit::{self, Action};
use crate::people::{self, Asker};
use crate::session::{Proof, now};
use crate::sign_in::Identity;
use crate::{leaving, passkeys, second_step};

/// How long after the first passkey or second step a login can undo it.
pub const PERIOD: Duration = Duration::from_hours(7 * 24);

/// An account that got its first passkey or second step less than [`PERIOD`] ago.
#[derive(Debug, Clone, Copy)]
pub struct Period {
    since: Timestamp,
}

impl Period {
    /// The first moment after it.
    #[must_use]
    pub fn until(self) -> Timestamp {
        self.since + PERIOD
    }
}

/// The safety period that this person is in.
pub async fn period(person: Uuid) -> laravel::Result<Option<Period>> {
    let period = protected_since(person).await?.map(|since| Period { since });
    Ok(period.filter(|period| now() < period.until()))
}

/// When this person got the first of the passkeys and second steps that they have now.
pub(crate) async fn protected_since(person: Uuid) -> laravel::Result<Option<Timestamp>> {
    let since: Option<Option<Timestamp>> = one(person).use_write_connection().value("protected_since").await?;
    Ok(since.flatten())
}

/// The person's logins that were connected before the period, and can end it.
pub async fn earlier_logins(person: Uuid, period: Period) -> laravel::Result<Vec<people::Login>> {
    let logins = people::logins(person).await?;
    Ok(logins
        .into_iter()
        .filter(|login| login.connected_at < period.since)
        .collect())
}

/// Whether this login can undo what protects the person's account now.
pub async fn can_undo(person: Uuid, identity: &Identity) -> laravel::Result<bool> {
    let Some(period) = period(person).await? else {
        return Ok(false);
    };
    let login = people::login_of(person, identity).await?;
    Ok(login.is_some_and(|login| login.connected_at < period.since))
}

/// Whether someone proved who they are with a passkey or a second step that no login can undo any more.
pub(crate) async fn is_proved_for_good(person: Uuid, proof: Proof) -> laravel::Result<bool> {
    // The passkey that they used can be gone by now.
    Ok(proof == Proof::Strong && period(person).await?.is_none() && second_step::has_strong_proof(person).await?)
}

/// Take away all passkeys, the app, two-factor sign-in and the recovery codes, and sign out every other
/// browser. The person must have proved `identity` within the last 10 minutes. Says whether it happened.
pub async fn undo(asker: Asker, identity: &Identity) -> laravel::Result<bool> {
    let by = asker.by;
    db::transaction_with_attempts(people::TRIES, async |_| {
        if !people::lock_for(asker).await? || !can_undo(by.person, identity).await? {
            return Ok(false);
        }
        // A thief may have asked for that too.
        leaving::call_off(asker).await?;
        passkeys::delete(by.person).await?;
        second_step::delete(by.person).await?;
        componentor_accounts::people::end_if_unprotected(by.person).await?;
        people::start_new_round(asker).await?;
        audit::record(by, Action::ProtectionUndone, None, Some(&identity.provider)).await?;
        Ok(true)
    })
    .await
}

fn one(person: Uuid) -> Builder {
    db::table("people").filter(col("id").eq(person))
}
