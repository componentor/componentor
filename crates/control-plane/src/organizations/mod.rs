//! Organizations: accounts with several people (record 0003, Decisions 6, 13, 14, 30, 45 and 52).
//!
//! 1. Here: making one, its name, the rule about two-factor sign-in, and deleting it.
//! 2. [`members`]: who belongs to it, and as what.
//! 3. [`invitations`]: the links with which people join.
//! 4. [`stops`]: staff stop an organization from reserving names, and the appeal against that.
//! 5. [`ownership`]: the search for an owner when every owner is blocked.
//! 6. [`ending`]: what happens if nobody wants to be one.
//!
//! **Who may do what** is in `roles.rs`, and [`role_in`] is the only way to a role. It says that someone isn't a member
//! if the organization demands two-factor sign-in and they have none. So nothing here opens for them, by whatever way.
//!
//! **Locks.** Every change locks people first, by their IDs, then the row in `accounts`, and then whatever belongs to
//! the account. So two changes to one organization happen one after the other, on every copy of the app. What decides
//! is read with a lock too: on MySQL and MariaDB, a transaction that has read something doesn't see anything newer
//! without that.
//!
//! **There is always an owner.** Nobody can leave, be removed or get another role if no owner would be left who can act.
//! An owner who is blocked can't.

pub mod ending;
pub mod invitations;
pub mod members;
pub mod ownership;
pub mod stops;

use laravel::db::{self, Builder, Condition, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;

use crate::audit::{self, Action, By};
use crate::people::{self, Asker};
use crate::rate_limits::{self, ORGANIZE, RENAME, TooMany, Who};
use crate::roles::Role;
use crate::session::now;
use crate::sign_in::{LONGEST_NAME, one_line};
use crate::{bans, fair_names, hosting, second_step, site_names};

pub(crate) const ORGANIZATION: &str = "organization";

/// An organization, as one of its members sees it.
#[derive(Debug, Clone)]
pub struct Organization {
    pub id: Uuid,
    pub name: String,
    pub created_at: Timestamp,
    /// Since when its members need two-factor sign-in.
    pub two_factor_since: Option<Timestamp>,
    /// Nothing for a role that this version doesn't know.
    pub role: Option<Role>,
    /// Whether they have what the organization demands. If not, all they may do is leave.
    pub is_open: bool,
}

/// The organizations that someone belongs to, by name.
pub async fn of(person: Uuid) -> laravel::Result<Vec<Organization>> {
    theirs(person, None).await
}

/// An organization that someone belongs to.
pub async fn find(person: Uuid, id: Uuid) -> laravel::Result<Option<Organization>> {
    Ok(theirs(person, Some(id)).await?.pop())
}

async fn theirs(person: Uuid, only: Option<Uuid>) -> laravel::Result<Vec<Organization>> {
    #[derive(db::FromRow)]
    struct Row {
        id: Uuid,
        name: String,
        created_at: Timestamp,
        two_factor_since: Option<Timestamp>,
        role: String,
    }
    let mut rows = accounts()
        .use_write_connection()
        .join("memberships", col("memberships.account_id").eq(col("accounts.id")))
        .filter(col("memberships.person_id").eq(person) & col("accounts.kind").eq(ORGANIZATION))
        .select([
            col("accounts.id").alias("id"),
            col("accounts.name").alias("name"),
            col("accounts.created_at").alias("created_at"),
            col("accounts.two_factor_since").alias("two_factor_since"),
            col("memberships.role").alias("role"),
        ])
        .order_by(col("accounts.name"))
        .order_by(col("accounts.id"));
    if let Some(id) = only {
        rows = rows.filter(col("accounts.id").eq(id));
    }
    let rows: Vec<Row> = rows.get().await?;
    let asks = rows.iter().any(|row| row.two_factor_since.is_some());
    let has_two_factor = asks && second_step::is_on(person).await?;
    Ok(rows
        .into_iter()
        .map(|row| Organization {
            id: row.id,
            name: row.name,
            created_at: row.created_at,
            is_open: row.two_factor_since.is_none() || has_two_factor,
            two_factor_since: row.two_factor_since,
            role: Role::from_stored(&row.role),
        })
        .collect())
}

/// What staff see of an organization, besides its members and its names.
#[derive(Debug, Clone, db::FromRow)]
pub struct Details {
    pub name: String,
    pub created_at: Timestamp,
    pub two_factor_since: Option<Timestamp>,
}

/// An organization, whoever asks. Nothing for a personal account. Only for staff.
pub async fn for_staff(id: Uuid) -> laravel::Result<Option<Details>> {
    one(id)
        .use_write_connection()
        .select(["name", "created_at", "two_factor_since"])
        .filter(col("kind").eq(ORGANIZATION))
        .first()
        .await
}

/// For a query with the table `accounts`: those that this member can open, because they have the two-factor sign-in
/// that the account demands, or it demands none.
pub(crate) fn opens_for(person: Uuid) -> Condition {
    let second_step = db::table("second_steps").filter(col("person_id").eq(person));
    col("accounts.two_factor_since").is_null() | db::exists(second_step)
}

/// Someone's role in an account of either kind, as it's stored. `None` if they don't belong to it, or lack the
/// two-factor sign-in that it demands. Needs the lock on the account, and it stays so until the end of the transaction.
pub(crate) async fn role_in(person: Uuid, account: Uuid) -> laravel::Result<Option<String>> {
    let role: Option<String> = memberships(account)
        .use_write_connection()
        .filter(col("person_id").eq(person))
        .lock_for_update()
        .value("role")
        .await?;
    if role.is_none() {
        return Ok(None);
    }
    let since: Option<Option<Timestamp>> = one(account)
        .use_write_connection()
        .lock_for_update()
        .value("two_factor_since")
        .await?;
    if since.flatten().is_some() && !second_step::is_on(person).await? {
        return Ok(None);
    }
    Ok(role)
}

/// Why someone can't do something in an organization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// They don't belong to it, or can't open it.
    NotTheirs,
    /// Their role doesn't allow it.
    NotAllowed,
    /// The person is gone, or this browser was signed out a moment ago.
    Nobody,
}

