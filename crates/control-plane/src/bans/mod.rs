//! Blocking people (record 0003, Decision 52).
//!
//! A block ends every session at once. After that, signing in opens only the page about it: what a blocked
//! person may do is a short list in `http/blocked.rs`, and every other address is refused.
//!
//! Every change here locks the people it concerns, so two members of staff who act at once do it one after
//! the other.

mod appeals;
pub mod blocked_logins;

use std::time::Duration;

use laravel::db::{self, Builder, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;

pub use appeals::{Appealed, Rejected, Waiting, appeal, reject, waiting, who_decides};

use crate::appeals::grant;
use crate::audit::{self, Action};
use crate::fair_names;
use crate::organizations::{ending, ownership};
use crate::people::{self, Asker};
use crate::session::now;
use crate::staff;

/// How long we keep a block after it was lifted, or after the blocked person deleted the account.
pub const KEPT_FOR: Duration = Duration::from_hours(365 * 24);

/// For how long the account page says that a block was lifted.
const SHOWN_FOR: Duration = Duration::from_hours(30 * 24);

/// Only staff may see who did what.
#[derive(Debug, Clone, db::FromRow)]
pub struct Ban {
    pub id: Uuid,
    pub person_id: Uuid,
    pub reason: String,
    pub banned_by: Uuid,
    pub banned_at: Timestamp,
    pub appeal: Option<String>,
    pub appealed_at: Option<Timestamp>,
    /// Empty when the block was lifted instead.
    pub appeal_answer: Option<String>,
    pub appeal_decided_by: Option<Uuid>,
    pub appeal_decided_at: Option<Timestamp>,
    pub lift_reason: Option<String>,
    pub lifted_by: Option<Uuid>,
    pub lifted_at: Option<Timestamp>,
}

const BAN: [&str; 13] = [
    "id",
    "person_id",
    "reason",
    "banned_by",
    "banned_at",
    "appeal",
    "appealed_at",
    "appeal_answer",
    "appeal_decided_by",
    "appeal_decided_at",
    "lift_reason",
    "lifted_by",
    "lifted_at",
];

/// Whether this person is blocked right now.
pub async fn is_blocked(person: Uuid) -> laravel::Result<bool> {
    going_on().filter(col("person_id").eq(person)).exists().await
}

/// What blocks this person right now.
pub async fn of(person: Uuid) -> laravel::Result<Option<Ban>> {
    going_on().select(BAN).filter(col("person_id").eq(person)).first().await
}

/// Every block of this person that we still keep, newest first.
pub async fn all_of(person: Uuid) -> laravel::Result<Vec<Ban>> {
    from_all()
        .select(BAN)
        .filter(col("person_id").eq(person))
        .order_by(col("banned_at").desc())
        .order_by(col("id").desc())
        .get()
        .await
}

/// The last block of this person, if it was lifted in the last 30 days and they aren't blocked again.
pub async fn lifted_lately(person: Uuid) -> laravel::Result<Option<Ban>> {
    let last = all_of(person).await?.into_iter().next();
    Ok(last.filter(|ban| ban.lifted_at.is_some_and(|at| now() < at + SHOWN_FOR)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocked {
    Done,
    /// Another member of staff was a moment faster.
    Already,
    /// They must be taken off the list of staff on the server first. So nobody who gets into the account of
    /// one member of staff can shut out the others.
    IsStaff,
    /// All that we have against them is a shared IP address, and nobody has said that the reason stands without it.
    NeedsOwnReason,
    /// The account is gone.
    Gone,
    /// The one who asks isn't staff any more, was signed out, or asks about their own account.
    NotAllowed,
}

/// Block a person. `reason` is what [`words`](crate::words::words) made of it, and `stands_alone` says that it doesn't
/// rest on a shared IP address (Decision 50). Whoever calls this must have asked for a fresh check.
pub async fn block(staff: Asker, person: Uuid, reason: &str, stands_alone: bool) -> laravel::Result<Blocked> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        let Some(is_there) = lock_as_staff(staff, person).await? else {
            return Ok(Blocked::NotAllowed);
        };
        if !is_there {
            return Ok(Blocked::Gone);
        }
        if staff::standing(person).await?.is_some() {
            return Ok(Blocked::IsStaff);
        }
        if is_blocked(person).await? {
            return Ok(Blocked::Already);
        }
        if !stands_alone && fair_names::only_shares_an_address(person).await? {
            return Ok(Blocked::NeedsOwnReason);
        }
        let id = uuid7();
        bans()
            .insert(values! {
                id: id,
                person_id: person,
                reason: reason,
                banned_by: staff.by.person,
                banned_at: now(),
            })
            .await?;
        // A sign-in that is halfway belongs to the round too, so it can't go on.
        people::end_every_session(person).await?;
        fair_names::led_to_block(person, id).await?;
        audit::record(staff.by, Action::PersonBlocked, Some(person), None).await?;
        Ok(Blocked::Done)
    })
    .await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lifted {
    Done,
    /// It was lifted already, or the account is gone.
    Over,
    /// As in [`Blocked`].
    NotAllowed,
}

/// Lift a block. Access is back at once, and an appeal that waits is answered with it.
pub async fn lift(staff: Asker, ban: &Ban, reason: &str) -> laravel::Result<Lifted> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        if lock_as_staff(staff, ban.person_id).await?.is_none() {
            return Ok(Lifted::NotAllowed);
        }
        let this = || going_on().filter(col("id").eq(ban.id));
        let Some(ban) = this().select(BAN).first::<Ban>().await? else {
            return Ok(Lifted::Over);
        };
        let by = staff.by;
        this()
            .update(values! { lift_reason: reason, lifted_by: by.person, lifted_at: now() })
            .await?;
        if ban.appealed_at.is_some() && ban.appeal_decided_at.is_none() {
            grant(bans().filter(col("id").eq(ban.id)), by.person).await?;
            audit::record(by, Action::AppealGranted, Some(ban.person_id), None).await?;
        }
        audit::record(by, Action::BlockLifted, Some(ban.person_id), None).await?;
        ownership::owner_is_back(ban.person_id).await?;
        Ok(Lifted::Done)
    })
    .await
}

