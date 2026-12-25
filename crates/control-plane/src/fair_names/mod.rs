//! Keeping site names fair: names are for sites that people plan to build (record 0003, Decisions 27 and 48 to 53).
//!
//! 1. [`signs`]: what makes an account worth a look, and how the database finds it.
//! 2. [`reviews`]: the list of those accounts. A daily job fills it, and does nothing else.
//! 3. [`complaints`]: what others say about a name. Staff write it down by hand.
//! 4. [`cases`]: the warning with its 14 days, the owner's answer, the decision about each name, and the appeal.
//!
//! Only a person decides, and only `site_names/by_staff.rs` changes a name because of it.
//!
//! All of this is about an account, not a person. Every change locks the one who asks first, and then the account.
//! So does everything else that has to wait for it: reserving a name, and deleting the account.

pub mod cases;
pub mod complaints;
pub mod reviews;
pub mod signs;

use std::time::Duration;

use laravel::db::{self, col};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::people::{self, Asker};
use crate::roles::Role;
use crate::{bans, second_step, staff};

/// How long we keep a review, a case or a complaint after the decision (Decision 29).
pub const KEPT_FOR: Duration = Duration::from_hours(365 * 24);

/// Lock the member of staff who asks, and the account. `None` if they may not act: they aren't staff any more, were
/// signed out, or belong to the account. Otherwise whether the account is there.
pub(crate) async fn lock_as_staff(staff: Asker, account: Uuid) -> laravel::Result<Option<bool>> {
    let may_ask = people::lock_for(staff).await?;
    let is_there = people::lock_account(account).await?;
    let person = staff.by.person;
    let may_act = may_ask && staff::is_staff(person).await? && !is_member(person, account).await?;
    Ok(may_act.then_some(is_there))
}

/// Lock someone who can act for an account, and the account. `None` if the browser that asks was signed out.
/// Otherwise whether their role allows it.
async fn lock_as_owner(asker: Asker, account: Uuid) -> laravel::Result<Option<bool>> {
    if !people::lock_for(asker).await? {
        return Ok(None);
    }
    let is_there = people::lock_account(account).await?;
    Ok(Some(is_there && answers_for(asker.by.person).await?.contains(&account)))
}

/// The accounts for which someone can read a warning, answer it and appeal: those whose names they may change.
///
/// Someone who is blocked has lost their organizations (Decision 52). There's one answer and one appeal, and those are
/// for the members who carry on. But if there's nobody else, the blocked person can still explain, as for an account of
/// their own. Then it doesn't matter whether they have the two-factor sign-in that the organization asks for: nobody can
/// turn that on during a block.
pub async fn answers_for(person: Uuid) -> laravel::Result<Vec<Uuid>> {
    #[derive(db::FromRow)]
    struct Row {
        id: Uuid,
        kind: String,
        two_factor_since: Option<Timestamp>,
    }
    let theirs: Vec<Row> = db::table("memberships")
        .use_write_connection()
        .join("accounts", col("accounts.id").eq(col("memberships.account_id")))
        .filter(col("memberships.person_id").eq(person) & col("memberships.role").is_in(WHO_ANSWER))
        .select([
            col("accounts.id").alias("id"),
            col("accounts.kind").alias("kind"),
            col("accounts.two_factor_since").alias("two_factor_since"),
        ])
        .get()
        .await?;
    let has_organization = theirs.iter().any(|account| account.kind != people::PERSONAL);
    let has_lost_them = has_organization && bans::is_blocked(person).await?;
    let mut accounts = Vec::new();
    for account in theirs {
        let needs_two_factor = account.two_factor_since.is_some();
        let may = if account.kind == people::PERSONAL {
            true
        } else if has_lost_them {
            !can_another_answer(person, account.id, needs_two_factor).await?
        } else {
            !needs_two_factor || second_step::is_on(person).await?
        };
        if may {
            accounts.push(account.id);
        }
    }
    Ok(accounts)
}

