//! Names for future sites (record 0003, Decisions 21 to 26).
//!
//! A name belongs to an account, not to a person. What it may look like is in [`rules`]. Here is who has which one.
//!
//! The table has one row for each name, so the database decides who gets it (Decision 23). A name that was released
//! keeps its row for [`KEPT_FOR`], or [`KEPT_AFTER_A_SITE`] if there has been a site with it, and only the account that
//! had it can have it back in that time. After that the row counts as gone, whether or not the hourly clean-up has been there.
//!
//! Every change locks the person who asks, like every other change to an account. So nobody reserves a name in an
//! account that is being deleted, or after they were blocked. Every change locks the account too, so it never happens
//! after a warning or staff have stopped it, nor when the person has just lost the role for it.
//!
//! An organization can demand two-factor sign-in (Decision 45). To a member without it, its names are like somebody
//! else's.
//!
//! Staff can release a name or freeze it ([`by_staff`]). After that the account can't change it. A name that staff
//! released is kept for longer than [`KEPT_FOR`] while an appeal against that waits for an answer. The row says so
//! itself, so whoever reserves the name at the same moment sees it. Only [`is_kept`] and [`is_over`] say whether a
//! name is free.

pub(crate) mod by_staff;
pub mod rules;

use std::time::Duration;

use laravel::db::{self, Builder, Condition, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;

use crate::audit::{self, Action};
use crate::organizations::{self, stops};
use crate::people::{self, Asker};
use crate::rate_limits::{self, CHANGE_SITE_NAME, CHECK_SITE_NAME, TooMany, Who};
use crate::roles::Role;
use crate::session::now;
use crate::{fair_names, hosting};
use rules::Name;

/// How long a name that never had a site is kept for the account that released it (Decision 25).
pub const KEPT_FOR: Duration = Duration::from_hours(7 * 24);

/// The same for a name that has had a site (Decision 25). Links to that site must not lead to somebody else's.
pub const KEPT_AFTER_A_SITE: Duration = Duration::from_hours(365 * 24);

/// How long a name can be reserved without a paid site (Decision 24).
pub const UNUSED_FOR: Duration = Duration::from_hours(90 * 24);

/// When hosting opens. While there's no date, no reservation runs out, and the pages say so. A date here isn't enough
/// to release anything: that also needs the job for it, and the warnings by email before it.
pub const HOSTING_OPENS: Option<Timestamp> = None;

/// How many ideas someone gets instead of a name that they can't have.
const IDEAS: usize = 3;

/// The most names that the clean-up forgets at once. The rest are forgotten the next time.
const IN_A_ROUND: u64 = 500;

/// A name that an account has, or released less than [`KEPT_FOR`] ago, as one of its members sees it.
#[derive(Debug, Clone, db::FromRow)]
pub struct SiteName {
    pub id: Uuid,
    pub account_id: Uuid,
    pub name: String,
    /// Taking a name back doesn't change this, so it doesn't restart the 90 days.
    pub reserved_at: Timestamp,
    pub released_at: Option<Timestamp>,
    /// The case in which staff released it.
    pub released_in: Option<Uuid>,
    /// The case in which staff froze it.
    pub frozen_in: Option<Uuid>,
    /// The case whose appeal keeps it from everyone else until it's answered.
    pub appealed_in: Option<Uuid>,
    /// Whether there has been a site with it.
    pub had_site: bool,
    /// Who has it.
    pub account_name: String,
    /// The kind of that account.
    account_kind: String,
    role: String,
}

impl SiteName {
    /// Whether an organization has it, and not the person alone.
    #[must_use]
    pub fn is_shared(&self) -> bool {
        self.account_kind != people::PERSONAL
    }

    /// Whether this member may release it or take it back. Nobody may once staff released or froze it.
    #[must_use]
    pub fn may_change(&self) -> bool {
        self.role_allows() && self.released_in.is_none() && self.frozen_in.is_none()
    }

    /// Whether their role lets them change the names of the account and the sites with them, whatever staff did.
    #[must_use]
    pub fn role_allows(&self) -> bool {
        role_may_change(&self.role)
    }

    /// From when anyone can reserve it, if it was released. With an appeal that waits, not before the answer either.
    #[must_use]
    pub fn free_from(&self) -> Option<Timestamp> {
        self.released_at.map(|at| at + kept_for(self.had_site))
    }
}

/// How long a name is kept for the account that released it.
#[must_use]
pub const fn kept_for(had_site: bool) -> Duration {
    if had_site { KEPT_AFTER_A_SITE } else { KEPT_FOR }
}

/// When a reservation runs out if no paid site uses the name, once there's a date for when hosting opens.
#[must_use]
pub fn runs_out(reserved_at: Timestamp, hosting_opens: Option<Timestamp>) -> Option<Timestamp> {
    hosting_opens.map(|opens| opens.max(reserved_at) + UNUSED_FOR)
}

/// What a name is to someone who wants it.
#[derive(Debug, Clone)]
pub enum Standing {
    Free,
    /// An account that they belong to has it, or can take it back.
    Theirs(Box<SiteName>),
    Taken,
}

pub async fn standing(person: Uuid, name: &Name) -> laravel::Result<Standing> {
    if let Some(theirs) = of_person(person)
        .filter(col("site_names.name").eq(name.as_str()))
        .first()
        .await?
    {
        return Ok(Standing::Theirs(Box::new(theirs)));
    }
    let is_taken = from_all()
        .filter(col("name").eq(name.as_str()) & is_kept())
        .exists()
        .await?;
    Ok(if is_taken { Standing::Taken } else { Standing::Free })
}

/// [`standing`] for someone who only asks, which is limited. Without a name it only counts: whoever gets [`ideas`] is
/// told that those are free.
pub async fn check(person: Uuid, name: Option<&Name>) -> laravel::Result<Result<Option<Standing>, TooMany>> {
    if let Err(too_many) = rate_limits::attempt(CHECK_SITE_NAME, Who::Person(person)).await? {
        return Ok(Err(too_many));
    }
    Ok(Ok(match name {
        Some(name) => Some(standing(person, name).await?),
        None => None,
    }))
}

/// Names like what someone typed that are allowed, and free right now.
pub async fn ideas(typed: &str) -> laravel::Result<Vec<Name>> {
    let mut ideas = rules::ideas(typed);
    let taken: Vec<String> = from_all()
        .filter(col("name").is_in(ideas.iter().map(ToString::to_string).collect::<Vec<_>>()) & is_kept())
        .pluck("name")
        .await?;
    ideas.retain(|idea| !taken.iter().any(|name| name == idea.as_str()));
    ideas.truncate(IDEAS);
    Ok(ideas)
}

#[derive(Debug, Clone)]
pub enum Reserved {
    /// With the ID of the reservation.
    Done(Uuid),
    /// Someone else has it, perhaps since a moment ago.
    Taken,
    /// An account that they belong to has it already, or can take it back.
    Theirs(Box<SiteName>),
    /// They don't belong to that account, or their role there doesn't allow it.
    NotAllowed,
    /// The account was warned, and can't reserve more names before this moment (Decision 51).
    Warned(Timestamp),
    /// Staff stopped the organization from reserving names (Decision 52).
    Stopped,
    TooMany(TooMany),
    /// The person is gone, or this browser was signed out a moment ago.
    Nobody,
}

/// Reserve a name for an account.
///
/// Only a reservation counts for the limit on those. One that fails tells whether a name is taken, so it counts as a
/// check instead, or stays counted if there were too many checks. So nobody who types fast is kept from reserving, and
/// nobody can check more names this way.
pub async fn reserve(asker: Asker, account: Uuid, name: &Name) -> laravel::Result<Reserved> {
    let person = Who::Person(asker.by.person);
    let counted = match rate_limits::attempt(CHANGE_SITE_NAME, person).await? {
        Ok(counted) => counted,
        Err(too_many) => return Ok(Reserved::TooMany(too_many)),
    };
    let reserved = match add(asker, account, name).await {
        // Someone was a moment faster.
        Err(error) if db::is_unique_violation(&error) => match standing(asker.by.person, name).await? {
            Standing::Theirs(theirs) => Reserved::Theirs(theirs),
            Standing::Free | Standing::Taken => Reserved::Taken,
        },
        added => added?,
    };
    if !matches!(reserved, Reserved::Done(_)) && rate_limits::attempt(CHECK_SITE_NAME, person).await?.is_ok() {
        counted.take_back().await?;
    }
    Ok(reserved)
}

async fn add(asker: Asker, account: Uuid, name: &Name) -> laravel::Result<Reserved> {
    let person = asker.by.person;
    db::transaction_with_attempts(people::TRIES, async |_| {
        if !people::lock_for(asker).await? {
            return Ok(Reserved::Nobody);
        }
        // Before anything is only read: a warning at this moment must be seen here, or wait for this. So must a change
        // of their role.
        if !people::lock_account(account).await? || may_change(person, account).await? != Some(true) {
            return Ok(Reserved::NotAllowed);
        }
        if stops::is_stopped(account).await? {
            return Ok(Reserved::Stopped);
        }
        if let Some(until) = fair_names::no_new_names_until(account).await? {
            return Ok(Reserved::Warned(until));
        }
        match standing(person, name).await? {
            Standing::Free => {}
            Standing::Taken => return Ok(Reserved::Taken),
            Standing::Theirs(theirs) => return Ok(Reserved::Theirs(theirs)),
        }
        // A row that is over can wait for the clean-up. It's looked for first, because a deletion that finds
        // nothing makes others wait on MySQL and MariaDB.
        let old: Option<Uuid> = from_all().filter(col("name").eq(name.as_str())).value("id").await?;
        if let Some(old) = old {
            // Nothing is deleted if the clean-up was there a moment ago, which leaves the name free. If somebody else
            // was, there's a new row, and the database refuses this one.
            forget(vec![old]).await?;
        }
        let id = uuid7();
        table()
            .insert(values! { id: id, name: name.as_str(), account_id: account, reserved_at: now() })
            .await?;
        audit::record(asker.by, Action::SiteNameReserved, Some(id), None).await?;
        Ok(Reserved::Done(id))
    })
    .await
}

/// What came of releasing a name, or of taking it back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Changed {
    Done,
    /// It was so already.
    Already,
    /// No account of theirs has it. It may have been free for others since a moment ago.
    NotTheirs,
    /// Their role in the account doesn't allow it.
    NotAllowed,
    /// Staff released or froze it, so only they can change it.
    UpToStaff,
    /// There's a site with it, which must be deleted first.
    HasSite,
    TooMany(TooMany),
    /// As in [`Reserved`].
    Nobody,
}

