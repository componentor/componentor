//! Stopping an organization from reserving more names (record 0003, Decision 52). An organization itself is never
//! blocked: people are. A stop leaves everything as it is, also the names that it has.
//!
//! Like a block, it has a reason that the owners read, and one appeal that another member of staff answers.

use std::time::Duration;

use laravel::db::{self, Builder, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;

use super::{Refused, lock_organization, lock_role};
use crate::appeals::{self, Decides};
use crate::audit::{self, Action};
use crate::fair_names::{self, lock_as_staff, members};
use crate::people::{self, Asker};
use crate::session::now;

/// How long we keep a stop after it was lifted.
pub const KEPT_FOR: Duration = Duration::from_hours(365 * 24);

/// Only staff may see who did what.
#[derive(Debug, Clone, db::FromRow)]
pub struct Stop {
    pub id: Uuid,
    pub account_id: Uuid,
    pub reason: String,
    pub stopped_by: Uuid,
    pub stopped_at: Timestamp,
    pub appeal: Option<String>,
    pub appealed_at: Option<Timestamp>,
    /// Empty when the stop was lifted instead.
    pub appeal_answer: Option<String>,
    pub appeal_decided_by: Option<Uuid>,
    pub appeal_decided_at: Option<Timestamp>,
    pub lift_reason: Option<String>,
    pub lifted_by: Option<Uuid>,
    pub lifted_at: Option<Timestamp>,
}

const STOP: [&str; 13] = [
    "id",
    "account_id",
    "reason",
    "stopped_by",
    "stopped_at",
    "appeal",
    "appealed_at",
    "appeal_answer",
    "appeal_decided_by",
    "appeal_decided_at",
    "lift_reason",
    "lifted_by",
    "lifted_at",
];

impl Stop {
    /// The last day for an answer, if an appeal waits for one.
    #[must_use]
    pub fn answer_due(&self) -> Option<Timestamp> {
        appeals::answer_due(self.appealed_at, self.appeal_decided_at)
    }
}

/// What stops an account right now.
pub async fn now_of(account: Uuid) -> laravel::Result<Option<Stop>> {
    going_on()
        .select(STOP)
        .filter(col("account_id").eq(account))
        .first()
        .await
}

/// The same behind the lock on the account, where it must be the newest.
pub(crate) async fn is_stopped(account: Uuid) -> laravel::Result<bool> {
    let id: Option<Uuid> = going_on()
        .filter(col("account_id").eq(account))
        .lock_for_update()
        .value("id")
        .await?;
    Ok(id.is_some())
}

/// Every stop of an organization that we still keep, the newest first.
pub async fn of(organization: Uuid) -> laravel::Result<Vec<Stop>> {
    from_all()
        .select(STOP)
        .filter(col("account_id").eq(organization))
        .order_by(col("id").desc())
        .get()
        .await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    Done,
    /// Another member of staff was a moment faster.
    Already,
    /// All that we have against its owners is a shared IP address, and nobody has said that the reason stands without
    /// it.
    NeedsOwnReason,
    /// There's no such organization any more.
    Gone,
    /// The one who asks isn't staff any more, was signed out, or belongs to the organization.
    NotAllowed,
}

/// Stop an organization from reserving names. `reason` is what [`words`](crate::words::words) made of it, and
/// `stands_alone` says that it doesn't rest on a shared IP address (Decision 50). Whoever calls this must have asked for
/// a fresh check.
pub async fn stop(staff: Asker, organization: Uuid, reason: &str, stands_alone: bool) -> laravel::Result<Stopped> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        if lock_as_staff(staff, organization).await?.is_none() {
            return Ok(Stopped::NotAllowed);
        }
        if !lock_organization(organization).await? {
            return Ok(Stopped::Gone);
        }
        if is_stopped(organization).await? {
            return Ok(Stopped::Already);
        }
        if !stands_alone && fair_names::account_only_shares_an_address(organization).await? {
            return Ok(Stopped::NeedsOwnReason);
        }
        table()
            .insert(values! {
                id: uuid7(), account_id: organization, reason: reason, stopped_by: staff.by.person, stopped_at: now(),
            })
            .await?;
        audit::record(staff.by, Action::ReservingStopped, Some(organization), None).await?;
        Ok(Stopped::Done)
    })
    .await
}

/// What came of a decision about a stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decided {
    Done,
    /// Another member of staff must say no to the appeal.
    NotByYou,
    /// It was lifted already, no appeal waits, or the organization is gone.
    Over,
    /// As in [`Stopped`].
    NotAllowed,
}