/// The roles that may change names.
const WHO_ANSWER: [&str; 2] = [Role::Owner.as_str(), Role::Admin.as_str()];

async fn can_another_answer(person: Uuid, account: Uuid, needs_two_factor: bool) -> laravel::Result<bool> {
    let others: Vec<Uuid> = db::table("memberships")
        .use_write_connection()
        .filter(col("account_id").eq(account) & col("person_id").ne(person) & col("role").is_in(WHO_ANSWER))
        .pluck("person_id")
        .await?;
    for other in others {
        if !bans::is_blocked(other).await? && (!needs_two_factor || second_step::is_on(other).await?) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Everyone who belongs to an account, whatever their role.
pub async fn members(account: Uuid) -> laravel::Result<Vec<Uuid>> {
    db::table("memberships")
        .use_write_connection()
        .filter(col("account_id").eq(account))
        .order_by(col("created_at"))
        .order_by(col("person_id"))
        .pluck("person_id")
        .await
}

/// Whether this is someone's own account, so that they can't act on it as staff.
pub async fn is_member(person: Uuid, account: Uuid) -> laravel::Result<bool> {
    Ok(members(account).await?.contains(&person))
}

/// The accounts that a person owns.
pub async fn owned_by(person: Uuid) -> laravel::Result<Vec<Uuid>> {
    db::table("memberships")
        .use_write_connection()
        .filter(col("person_id").eq(person) & col("role").eq(people::OWNER))
        .order_by(col("account_id"))
        .pluck("account_id")
        .await
}

/// Until when an account that was warned can't reserve more names.
pub(crate) async fn no_new_names_until(account: Uuid) -> laravel::Result<Option<Timestamp>> {
    let case = cases::open_of(account).await?;
    Ok(case.and_then(|case| case.runs_until()))
}

/// Whether an account waits for something here, so it isn't empty (Decision 41).
pub(crate) async fn is_anything_open(account: Uuid) -> laravel::Result<bool> {
    Ok(cases::open_of(account).await?.is_some() || cases::has_appeal(account).await?)
}

/// Whether all that we have against a person is that others made accounts from the same IP address. That must never
/// be the only reason for anything (Decision 50).
pub async fn only_shares_an_address(person: Uuid) -> laravel::Result<bool> {
    only_share_an_address(&owned_by(person).await?).await
}

/// The same about one account.
pub async fn account_only_shares_an_address(account: Uuid) -> laravel::Result<bool> {
    only_share_an_address(&[account]).await
}

async fn only_share_an_address(accounts: &[Uuid]) -> laravel::Result<bool> {
    if complaints::is_any_worth_something(accounts).await? {
        return Ok(false);
    }
    Ok(signs::are_only_an_address(&reviews::kinds_to_go_by(accounts).await?))
}

/// A person was blocked, perhaps because of what a review showed. It stays open: what happens to the names is decided
/// apart from that (Decision 52).
pub(crate) async fn led_to_block(person: Uuid, ban: Uuid) -> laravel::Result<()> {
    reviews::led_to_block(&owned_by(person).await?, ban).await
}

/// An account is being deleted, and everything about it here goes too (Decision 30). A complaint stays, because it's
/// somebody else's, but it says no longer whose the name was. Needs the lock on the account.
pub(crate) async fn account_deleted(account: Uuid) -> laravel::Result<()> {
    reviews::account_deleted(account).await?;
    cases::account_deleted(account).await?;
    complaints::account_deleted(account).await
}

/// How many rows one query deletes by their IDs. Databases take only so many values in one query.
const AT_ONCE: usize = 500;

/// Forget what was decided long ago. Safe to run from several copies of the app at once.
pub async fn clean_up() -> laravel::Result<()> {
    cases::clean_up().await?;
    reviews::clean_up().await?;
    complaints::clean_up().await
}