/// Release a name. Whoever calls this must have asked for a fresh check (Decision 44).
pub async fn release(asker: Asker, id: Uuid) -> laravel::Result<Changed> {
    change(asker, id, true).await
}

/// Take back a name that was released less than [`KEPT_FOR`] ago. It's as if it had never been released.
pub async fn take_back(asker: Asker, id: Uuid) -> laravel::Result<Changed> {
    let changed = change(asker, id, false).await?;
    // Another member can have taken it back a moment ago, or somebody else can have reserved it.
    if changed == Changed::Already && find(asker.by.person, id).await?.is_none() {
        return Ok(Changed::NotTheirs);
    }
    Ok(changed)
}

async fn change(asker: Asker, id: Uuid, release: bool) -> laravel::Result<Changed> {
    #[derive(db::FromRow)]
    struct Now {
        account_id: Option<Uuid>,
        released_in: Option<Uuid>,
        frozen_in: Option<Uuid>,
    }
    let person = asker.by.person;
    db::transaction_with_attempts(people::TRIES, async |_| {
        if !people::lock_for(asker).await? {
            return Ok(Changed::Nobody);
        }
        let now_it_is: Option<Now> = from_all()
            .select(["account_id", "released_in", "frozen_in"])
            .filter(col("id").eq(id) & is_kept())
            .first()
            .await?;
        let Some((name, account)) = now_it_is.and_then(|name| name.account_id.map(|account| (name, account))) else {
            return Ok(Changed::NotTheirs);
        };
        // What was read above can have changed before this lock. The update below looks again.
        people::lock_account(account).await?;
        match may_change(person, account).await? {
            Some(true) => {}
            Some(false) => return Ok(Changed::NotAllowed),
            None => return Ok(Changed::NotTheirs),
        }
        if name.released_in.is_some() || name.frozen_in.is_some() {
            return Ok(Changed::UpToStaff);
        }
        // Making one locks the account too.
        if release && hosting::uses(id).await? {
            return Ok(Changed::HasSite);
        }
        // In the transaction: only a change counts.
        let counted = match rate_limits::attempt(CHANGE_SITE_NAME, Who::Person(person)).await? {
            Ok(counted) => counted,
            Err(too_many) => return Ok(Changed::TooMany(too_many)),
        };
        // Another member can be doing the same, staff can be deciding about it, and someone else can be reserving a
        // name that has just become free. They wait for this row, and it's changed only if it's still as it must be.
        let one = table()
            .filter(col("id").eq(id) & col("account_id").eq(account))
            .filter(col("released_in").is_null() & col("frozen_in").is_null());
        let changed = if release {
            one.filter(col("released_at").is_null())
                .update(values! { released_at: now() })
                .await?
        } else {
            one.filter(col("released_at").is_not_null() & is_kept())
                .update(values! { released_at: None::<Timestamp> })
                .await?
        };
        if changed == 0 {
            counted.take_back().await?;
            return Ok(Changed::Already);
        }
        let action = if release {
            Action::SiteNameReleased
        } else {
            Action::SiteNameTakenBack
        };
        audit::record(asker.by, action, Some(id), None).await?;
        Ok(Changed::Done)
    })
    .await
}

