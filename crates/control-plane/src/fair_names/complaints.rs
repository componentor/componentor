//! Complaints about site names (record 0003, Decisions 22, 27 and 52).
//!
//! They come to our contact address, and staff write them down here. Reports about sites that we run come from a form that
//! anybody can fill in ([`report`]). Staff close each with one decision:
//!
//! - **Nothing.** The owner isn't told that somebody complained.
//! - **Warn.** The owner has 14 days to explain, as after a review. That is the usual way.
//! - **Freeze.** The owner keeps the name, but can't use it or give it away, and nobody else gets it.
//! - **Release.** At once, for when waiting would cause harm. Others can have it after 7 days.
//!
//! **There's no way to reassign a name yet.** That would move it from one account to another, which waits (Decision
//! 25). Once a name is released and the 7 days are over, whoever complained can reserve it like anyone else.
//!
//! The owner reads what staff wrote to them, and that there was a complaint, but never who complained or in what
//! words. Everything about a complaint goes 12 months after it was closed, also who complained.

use laravel::db::{self, Builder, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;

use super::cases::{self, Origin, Outcome, not_of};
use super::{KEPT_FOR, is_member, lock_as_staff};
use crate::audit::{self, Action, By};
use crate::people::{self, Asker};
use crate::session::now;
use crate::site_names::by_staff;
use crate::staff as members;
use crate::{emails, hosting};

/// The most characters in who complained and how we reach them.
pub const LONGEST_WHO: usize = 500;

/// Who added a report that came from the form.
pub const A_VISITOR: Uuid = Uuid::nil();

/// How many the staff page shows, the oldest first.
pub const SHOWN: u64 = 100;

#[derive(Debug, Clone, db::FromRow)]
pub struct Complaint {
    pub id: Uuid,
    pub name: String,
    /// Both are empty when the account was deleted.
    pub site_name_id: Option<Uuid>,
    pub account_id: Option<Uuid>,
    pub complained_by: String,
    pub complaint: String,
    /// [`A_VISITOR`] when it came from the form.
    pub added_by: Uuid,
    pub added_at: Timestamp,
    pub outcome: Option<String>,
    /// Why nothing was done. Only staff see it.
    pub note: Option<String>,
    pub case_id: Option<Uuid>,
    pub closed_by: Option<Uuid>,
    pub closed_at: Option<Timestamp>,
}

const COMPLAINT: [&str; 13] = [
    "id",
    "name",
    "site_name_id",
    "account_id",
    "complained_by",
    "complaint",
    "added_by",
    "added_at",
    "outcome",
    "note",
    "case_id",
    "closed_by",
    "closed_at",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Added {
    /// With the ID of the complaint.
    Done(Uuid),
    /// Nobody has that name.
    NobodyHasIt,
    /// The one who asks isn't staff any more, was signed out, or belongs to the account.
    NotAllowed,
}

/// Write down a complaint about a name. `who` and `text` are what [`words`](crate::words::words) made of them.
pub async fn add(staff: Asker, name: &str, who: &str, text: &str) -> laravel::Result<Added> {
    let name = name.trim().to_lowercase();
    let Some((site_name, account)) = by_staff::reservation(&name).await? else {
        return Ok(Added::NobodyHasIt);
    };
    db::transaction_with_attempts(people::TRIES, async |_| {
        if lock_as_staff(staff, account).await?.is_none() {
            return Ok(Added::NotAllowed);
        }
        if !by_staff::is_theirs(account, site_name).await? {
            return Ok(Added::NobodyHasIt);
        }
        let id = uuid7();
        complaints()
            .insert(values! {
                id: id, name: &name, site_name_id: site_name, account_id: account, complained_by: who,
                complaint: text, added_by: staff.by.person, added_at: now(),
            })
            .await?;
        audit::record(staff.by, Action::ComplaintAdded, Some(account), None).await?;
        Ok(Added::Done(id))
    })
    .await
}

/// Save what a visitor says about a site that we run, and tell staff. `who` and `text` are what
/// [`words`](crate::words::words) made of them. Says no when there's no site with that name.
pub async fn report(name: &str, who: &str, text: &str) -> laravel::Result<bool> {
    let Some((site_name, account)) = by_staff::reservation(name).await? else {
        return Ok(false);
    };
    let mut to = Vec::new();
    for member in members::list().await? {
        to.push(member.person_id);
    }
    db::transaction_with_attempts(people::TRIES, async |_| {
        people::lock_account(account).await?;
        // It can be deleted, or have another name, since we looked.
        if !by_staff::is_theirs(account, site_name).await? || !hosting::uses(site_name).await? {
            return Ok(false);
        }
        let id = uuid7();
        complaints()
            .insert(values! {
                id: id, name: name, site_name_id: site_name, account_id: account, complained_by: who, complaint: text,
                added_by: A_VISITOR, added_at: now(),
            })
            .await?;
        emails::site_reported(id, &to).await?;
        Ok(true)
    })
    .await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Nothing,
    Warn,
    Freeze,
    Release,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closed {
    /// With the case, unless nothing was done.
    Done(Option<Uuid>),
    /// Another member of staff was a moment faster.
    Over,
    /// The account doesn't have the name any more, or it's frozen already.
    NotTheirs,
    /// The account has an open warning, which must be decided first.
    WarnedAlready,
    /// As in [`Added`].
    NotAllowed,
}

/// Decide about a complaint. The owner reads `reason`, unless nothing is done. Whoever calls this must have asked for
/// a fresh check.
pub async fn close(staff: Asker, complaint: &Complaint, decision: Decision, reason: &str) -> laravel::Result<Closed> {
    let (id, by) = (complaint.id, staff.by);
    db::transaction_with_attempts(people::TRIES, async |_| {
        // Without an account there's nobody whose own it could be.
        let may_act = match complaint.account_id {
            Some(account) => lock_as_staff(staff, account).await?.is_some(),
            None => people::lock_for(staff).await? && members::is_staff(by.person).await?,
        };
        if !may_act {
            return Ok(Closed::NotAllowed);
        }
        // The account can have been deleted since.
        let Some(complaint) = find(id).await?.filter(|complaint| complaint.closed_at.is_none()) else {
            return Ok(Closed::Over);
        };
        let (case, outcome) = match decision {
            Decision::Nothing => (None, "nothing"),
            Decision::Warn | Decision::Freeze | Decision::Release => {
                match act(by, &complaint, decision, reason).await? {
                    Ok((case, outcome)) => (Some(case), outcome),
                    Err(refused) => return Ok(refused),
                }
            }
        };
        let note = case.is_none().then(|| reason.to_owned());
        let closed = complaints()
            .filter(col("id").eq(id) & col("closed_at").is_null())
            .update(values! { outcome: outcome, note: note, case_id: case, closed_by: by.person, closed_at: now() })
            .await?;
        // Two who say "nothing" when the account is gone hold no lock in common.
        if closed == 0 {
            return Ok(Closed::Over);
        }
        audit::record(by, Action::ComplaintClosed, complaint.account_id, None).await?;
        Ok(Closed::Done(case))
    })
    .await
}

/// Do something about the name. Gives the case, or why it can't be done.
async fn act(
    by: By,
    complaint: &Complaint,
    decision: Decision,
    reason: &str,
) -> laravel::Result<Result<(Uuid, &'static str), Closed>> {
    let Some((account, site_name)) = complaint.account_id.zip(complaint.site_name_id) else {
        return Ok(Err(Closed::NotTheirs));
    };
    let Some(name) = by_staff::held_among(account, &[site_name]).await?.pop() else {
        return Ok(Err(Closed::NotTheirs));
    };
    let outcome = match decision {
        Decision::Freeze => Outcome::Frozen,
        Decision::Release => Outcome::Released,
        Decision::Warn | Decision::Nothing => {
            if cases::open_of(account).await?.is_some() {
                return Ok(Err(Closed::WarnedAlready));
            }
            let origin = Origin::Complaint(complaint.id);
            let case = cases::open(by, account, origin, &[name], reason).await?;
            return Ok(Ok((case, "warned")));
        }
    };
    let case = cases::decide_at_once(by, account, complaint.id, &name, outcome, reason).await?;
    Ok(case.map(|case| (case, outcome.as_str())).ok_or(Closed::NotTheirs))
}

pub async fn find(id: Uuid) -> laravel::Result<Option<Complaint>> {
    from_all().select(COMPLAINT).filter(col("id").eq(id)).first().await
}

/// Every complaint about an account's names that we still keep, the newest first.
pub async fn of(account: Uuid) -> laravel::Result<Vec<Complaint>> {
    from_all()
        .select(COMPLAINT)
        .filter(col("account_id").eq(account))
        .order_by(col("id").desc())
        .get()
        .await
}

/// The oldest open complaints, without those about the names of the one who asks, and how many there are.
pub async fn waiting(staff: Uuid) -> laravel::Result<(Vec<Complaint>, u64)> {
    let open = || {
        from_all()
            .filter(col("closed_at").is_null())
            .filter(col("account_id").is_null() | not_of(staff))
    };
    let complaints = open()
        .select(COMPLAINT)
        .order_by(col("added_at"))
        .order_by(col("id"))
        .limit(SHOWN)
        .get()
        .await?;
    Ok((complaints, open().count().await?))
}

/// Whether this member of staff may see and decide a complaint: not one about their own names.
pub async fn is_own(staff: Uuid, complaint: &Complaint) -> laravel::Result<bool> {
    match complaint.account_id {
        Some(account) => is_member(staff, account).await,
        None => Ok(false),
    }
}

/// Note that a member of staff looks at a complaint.
pub async fn opened(by: By, complaint: &Complaint) -> laravel::Result<()> {
    audit::record(by, Action::ComplaintOpened, complaint.account_id, None).await
}

/// Whether somebody complained about a name of these accounts, and staff didn't find that there was nothing to it.
pub(super) async fn is_any_worth_something(accounts: &[Uuid]) -> laravel::Result<bool> {
    from_all()
        .filter(col("account_id").is_in(accounts.to_vec()))
        .filter(col("outcome").is_null() | col("outcome").ne("nothing"))
        .exists()
        .await
}

pub(super) async fn account_deleted(account: Uuid) -> laravel::Result<()> {
    complaints()
        .filter(col("account_id").eq(account))
        .update(values! { account_id: None::<Uuid>, site_name_id: None::<Uuid>, case_id: None::<Uuid> })
        .await?;
    Ok(())
}

pub(super) async fn clean_up() -> laravel::Result<()> {
    complaints()
        .filter(col("closed_at").le(now() - KEPT_FOR))
        .delete()
        .await?;
    Ok(())
}

fn from_all() -> Builder {
    complaints().use_write_connection()
}

fn complaints() -> Builder {
    db::table("name_complaints")
}
