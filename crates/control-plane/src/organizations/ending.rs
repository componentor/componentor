//! The end of an organization that nobody wants to own (record 0003, step 9). Every owner is blocked, and everyone who
//! could be asked has had their turn. Then staff can start its end: the members get [`NOTICE`], and after that it's
//! deleted, so that a blocked owner can delete their account.
//!
//! **Until then, everyone who could have been asked may still become an owner.** The end is dropped in the same moment
//! as anything that gives the organization an owner who can act: see [`ownership::forget_if_over`].
//!
//! **Nobody new can join.** They couldn't become the owner, and would only lose what they had just got.
//!
//! **An appeal of a blocked owner comes first.** The end can't start before it's answered, and an organization isn't
//! deleted while it waits. After the answer, the members have at least [`AFTER_AN_APPEAL`].

use std::time::Duration;

use laravel::db::{self, col, values};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use super::ownership::{self, Search};
use super::{everyone_in, lock_organization, lock_owned_by, remove};
use crate::audit::{self, Action};
use crate::bans::{self, Ban};
use crate::emails;
use crate::fair_names::lock_as_staff;
use crate::people::{self, Asker};
use crate::session::now;
use crate::unused;

const DAY: Duration = Duration::from_hours(24);

/// How long the members know before it's deleted.
pub const NOTICE: Duration = DAY.saturating_mul(30);

/// How long they have at least when an appeal has been answered.
pub const AFTER_AN_APPEAL: Duration = DAY.saturating_mul(7);

/// That an organization will be deleted, as pages say it.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct End {
    /// It can take about an hour longer.
    pub at: Timestamp,
    /// It waits for something, so it can take longer than that, but not shorter.
    pub is_held: bool,
}

impl End {
    pub(super) fn of(search: &Search, is_held: bool) -> Option<Self> {
        search.ends_at.map(|at| Self { at, is_held })
    }
}

/// Whether one of these blocks has an appeal that waits for an answer.
pub(super) fn is_held(blocks: &[Ban]) -> bool {
    blocks.iter().any(|ban| ban.answer_due().is_some())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Started {
    Done,
    /// Another member of staff was a moment faster. The day stays as it was.
    Already,
    /// An owner can act, or only owners belong to it.
    NotNeeded,
    /// The members haven't been asked yet, or somebody still has time to answer.
    SomeoneIsLeft,
    /// An owner has appealed, and we haven't answered.
    AppealWaits,
    /// They must look for appeals by email first, and say so.
    MustLook,
    /// The one who asks isn't staff any more, was signed out, or belongs to the organization.
    NotAllowed,
}

/// Tell the members that the organization will be deleted. `has_looked` is as in [`ownership::ask`]. Whoever calls this must
/// have asked for a fresh check.
pub async fn start(staff: Asker, organization: Uuid, has_looked: bool) -> laravel::Result<Started> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        if lock_as_staff(staff, organization).await?.is_none() || !lock_organization(organization).await? {
            return Ok(Started::NotAllowed);
        }
        let everyone = everyone_in(organization).await?;
        if !ownership::needs_an_owner(&everyone).await? {
            return Ok(Started::NotNeeded);
        }
        let Some(search) = ownership::lock(organization).await? else {
            return Ok(Started::SomeoneIsLeft);
        };
        if search.ends_at.is_some() {
            return Ok(Started::Already);
        }
        let blocks = ownership::blocks_of_owners(&everyone).await?;
        if !ownership::progress_of(search, &everyone, &blocks).await?.is_nobody_left {
            return Ok(Started::SomeoneIsLeft);
        }
        if is_held(&blocks) {
            return Ok(Started::AppealWaits);
        }
        if !has_looked {
            return Ok(Started::MustLook);
        }
        ownership::one(organization)
            .update(values! { ends_at: now() + NOTICE })
            .await?;
        ownership::forget_refusals(organization).await?;
        audit::record(staff.by, Action::OrganizationEndStarted, Some(organization), None).await?;
        let mut can_act = Vec::new();
        for member in &everyone {
            if !bans::is_blocked(member.person_id).await? {
                can_act.push(member.person_id);
            }
        }
        emails::tell_of_the_end(organization, &can_act).await?;
        Ok(Started::Done)
    })
    .await
}

/// Someone who is blocked has appealed, or got a no. Their organizations stay for at least [`AFTER_AN_APPEAL`] from now.
/// Needs the person's lock.
///
/// It takes the lock on the organizations also when nothing changes: an appeal that is written while one of them is
/// being deleted comes either before that and stops it, or after it.
pub(crate) async fn leave_time_after_an_appeal(person: Uuid) -> laravel::Result<()> {
    for organization in lock_owned_by(person).await? {
        leave_time(organization).await?;
    }
    Ok(())
}

async fn leave_time(organization: Uuid) -> laravel::Result<()> {
    let at_least = now() + AFTER_AN_APPEAL;
    ownership::one(organization)
        .filter(col("ends_at").lt(at_least))
        .update(values! { ends_at: at_least })
        .await?;
    Ok(())
}

/// Ask the next ones, delete the organizations whose time is up, and forget what is over. Safe to run from several
/// copies of the app at once.
pub(super) async fn look() -> laravel::Result<()> {
    // First, because this may be the first thing that runs after a backup is restored.
    unused::note_that_it_runs().await?;
    let all: Vec<Uuid> = ownership::searches()
        .use_write_connection()
        .order_by(col("account_id"))
        .pluck("account_id")
        .await?;
    for organization in all {
        // One that fails holds nobody else up, and is tried again the next time.
        if let Err(error) = settle(organization).await {
            tracing::error!("an organization without an owner couldn't be looked at: {error}");
        }
    }
    Ok(())
}

async fn settle(organization: Uuid) -> laravel::Result<()> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        if !lock_organization(organization).await? {
            // The version before this one can delete an organization, and doesn't know of the search.
            return ownership::forget(organization).await;
        }
        // Someone may have become its owner a moment ago, or another copy of the app may have been faster.
        if ownership::forget_if_over(organization).await? {
            return Ok(());
        }
        let Some(search) = ownership::lock(organization).await? else {
            return Ok(());
        };
        let everyone = everyone_in(organization).await?;
        let blocks = ownership::blocks_of_owners(&everyone).await?;
        let Some(ends_at) = search.ends_at else {
            let progress = ownership::progress_of(search, &everyone, &blocks).await?;
            if progress.search.asks_admins && progress.waits_for.is_empty() {
                ownership::ask_the_others(progress.search, &everyone, &blocks).await?;
            }
            return Ok(());
        };
        if is_held(&blocks) {
            // The appeal can also go away without an answer, when that owner deletes the account.
            return leave_time(organization).await;
        }
        if ends_at > now() {
            return Ok(());
        }
        remove(organization).await?;
        audit::record_by_app_about(search.asked_by, Action::OrganizationDeleted, organization).await
    })
    .await
}

/// The app was away, or a backup was restored that may know nothing of a new owner. So everyone gets the whole time
/// again.
pub(crate) async fn begin_again() -> laravel::Result<u64> {
    ownership::searches()
        .filter(col("ends_at").is_not_null())
        .update(values! { ends_at: now() + NOTICE })
        .await
}