/// One name, for a member of the account that has it.
pub async fn find(person: Uuid, id: Uuid) -> laravel::Result<Option<SiteName>> {
    of_person(person).filter(col("site_names.id").eq(id)).first().await
}

pub async fn count(person: Uuid) -> laravel::Result<u64> {
    of_person(person).count().await
}

/// The newest names of one account, for a member who can open it, and how many there are.
pub async fn newest_of(person: Uuid, account: Uuid, most: u64) -> laravel::Result<(Vec<SiteName>, u64)> {
    let theirs = || of_person(person).filter(col("site_names.account_id").eq(account));
    Ok((newest_first(theirs(), most).await?, theirs().count().await?))
}

/// The newest names of the accounts that someone belongs to.
pub async fn newest(person: Uuid, most: u64) -> laravel::Result<Vec<SiteName>> {
    newest_first(of_person(person), most).await
}

/// Those that have a site, newest first.
pub async fn with_sites(person: Uuid, most: u64) -> laravel::Result<Vec<SiteName>> {
    newest_first(of_person(person).filter(hosting::has_site()), most).await
}

async fn newest_first(names: Builder, most: u64) -> laravel::Result<Vec<SiteName>> {
    names
        .order_by(col("site_names.reserved_at").desc())
        .order_by(col("site_names.id").desc())
        .limit(most)
        .get()
        .await
}