/// Lock the person who asks, and the organization. Gives their role.
async fn lock_role(asker: Asker, organization: Uuid) -> laravel::Result<Result<Role, Refused>> {
    if !people::lock_for(asker).await? {
        return Ok(Err(Refused::Nobody));
    }
    role_behind_lock(asker.by.person, organization).await
}

/// The same for someone whose own row is locked.
async fn role_behind_lock(person: Uuid, organization: Uuid) -> laravel::Result<Result<Role, Refused>> {
    if !lock_organization(organization).await? {
        return Ok(Err(Refused::NotTheirs));
    }
    let Some(role) = role_in(person, organization).await? else {
        return Ok(Err(Refused::NotTheirs));
    };
    Ok(Role::from_stored(&role).ok_or(Refused::NotAllowed))
}

/// Lock an organization. Says whether there is one with this ID: a personal account isn't one.
async fn lock_organization(id: Uuid) -> laravel::Result<bool> {
    let kind: Option<String> = one(id).lock_for_update().value("kind").await?;
    Ok(kind.as_deref() == Some(ORGANIZATION))
}

/// The log has one target for each entry. What concerns an organization and someone or something in it gets two, one
/// right after the other. So whoever reads what happened in the organization finds it, and so does whoever reads what
/// happened to the person.
async fn record_in(by: By, action: Action, organization: Uuid, target: Uuid) -> laravel::Result<()> {
    audit::record(by, action, Some(organization), None).await?;
    audit::record(by, action, Some(target), None).await
}

/// Why a name for an organization can't be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unusable {
    /// There's nothing in it that can be seen.
    Empty,
    TooLong,
}