/// A block that goes on, for a decision about it.
pub async fn find(id: Uuid) -> laravel::Result<Option<Ban>> {
    going_on().select(BAN).filter(col("id").eq(id)).first().await
}

/// Lock both people. `None` if the one who asks may not act: they aren't staff any more, were signed out, or
/// it's their own account. Otherwise whether the other person is there.
async fn lock_as_staff(staff: Asker, person: Uuid) -> laravel::Result<Option<bool>> {
    if staff.by.person == person {
        return Ok(None);
    }
    let (may_ask, is_there) = people::lock_both(staff, person).await?;
    let may_act = may_ask && staff::is_staff(staff.by.person).await?;
    Ok(may_act.then_some(is_there))
}

/// A person's account is being deleted. If they are blocked, their logins stay blocked for a while, and so does
/// the note about it. Needs the logins to be there still.
pub(crate) async fn person_deleted(person: Uuid) -> laravel::Result<()> {
    if !is_blocked(person).await? {
        return Ok(());
    }
    blocked_logins::remember(person).await?;
    going_on()
        .filter(col("person_id").eq(person))
        .update(values! { account_deleted_at: now() })
        .await?;
    Ok(())
}

/// Forget what is over since long ago. Safe to run from several copies of the app at once.
pub async fn clean_up() -> laravel::Result<()> {
    let long_ago = now() - KEPT_FOR;
    bans()
        .filter(col("lifted_at").le(long_ago) | col("account_deleted_at").le(long_ago))
        .delete()
        .await?;
    blocked_logins::clean_up().await
}

/// The blocks of accounts that are there and blocked.
fn going_on() -> Builder {
    from_all().filter(col("lifted_at").is_null() & col("account_deleted_at").is_null())
}

fn from_all() -> Builder {
    bans().use_write_connection()
}

fn bans() -> Builder {
    db::table("bans")
}