/// Their names in alphabetical order, from the first one after `after`.
pub async fn after(person: Uuid, after: &str, most: u64) -> laravel::Result<Vec<SiteName>> {
    of_person(person)
        .filter(col("site_names.name").gt(after))
        .order_by(col("site_names.name"))
        .limit(most)
        .get()
        .await
}

/// Whether an account has a name, or can still take one back.
pub(crate) async fn has_any(account: Uuid) -> laravel::Result<bool> {
    from_all()
        .filter(col("account_id").eq(account) & is_kept())
        .exists()
        .await
}

/// An account is being deleted. Its names are released like any others, but nothing says any more whose they were, so
/// nobody can take them back.
pub(crate) async fn account_deleted(account: Uuid) -> laravel::Result<()> {
    let theirs = || table().filter(col("account_id").eq(account));
    theirs()
        .filter(col("released_at").is_null())
        .update(values! { released_at: now() })
        .await?;
    theirs()
        .update(values! {
            account_id: None::<Uuid>, released_in: None::<Uuid>, frozen_in: None::<Uuid>, appealed_in: None::<Uuid>,
        })
        .await?;
    Ok(())
}

/// There's a site with this name from now on. Needs the lock on the account.
pub(crate) async fn has_site_now(id: Uuid) -> laravel::Result<()> {
    table()
        .filter(col("id").eq(id))
        .update(values! { had_site: true })
        .await?;
    Ok(())
}

/// Forget those of these names that are free, in a transaction. A site with one of them goes at the same moment.
async fn forget(names: Vec<Uuid>) -> laravel::Result<()> {
    let free: Vec<Uuid> = table()
        .filter(col("id").is_in(names) & is_over())
        .lock_for_update()
        .pluck("id")
        .await?;
    if free.is_empty() {
        return Ok(());
    }
    hosting::names_are_free(&free).await?;
    table().filter(col("id").is_in(free)).delete().await?;
    Ok(())
}

/// Forget the names that are free again. Safe to run from several copies of the app at once.
pub async fn clean_up() -> laravel::Result<()> {
    let names: Vec<Uuid> = from_all().filter(is_over()).limit(IN_A_ROUND).pluck("id").await?;
    if names.is_empty() {
        return Ok(());
    }
    // On MySQL it and someone who reserves one of these names can wait for each other. Then one of them starts again.
    db::transaction_with_attempts(people::TRIES, async |_| forget(names.clone()).await).await
}