fn name_from(typed: &str) -> Result<String, Unusable> {
    let name = one_line(typed);
    match name.chars().count() {
        0 => Err(Unusable::Empty),
        length if length > LONGEST_NAME => Err(Unusable::TooLong),
        _ => Ok(name),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Created {
    /// With its ID.
    Done(Uuid),
    Unusable(Unusable),
    TooMany(TooMany),
    /// As in [`Refused`].
    Nobody,
}

/// Make an organization. Whoever does is its owner.
pub async fn create(asker: Asker, name: &str) -> laravel::Result<Created> {
    let name = match name_from(name) {
        Ok(name) => name,
        Err(why) => return Ok(Created::Unusable(why)),
    };
    let person = asker.by.person;
    db::transaction_with_attempts(people::TRIES, async |_| {
        if !people::lock_for(asker).await? {
            return Ok(Created::Nobody);
        }
        // In the transaction and behind the lock: only one that is made counts, and never one too many.
        if let Err(too_many) = rate_limits::attempt(ORGANIZE, Who::Person(person)).await? {
            return Ok(Created::TooMany(too_many));
        }
        let id = uuid7();
        accounts()
            .insert(values! { id: id, kind: ORGANIZATION, name: &name, created_at: now() })
            .await?;
        members::add(id, person, Role::Owner, now()).await?;
        audit::record(asker.by, Action::OrganizationCreated, Some(id), None).await?;
        Ok(Created::Done(id))
    })
    .await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Renamed {
    Done,
    /// It has that name already.
    Same,
    Unusable(Unusable),
    TooMany(TooMany),
    Refused(Refused),
}

pub async fn rename(asker: Asker, id: Uuid, name: &str) -> laravel::Result<Renamed> {
    let name = match name_from(name) {
        Ok(name) => name,
        Err(why) => return Ok(Renamed::Unusable(why)),
    };
    db::transaction_with_attempts(people::TRIES, async |_| {
        match lock_role(asker, id).await? {
            Ok(role) if role.may_run_it() => {}
            Ok(_) => return Ok(Renamed::Refused(Refused::NotAllowed)),
            Err(refused) => return Ok(Renamed::Refused(refused)),
        }
        let before: Option<String> = one(id).lock_for_update().value("name").await?;
        if before.as_ref() == Some(&name) {
            return Ok(Renamed::Same);
        }
        if let Err(too_many) = rate_limits::attempt(RENAME, Who::Person(asker.by.person)).await? {
            return Ok(Renamed::TooMany(too_many));
        }
        one(id).update(values! { name: &name }).await?;
        audit::record(asker.by, Action::OrganizationRenamed, Some(id), None).await?;
        Ok(Renamed::Done)
    })
    .await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleSet {
    Done,
    /// It was so already.
    Already,
    /// Whoever demands two-factor sign-in must have it (Decision 45). Otherwise they'd shut themselves out.
    NeedsOwn,
    Refused(Refused),
}

/// Demand two-factor sign-in from every member, or stop doing so. Members without it stay, but can't open the
/// organization until they have it. Whoever calls this must have asked for a fresh check (Decision 44).
pub async fn demand_two_factor(asker: Asker, id: Uuid, on: bool) -> laravel::Result<RuleSet> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        match lock_role(asker, id).await? {
            Ok(role) if role.may_run_it() => {}
            Ok(_) => return Ok(RuleSet::Refused(Refused::NotAllowed)),
            Err(refused) => return Ok(RuleSet::Refused(refused)),
        }
        // Their own row is locked, and turning it off waits for that too.
        if on && !second_step::is_on(asker.by.person).await? {
            return Ok(RuleSet::NeedsOwn);
        }
        let (as_it_was, since, action) = if on {
            (
                col("two_factor_since").is_null(),
                Some(now()),
                Action::TwoFactorRequired,
            )
        } else {
            (
                col("two_factor_since").is_not_null(),
                None,
                Action::TwoFactorNotRequired,
            )
        };
        let changed = one(id)
            .filter(as_it_was)
            .update(values! { two_factor_since: since })
            .await?;
        if changed == 0 {
            return Ok(RuleSet::Already);
        }
        audit::record(asker.by, action, Some(id), None).await?;
        Ok(RuleSet::Done)
    })
    .await
}

/// Delete an organization at once, with everything in it. Its names are released, and nobody can take them back.
/// Whoever calls this must have asked for a fresh check (Decision 44).
pub async fn delete(asker: Asker, id: Uuid) -> laravel::Result<Result<(), Refused>> {
    db::transaction_with_attempts(people::TRIES, async |_| {
        match lock_role(asker, id).await? {
            Ok(role) if role.may_run_it() => {}
            Ok(_) => return Ok(Err(Refused::NotAllowed)),
            Err(refused) => return Ok(Err(refused)),
        }
        remove(id).await?;
        audit::record(asker.by, Action::OrganizationDeleted, Some(id), None).await?;
        Ok(Ok(()))
    })
    .await
}

/// Take away an organization and everything of it. The log stays. Needs the lock on it.
///
/// Every new table with something of an account's must be added here. The test
/// `nothing_of_a_deleted_organization_stays` fails until it is.
async fn remove(id: Uuid) -> laravel::Result<()> {
    fair_names::account_deleted(id).await?;
    hosting::account_deleted(id).await?;
    site_names::account_deleted(id).await?;
    invitations::organization_deleted(id).await?;
    stops::organization_deleted(id).await?;
    ownership::organization_deleted(id).await?;
    memberships(id).delete().await?;
    one(id).delete().await?;
    Ok(())
}

/// An organization that would have no owner who can act without this person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Needs {
    pub id: Uuid,
    /// Nobody else belongs to it, so nobody else misses it.
    pub is_alone: bool,
    /// Another owner stays behind, but is blocked.
    pub keeps_an_owner: bool,
}

