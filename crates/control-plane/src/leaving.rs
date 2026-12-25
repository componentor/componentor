//! Deleting one's own account (record 0003, Decision 30).
//!
//! Someone who proved who they are with a passkey or a second step that no login can undo any more deletes
//! it at once. Everyone else could be a thief with a stolen login, so there the account waits for
//! [`WAIT`]. Until then it works as before, says so on every page, and whoever is signed in can keep it.

use std::time::Duration;

use laravel::db::{self, Builder, col, values};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::audit::{self, Action};
use crate::people::{self, Asker};
use crate::session::{Proof, now};
use crate::{bans, organizations, safety};

/// How long an account waits before it's deleted.
pub const WAIT: Duration = Duration::from_hours(7 * 24);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Left {
    /// The account is deleted.
    Done,
    /// It will be deleted at this moment. Every other browser is signed out.
    Waits(Timestamp),
    /// That was so already, and nothing has changed.
    WaitsAlready(Timestamp),
    /// An organization needs them, so it must be handed over or deleted first.
    OnlyOwner,
    /// The account is gone already, or this browser was signed out a moment ago.
    Nobody,
}

/// Delete the account of the person who asks, or let it wait. Whoever calls this must have asked for a
/// fresh check (Decision 44), and `proof` is what it gave.
///
/// `at_once` says that they were told it can't be undone. Without it, the account waits even if they could
/// delete it at once, so that nobody loses it who has read about 7 days.
pub async fn ask(asker: Asker, proof: Proof, at_once: bool) -> laravel::Result<Left> {
    let by = asker.by;
    db::transaction_with_attempts(people::TRIES, async |_| {
        // Every other change to this person waits for the lock, and then finds what is true by then.
        if !people::lock_for(asker).await? {
            return Ok(Left::Nobody);
        }
        if !holds_back(by.person).await?.is_empty() {
            return Ok(Left::OnlyOwner);
        }
        if at_once && can_at_once(by.person, proof).await? {
            // First, because the email about it needs the addresses.
            audit::record(by, Action::AccountDeleted, None, None).await?;
            people::delete(by.person).await?;
            return Ok(Left::Done);
        }
        if let Some(at) = waits(by.person).await? {
            return Ok(Left::WaitsAlready(at));
        }
        let at = now() + WAIT;
        one(by.person).update(values! { delete_at: at }).await?;
        people::start_new_round(asker).await?;
        audit::record(by, Action::DeletionAsked, None, None).await?;
        Ok(Left::Waits(at))
    })
    .await
}

/// Whether someone who proved who they are like this can delete the account at once.
pub async fn can_at_once(person: Uuid, proof: Proof) -> laravel::Result<bool> {
    safety::is_proved_for_good(person, proof).await
}

/// When this account will be deleted, if it waits for that.
pub async fn waits(person: Uuid) -> laravel::Result<Option<Timestamp>> {
    let at: Option<Option<Timestamp>> = one(person).use_write_connection().value("delete_at").await?;
    Ok(at.flatten())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    Done,
    /// It wasn't going to be deleted.
    WasSafe,
    /// The account is gone, or this browser was signed out a moment ago.
    Nobody,
}

/// Keep an account that waits to be deleted, and sign out every other browser. Being signed in is enough:
/// its owner may have nothing more than the login that a thief has too.
pub async fn keep(asker: Asker) -> laravel::Result<Kept> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        if !people::lock_for(asker).await? {
            return Ok(Kept::Nobody);
        }
        if !call_off(asker).await? {
            return Ok(Kept::WasSafe);
        }
        people::start_new_round(asker).await?;
        Ok(Kept::Done)
    })
    .await
}

/// Forget that the account was to be deleted. Says whether it was. Needs the person's lock, in the same
/// transaction.
pub(crate) async fn call_off(asker: Asker) -> laravel::Result<bool> {
    let person = asker.by.person;
    if waits(person).await?.is_none() {
        return Ok(false);
    }
    forget(person).await?;
    audit::record(asker.by, Action::AccountKept, None, None).await?;
    Ok(true)
}

/// Delete the accounts whose time is up. Safe to run from several copies of the app at once.
pub async fn delete_due() -> laravel::Result<()> {
    let due: Vec<Uuid> = db::table("people")
        .filter(col("delete_at").le(now()))
        .order_by(col("delete_at"))
        .pluck("id")
        .await?;
    for person in due {
        // One that fails holds nobody else up, and is tried again the next time.
        if let Err(error) = delete_if_due(person).await {
            tracing::error!("an account couldn't be deleted: {error}");
        }
    }
    Ok(())
}

async fn delete_if_due(person: Uuid) -> laravel::Result<()> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        // Its owner may have kept it a moment ago, or another copy of the app may have been faster.
        people::lock(person).await?;
        if waits(person).await?.is_none_or(|at| now() < at) {
            return Ok(());
        }
        if !holds_back(person).await?.is_empty() {
            forget(person).await?;
            return audit::record_by_app(person, Action::DeletionDropped).await;
        }
        audit::record_by_app(person, Action::AccountDeleted).await?;
        people::delete(person).await
    })
    .await
}

async fn forget(person: Uuid) -> laravel::Result<()> {
    one(person).update(values! { delete_at: None::<Timestamp> }).await?;
    Ok(())
}

fn one(person: Uuid) -> Builder {
    db::table("people").filter(col("id").eq(person))
}

/// The organizations that someone must hand over or delete before their account can go: those that would have no owner
/// who can act.
///
/// Someone who is blocked can do neither, and may still go (Decision 52). So an organization that only they belong to
/// is no reason, and goes with their account. Nor is one that keeps another owner, even a blocked one: it's as stuck
/// without them as with them. One whose other members all have less to say is: staff find it another owner first.
pub async fn holds_back(person: Uuid) -> laravel::Result<Vec<Uuid>> {
    let they_need = organizations::that_need(person).await?;
    let may_go = !they_need.is_empty() && bans::is_blocked(person).await?;
    Ok(they_need
        .into_iter()
        .filter(|organization| !(may_go && (organization.is_alone || organization.keeps_an_owner)))
        .map(|organization| organization.id)
        .collect())
}

/// Whether somebody else would miss this person as the owner of an organization. Then the account isn't deleted without
/// a question: not because nobody uses it, and not again after a backup was restored (record 0007, Decisions 12 and
/// 13). An organization with nobody else in it goes with the account, and nobody misses a blocked owner beside another.
pub(crate) async fn is_missed(person: Uuid) -> laravel::Result<bool> {
    let they_need = organizations::that_need(person).await?;
    let is_blocked = !they_need.is_empty() && bans::is_blocked(person).await?;
    Ok(they_need
        .iter()
        .any(|organization| !organization.is_alone && !(is_blocked && organization.keeps_an_owner)))
}