fn role_may_change(role: &str) -> bool {
    Role::from_stored(role).is_some_and(Role::may_change_names)
}

/// Whether someone's role in an account allows them to change its names, or `None` if they don't belong to it or can't
/// open it. Needs the lock on the account.
async fn may_change(person: Uuid, account: Uuid) -> laravel::Result<Option<bool>> {
    let role = organizations::role_in(person, account).await?;
    Ok(role.as_deref().map(role_may_change))
}

/// An account that someone can reserve a name for.
#[derive(Debug, Clone, db::FromRow)]
pub struct Choice {
    pub id: Uuid,
    pub name: String,
    kind: String,
}

impl Choice {
    #[must_use]
    pub fn is_personal(&self) -> bool {
        self.kind == people::PERSONAL
    }
}

/// The accounts whose names someone may change: first their own, and then the organizations by name.
pub async fn choices(person: Uuid) -> laravel::Result<Vec<Choice>> {
    let may = Role::ALL.into_iter().filter(|role| role.may_change_names());
    let mut choices: Vec<Choice> = db::table("accounts")
        .use_write_connection()
        .join("memberships", col("memberships.account_id").eq(col("accounts.id")))
        .filter(col("memberships.person_id").eq(person) & organizations::opens_for(person))
        .filter(col("memberships.role").is_in(may.map(Role::as_str).collect::<Vec<_>>()))
        .select([
            col("accounts.id").alias("id"),
            col("accounts.name").alias("name"),
            col("accounts.kind").alias("kind"),
        ])
        .order_by(col("accounts.name"))
        .order_by(col("accounts.id"))
        .get()
        .await?;
    choices.sort_by_key(|choice| !choice.is_personal());
    Ok(choices)
}

/// The names of the accounts that someone belongs to and can open, whatever their role.
fn of_person(person: Uuid) -> Builder {
    of_every_account(person).filter(organizations::opens_for(person))
}

/// The same with those of organizations that they can't open.
fn of_every_account(person: Uuid) -> Builder {
    from_all()
        .join(
            "memberships",
            col("memberships.account_id").eq(col("site_names.account_id")),
        )
        .join("accounts", col("accounts.id").eq(col("site_names.account_id")))
        .filter(col("memberships.person_id").eq(person) & is_kept())
        .select([
            col("site_names.id").alias("id"),
            col("site_names.account_id").alias("account_id"),
            col("site_names.had_site").alias("had_site"),
            col("site_names.name").alias("name"),
            col("site_names.reserved_at").alias("reserved_at"),
            col("site_names.released_at").alias("released_at"),
            col("site_names.released_in").alias("released_in"),
            col("site_names.frozen_in").alias("frozen_in"),
            col("site_names.appealed_in").alias("appealed_in"),
            col("accounts.name").alias("account_name"),
            col("accounts.kind").alias("account_kind"),
            col("memberships.role").alias("role"),
        ])
}

/// Reserved, or released so lately that it can come back, or an appeal waits.
fn is_kept() -> Condition {
    col("site_names.released_at").is_null()
        | col("site_names.released_at").gt(now() - KEPT_FOR)
        | (col("site_names.had_site").eq(true) & col("site_names.released_at").gt(now() - KEPT_AFTER_A_SITE))
        | col("site_names.appealed_in").is_not_null()
}

/// Free for everyone. The opposite of [`is_kept`].
fn is_over() -> Condition {
    col("site_names.released_at").le(now() - KEPT_FOR)
        & (col("site_names.had_site").eq(false) | col("site_names.released_at").le(now() - KEPT_AFTER_A_SITE))
        & col("site_names.appealed_in").is_null()
}

fn from_all() -> Builder {
    table().use_write_connection()
}

fn table() -> Builder {
    db::table("site_names")
}

#[cfg(test)]
mod tests {
    use laravel::time::Timestamp;

    use super::runs_out;

    #[test]
    fn the_90_days_start_when_hosting_opens_or_with_a_later_reservation() {
        let day = |day: i64| Timestamp::from_second(day * 24 * 3600).unwrap();
        assert_eq!(runs_out(day(5), None), None);
        assert_eq!(runs_out(day(5), Some(day(100))), Some(day(190)));
        assert_eq!(runs_out(day(100), Some(day(100))), Some(day(190)));
        assert_eq!(runs_out(day(150), Some(day(100))), Some(day(240)));
    }
}