/// The organizations that need this person. In a transaction they're locked until its end, so two owners who leave at
/// the same moment see each other.
pub async fn that_need(person: Uuid) -> laravel::Result<Vec<Needs>> {
    let mut they_need = Vec::new();
    for id in lock_owned_by(person).await? {
        let everyone = everyone_in(id).await?;
        // Someone may have taken that role from them before the lock.
        let owns = everyone.iter().any(|one| one.person_id == person && one.is_owner());
        if owns && !is_any_owner_left(&everyone, person).await? {
            let is_alone = everyone.len() == 1;
            let keeps_an_owner = everyone.iter().any(|one| one.person_id != person && one.is_owner());
            they_need.push(Needs {
                id,
                is_alone,
                keeps_an_owner,
            });
        }
    }
    Ok(they_need)
}

/// The organizations that someone owns, locked in the order of their IDs.
async fn lock_owned_by(person: Uuid) -> laravel::Result<Vec<Uuid>> {
    let owned: Vec<Uuid> = db::table("memberships")
        .use_write_connection()
        .filter(col("person_id").eq(person) & col("role").eq(people::OWNER))
        .pluck("account_id")
        .await?;
    accounts()
        .use_write_connection()
        .filter(col("id").is_in(owned) & col("kind").eq(ORGANIZATION))
        .order_by(col("id"))
        .lock_for_update()
        .pluck("id")
        .await
}

/// A row in `memberships`.
#[derive(Debug, db::FromRow)]
struct Membership {
    person_id: Uuid,
    role: String,
    created_at: Timestamp,
}

impl Membership {
    fn is_owner(&self) -> bool {
        self.role == people::OWNER
    }
}

/// Every member as it is now. Needs the lock on the organization.
async fn everyone_in(id: Uuid) -> laravel::Result<Vec<Membership>> {
    everyone(id).lock_for_update().get().await
}

fn everyone(id: Uuid) -> Builder {
    memberships(id)
        .select(["person_id", "role", "created_at"])
        .order_by(col("person_id"))
}

/// Whether an owner who can act is left without this person.
async fn is_any_owner_left(everyone: &[Membership], without: Uuid) -> laravel::Result<bool> {
    for member in everyone {
        if member.person_id != without && member.is_owner() && !bans::is_blocked(member.person_id).await? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A person's account is being deleted, and with it their memberships. An organization with nobody else in it goes too,
/// and what they left in the others, except for the names. Nobody may be deleted whom others need: `leaving`, `unused` and `deleted` ask
/// [`that_need`] first.
pub(crate) async fn person_deleted(person: Uuid) -> laravel::Result<()> {
    for organization in that_need(person).await? {
        if organization.is_alone {
            remove(organization.id).await?;
            audit::record_by_app_about(person, Action::OrganizationDeleted, organization.id).await?;
        }
    }
    db::table("memberships")
        .filter(col("person_id").eq(person))
        .delete()
        .await?;
    invitations::person_deleted(person).await?;
    ownership::person_deleted(person).await
}

/// Forget what is over, go on with the search for owners, and delete the organizations that nobody wants to own. Safe to
/// run from several copies of the app at once.
pub async fn clean_up() -> laravel::Result<()> {
    invitations::clean_up().await?;
    stops::clean_up().await?;
    ending::look().await
}

fn one(id: Uuid) -> Builder {
    accounts().filter(col("id").eq(id))
}

fn accounts() -> Builder {
    db::table("accounts")
}

fn memberships(account: Uuid) -> Builder {
    db::table("memberships").filter(col("account_id").eq(account))
}