/// Let the organization reserve names again. An appeal that waits is answered with it.
pub async fn lift(staff: Asker, stop: &Stop, reason: &str) -> laravel::Result<Decided> {
    let by = staff.by;
    db::transaction_with_attempts(people::TRIES, async |_| {
        let stop = match lock_stop(staff, stop).await? {
            Ok(stop) => stop,
            Err(refused) => return Ok(refused),
        };
        this(&stop)
            .update(values! { lift_reason: reason, lifted_by: by.person, lifted_at: now() })
            .await?;
        if stop.answer_due().is_some() {
            appeals::grant(this(&stop), by.person).await?;
            audit::record(by, Action::AppealGranted, Some(stop.account_id), None).await?;
        }
        audit::record(by, Action::ReservingAllowed, Some(stop.account_id), None).await?;
        Ok(Decided::Done)
    })
    .await
}

/// Who can say no to an appeal against a stop.
pub async fn who_decides(stop: &Stop) -> laravel::Result<Decides> {
    let concerned = members(stop.account_id).await?;
    appeals::who_decides(stop.stopped_by, &concerned).await
}

/// Say no to an appeal, with a reason: the stop stays. Saying yes is [`lift`].
pub async fn reject(staff: Asker, stop: &Stop, answer: &str) -> laravel::Result<Decided> {
    let by = staff.by;
    db::transaction_with_attempts(people::TRIES, async |_| {
        let stop = match lock_stop(staff, stop).await? {
            Ok(stop) if stop.answer_due().is_some() => stop,
            Ok(_) => return Ok(Decided::Over),
            Err(refused) => return Ok(refused),
        };
        if stop.stopped_by == by.person && who_decides(&stop).await? == Decides::SomeoneElse {
            return Ok(Decided::NotByYou);
        }
        appeals::reject(this(&stop), by.person, answer).await?;
        audit::record(by, Action::AppealRejected, Some(stop.account_id), None).await?;
        Ok(Decided::Done)
    })
    .await
}

/// The stop as it is behind the locks, or why staff can't decide about it.
async fn lock_stop(staff: Asker, stop: &Stop) -> laravel::Result<Result<Stop, Decided>> {
    if lock_as_staff(staff, stop.account_id).await?.is_none() {
        return Ok(Err(Decided::NotAllowed));
    }
    let now_it_is: Option<Stop> = going_on()
        .select(STOP)
        .filter(col("id").eq(stop.id))
        .lock_for_update()
        .first()
        .await?;
    Ok(now_it_is.ok_or(Decided::Over))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Appealed {
    Done,
    /// Someone wrote one before.
    Already,
    /// It was lifted a moment ago.
    Over,
    Refused(Refused),
}

/// An owner or an admin says why the organization shouldn't be stopped. `text` is what [`words`](crate::words::words)
/// made of it.
pub async fn appeal(asker: Asker, organization: Uuid, text: &str) -> laravel::Result<Appealed> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        match lock_role(asker, organization).await? {
            Ok(role) if role.may_change_names() => {}
            Ok(_) => return Ok(Appealed::Refused(Refused::NotAllowed)),
            Err(refused) => return Ok(Appealed::Refused(refused)),
        }
        let stop: Option<Stop> = going_on()
            .select(STOP)
            .filter(col("account_id").eq(organization))
            .lock_for_update()
            .first()
            .await?;
        let Some(stop) = stop else { return Ok(Appealed::Over) };
        if stop.appealed_at.is_some() {
            return Ok(Appealed::Already);
        }
        appeals::write(this(&stop), text).await?;
        audit::record(asker.by, Action::AppealWritten, Some(organization), None).await?;
        Ok(Appealed::Done)
    })
    .await
}

/// Every appeal that waits, with the oldest first, without those of the one who asks.
pub async fn waiting(staff: Uuid) -> laravel::Result<Vec<Stop>> {
    going_on()
        .select(STOP)
        .filter(col("appealed_at").is_not_null() & col("appeal_decided_at").is_null())
        .filter(fair_names::cases::not_of(staff))
        .order_by(col("appealed_at"))
        .order_by(col("id"))
        .get()
        .await
}

/// A stop that goes on, for a decision about it.
pub async fn find(id: Uuid) -> laravel::Result<Option<Stop>> {
    going_on().select(STOP).filter(col("id").eq(id)).first().await
}

pub(super) async fn organization_deleted(organization: Uuid) -> laravel::Result<()> {
    table().filter(col("account_id").eq(organization)).delete().await?;
    Ok(())
}

pub(super) async fn clean_up() -> laravel::Result<()> {
    table().filter(col("lifted_at").le(now() - KEPT_FOR)).delete().await?;
    Ok(())
}

fn this(stop: &Stop) -> Builder {
    table().filter(col("id").eq(stop.id))
}

fn going_on() -> Builder {
    from_all().filter(col("lifted_at").is_null())
}

fn from_all() -> Builder {
    table().use_write_connection()
}

fn table() -> Builder {
    db::table("reserving_stops")
}
