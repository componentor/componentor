//! What sign-in needs to know about a person, in the app's table `people` (record 0003, Decisions 18 and 44):
//!
//! - `id`
//! - `session_round`: it goes up when every other browser is signed out. A session of an earlier round is
//!   over.
//! - `protected_since`: when someone got their first passkey or second step. Empty while there is none.
//!
//! Everything that changes how someone gets in locks their row first and reads after that. So two changes at
//! the same moment happen one after the other, on every copy of the app.

use laravel::db::{self, Builder, col, values};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::audit::{self, Action, By};
use crate::second_step;
use crate::session::{self, now};

/// How often a change starts over when the database had to stop it for another one.
pub const TRIES: u32 = 5;

/// A browser that is signed in, and changes how its person gets in.
#[derive(Debug, Clone, Copy)]
pub struct Asker {
    pub by: By,
    /// The round of its session. If another browser has started a later one, the change is refused.
    pub round: i64,
}

impl Asker {
    /// The round after this one, in which only this browser stays signed in.
    #[must_use]
    pub const fn next_round(self) -> i64 {
        self.round + 1
    }
}

/// Whose account a way in opens, and the round of their sessions, both at the same moment. Taking the way in
/// away starts a new round, so this round never outlives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, db::FromRow)]
pub struct Entry {
    pub person: Uuid,
    pub round: i64,
}

/// What came of taking away a way in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Removed {
    /// With the provider's key, or the name of a passkey.
    Done(String),
    /// It's the only way in.
    LastOne,
    /// No other login has been there for long enough. It can go from this moment on.
    NotYet { provider: String, from: Timestamp },
    /// Two-factor sign-in is on, and nothing else is left for the second step.
    LastSecondStep,
    /// This person has no such thing.
    NotTheirs,
}

/// The round of a person's sessions, if the person is there.
pub async fn round(person: Uuid) -> laravel::Result<Option<i64>> {
    one(person).use_write_connection().value("session_round").await
}

/// Wait for other changes to this person's ways in, and hold the next ones up. Gives the round of their
/// sessions, if the person is there.
pub async fn lock(person: Uuid) -> laravel::Result<Option<i64>> {
    one(person).lock_for_update().value("session_round").await
}

/// [`lock`] for a change. Says whether the browser that asks is still signed in. If another one signed it
/// out a moment ago, nothing may change.
pub async fn lock_for(asker: Asker) -> laravel::Result<bool> {
    Ok(lock(asker.by.person).await? == Some(asker.round))
}

/// End every session of this person but the one that asks, together with the change in this transaction.
/// Needs [`lock_for`] first, and [`session::only_this_one`](crate::session::only_this_one) after it.
pub async fn start_new_round(asker: Asker) -> laravel::Result<()> {
    one(asker.by.person)
        .update(values! { session_round: asker.next_round() })
        .await?;
    Ok(())
}

/// Sign this person out everywhere, together with the change in this transaction. A sign-in at the same moment that
/// has yet to save its session, or to pass its second step, is over too.
pub async fn end_every_session(person: Uuid) -> laravel::Result<()> {
    if let Some(round) = lock(person).await? {
        one(person).update(values! { session_round: round + 1 }).await?;
    }
    session::end_all(person).await
}

/// The person has just got their first passkey, second step or other proof. Needs [`lock_for`] first. Everything after it, such as one more passkey,
/// is in the same period.
pub async fn protection_begins(by: By) -> laravel::Result<()> {
    one(by.person).update(values! { protected_since: now() }).await?;
    audit::record(by, Action::ProtectionBegan, None, None).await
}

/// If nothing stronger than a login is left, the period is over, and the recovery codes go: they stood in
/// for what is gone, and would wait there for the next passkey, long after the person has forgotten who
/// has seen them.
pub async fn end_if_unprotected(person: Uuid) -> laravel::Result<()> {
    if !second_step::has_strong_proof(person).await? {
        second_step::delete(person).await?;
        one(person)
            .update(values! { protected_since: None::<Timestamp> })
            .await?;
    }
    Ok(())
}

fn one(person: Uuid) -> Builder {
    db::table("people").filter(col("id").eq(person))
}
