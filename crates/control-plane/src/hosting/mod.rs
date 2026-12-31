//! Sites that we run for people (record 0011).
//!
//! Here is only how each site **should** be, and how it was when we last heard. A program of its own, with rights that
//! this app must never have, asks for that and makes it so ([`wishes`]). So this app can't start anything on a server.
//!
//! A site belongs to a reserved name, and so to an account. Whoever may change the names of the account may stop, start
//! and delete its sites. Only the person who made a site can sign in to it from here ([`sign_ins`]).
//!
//! Every change locks the person who asks and the account, like every change to a name.

pub mod by_staff;
pub mod sign_ins;
pub mod wishes;

use std::time::Duration;

use componentor_hosting_wire::{State, Wish};
use laravel::config::config;
use laravel::db::{self, Builder, Condition, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;

use crate::audit::{self, Action};
use crate::config::hosting::Hosting;
use crate::organizations::stops;
use crate::people::{self, Asker};
use crate::rate_limits::{self, CHANGE_SITE, NEW_SITES_FROM_HERE, TooMany, Who, new_sites};
use crate::roles::Role;
use crate::session::now;
use crate::site_names::{self, SiteName};
use crate::{emails, fair_names, organizations, terms};

/// How long a deleted site can be brought back. The program that has the backup keeps it for at least as long.
pub const KEPT_FOR: Duration = Duration::from_hours(30 * 24);

/// After this, the page says that it takes longer than it should.
pub const USUALLY_WITHIN: Duration = Duration::from_mins(2);

/// How many backups of deleted sites an account can have before it has to wait for one of them to be erased. They take room
/// too.
const MOST_KEPT: u64 = 3;

pub const LONGEST_TITLE: usize = 100;

/// The languages that a site can begin with. More can be added on the site.
pub const LANGUAGES: [&str; 2] = ["en", "nb"];

#[derive(Debug, Clone, db::FromRow)]
pub struct HostedSite {
    pub id: Uuid,
    pub site_name_id: Uuid,
    pub name: String,
    pub made_by: Option<Uuid>,
    pub title: String,
    pub language: String,
    wish: String,
    round: i64,
    state: Option<String>,
    state_round: i64,
    port: Option<i32>,
    pub version: Option<String>,
    pub copied_at: Option<Timestamp>,
    copy_bytes: Option<i64>,
    pub made_at: Timestamp,
    pub changed_at: Timestamp,
    pub deleted_at: Option<Timestamp>,
}

const COLUMNS: [&str; 17] = [
    "id",
    "site_name_id",
    "name",
    "made_by",
    "title",
    "language",
    "wish",
    "round",
    "state",
    "state_round",
    "port",
    "version",
    "copied_at",
    "copy_bytes",
    "made_at",
    "changed_at",
    "deleted_at",
];

/// How a site is, for someone who looks at its page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// It's being made, or started.
    Starting,
    Runs,
    Stopping,
    Stopped,
    Deleting,
    /// Until this moment it can be brought back.
    Deleted(Timestamp),
    /// It didn't work. It's tried again and again.
    Failed,
    /// There's no room for it on our servers.
    Full,
}

impl Phase {
    /// Whether it goes on to another by itself.
    #[must_use]
    pub const fn is_on_its_way(self) -> bool {
        matches!(
            self,
            Self::Starting | Self::Stopping | Self::Deleting | Self::Failed | Self::Full
        )
    }
}

impl HostedSite {
    #[must_use]
    pub fn phase(&self) -> Phase {
        // An answer to an earlier wish says nothing about this one.
        let state = (self.state_round == self.round)
            .then(|| state_from(self.state.as_deref()))
            .flatten();
        match (self.wish(), state) {
            (Wish::Runs, Some(State::Runs)) => Phase::Runs,
            (Wish::Runs, Some(State::Full)) => Phase::Full,
            (Wish::Stopped, Some(State::Stopped | State::Kept | State::Nothing)) => Phase::Stopped,
            (Wish::Gone, Some(State::Kept | State::Nothing)) => {
                Phase::Deleted(self.deleted_at.unwrap_or(self.changed_at) + KEPT_FOR)
            }
            (Wish::Runs | Wish::Stopped, Some(State::Failed)) => Phase::Failed,
            (Wish::Runs, _) => Phase::Starting,
            (Wish::Stopped, _) => Phase::Stopping,
            // Also when it failed: whoever deleted it has nothing more to do.
            (Wish::Gone, _) => Phase::Deleting,
        }
    }

    pub(crate) fn wish(&self) -> Wish {
        match self.wish.as_str() {
            RUNS => Wish::Runs,
            GONE => Wish::Gone,
            // What nobody knows does the least harm like this.
            _ => Wish::Stopped,
        }
    }

    /// The same as long as nothing that a page shows has changed.
    #[must_use]
    pub fn mark(&self) -> String {
        let state = self.state.as_deref().unwrap_or("none");
        format!("{}-{}-{state}", self.round, self.state_round)
    }

    /// How large its last copy was, for people. That is about what the site has.
    #[must_use]
    pub fn copy_size(&self) -> Option<String> {
        let megabytes = u64::try_from(self.copy_bytes?).ok()?.div_ceil(1_000_000);
        Some(format!("{megabytes} MB"))
    }

    /// Where the site is, without a slash at the end.
    #[must_use]
    pub fn address(&self) -> String {
        let port = self.port.map(|port| port.to_string()).unwrap_or_default();
        let config = config();
        let template = &config.section::<Hosting>().address;
        template.replace("{name}", &self.name).replace("{port}", &port)
    }
}

const RUNS: &str = "runs";
const STOPPED: &str = "stopped";
const GONE: &str = "gone";

const fn stored(wish: Wish) -> &'static str {
    match wish {
        Wish::Runs => RUNS,
        Wish::Stopped => STOPPED,
        Wish::Gone => GONE,
    }
}

const STATES: [(State, &str); 6] = [
    (State::Runs, "runs"),
    (State::Stopped, "stopped"),
    (State::Kept, "kept"),
    (State::Nothing, "nothing"),
    (State::Failed, "failed"),
    (State::Full, "full"),
];

fn state_from(stored: Option<&str>) -> Option<State> {
    STATES
        .into_iter()
        .find(|(_, name)| Some(*name) == stored)
        .map(|(state, _)| state)
}

fn stored_state(state: State) -> &'static str {
    STATES
        .into_iter()
        .find(|(one, _)| *one == state)
        .expect("each state is there")
        .1
}

/// Whether this person can make sites at the moment.
#[must_use]
pub fn may_make(person: Uuid) -> bool {
    config().section::<Hosting>().lets(person)
}

/// The site with this name, for someone who can see the name.
pub async fn of_name(name: Uuid) -> laravel::Result<Option<HostedSite>> {
    from_all().filter(col("site_name_id").eq(name)).first().await
}

/// The sites that aren't deleted, of the accounts that someone belongs to, each with its name.
pub async fn of_person(person: Uuid, most: u64) -> laravel::Result<Vec<(SiteName, HostedSite)>> {
    let mut sites = Vec::new();
    for name in site_names::with_sites(person, most).await? {
        if let Some(site) = of_name(name.id).await?.filter(|site| site.wish() != Wish::Gone) {
            sites.push((name, site));
        }
    }
    Ok(sites)
}

/// Those rows of `hosted_sites` whose name is the one in the query around this one, and that aren't deleted.
pub(crate) fn has_site() -> Condition {
    db::exists(
        table().filter(col("hosted_sites.site_name_id").eq(col("site_names.id")) & col("hosted_sites.wish").ne(GONE)),
    )
}

/// Whether there's a site with the name that isn't deleted. Then the name can't be released.
pub(crate) async fn uses(name: Uuid) -> laravel::Result<bool> {
    from_all()
        .filter(col("site_name_id").eq(name) & col("wish").ne(GONE))
        .exists()
        .await
}

/// What came of making or changing a site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Changed {
    Done,
    /// It was so already, or somebody has just changed it in another way. The page says how it is.
    Already,
    /// No account of theirs has the name.
    NotTheirs,
    /// Their role in the account doesn't allow it, or they aren't on the list.
    NotAllowed,
    /// Staff released or froze the name.
    UpToStaff,
    /// There are as many sites as there can be.
    Full,
    /// The account has as many as it can have, or this person has.
    HasEnough,
    /// They have deleted so many lately that the backups take too much room.
    KeptTooMany,
    /// The account was warned or stopped, and gets nothing new.
    Warned,
    /// Too many sites were made from this address in a day.
    ManyFromHere(TooMany),
    /// Too many sites were made in a day in all.
    ManyToday(TooMany),
    TooMany(TooMany),
    /// The person is gone, or this browser was signed out a moment ago.
    Nobody,
}

/// Whether there's room for another site of an account.
#[derive(Debug, Clone)]
pub enum Room {
    Free,
    /// These are there already, and it can't have more.
    Taken(Vec<HostedSite>),
    KeptTooMany,
    /// The server has no room.
    Full,
}

/// Whether this person can have one more site in this account.
///
/// Those that they made for another account count too, as long as they belong to it. Otherwise each new organization would
/// be a new site.
pub async fn room(person: Uuid, account: Uuid) -> laravel::Result<Room> {
    let config = config();
    let limits = config.section::<Hosting>();
    let there: Vec<HostedSite> = of_both(person, account)
        .filter(col("wish").ne(GONE))
        .order_by(col("made_at"))
        .get()
        .await?;
    if there.len() as u64 >= limits.sites_each {
        return Ok(Room::Taken(there));
    }
    if of_both(person, account).filter(col("wish").eq(GONE)).count().await? >= MOST_KEPT {
        return Ok(Room::KeptTooMany);
    }
    // With those that are only backups, because they take disk space too. The program counts the same way.
    let is_full = from_all().count().await? >= limits.most_sites;
    Ok(if is_full { Room::Full } else { Room::Free })
}

fn of_both(person: Uuid, account: Uuid) -> Builder {
    let belongs = db::table("memberships").filter(
        col("memberships.account_id").eq(col("hosted_sites.account_id")) & col("memberships.person_id").eq(person),
    );
    let theirs = col("made_by").eq(person) & db::exists(belongs);
    from_all().filter(col("account_id").eq(account) | theirs)
}

/// Make a site with a reserved name. It has started when the program says so.
pub async fn make(asker: Asker, name: Uuid, title: &str, language: &str) -> laravel::Result<Changed> {
    let person = asker.by.person;
    let made = db::transaction_with_attempts(people::TRIES, async |_| {
        let theirs = match lock(asker, name).await? {
            Ok(theirs) => theirs,
            Err(refused) => return Ok(refused),
        };
        if !may_make(person) {
            return Ok(Changed::NotAllowed);
        }
        if !theirs.may_change() || theirs.released_at.is_some() {
            return Ok(Changed::UpToStaff);
        }
        if of_name(name).await?.is_some() {
            return Ok(Changed::Already);
        }
        let account = theirs.account_id;
        if stops::is_stopped(account).await? || fair_names::no_new_names_until(account).await?.is_some() {
            return Ok(Changed::Warned);
        }
        match room(person, account).await? {
            Room::Free => {}
            Room::Taken(_) => return Ok(Changed::HasEnough),
            Room::KeptTooMany => return Ok(Changed::KeptTooMany),
            Room::Full => return Ok(Changed::Full),
        }
        if let Err(refused) = count_a_new_one(asker).await? {
            return Ok(refused);
        }
        let id = uuid7();
        table()
            .insert(values! {
                id: id, site_name_id: name, name: theirs.name.as_str(), account_id: theirs.account_id, made_by: person,
                title: title, language: language, wish: RUNS, round: 1, state_round: 0, made_at: now(),
                changed_at: now(),
            })
            .await?;
        site_names::has_site_now(name).await?;
        // The page has them beside the button.
        terms::accept_for_hosting(person).await?;
        audit::record(asker.by, Action::SiteMade, Some(id), None).await?;
        Ok(Changed::Done)
    })
    .await;
    match made {
        // Somebody was a moment faster.
        Err(error) if db::is_unique_violation(&error) => Ok(Changed::Already),
        Ok(Changed::Done) => {
            wishes::announce();
            Ok(Changed::Done)
        }
        other => other,
    }
}

/// In the transaction that makes the site, so only those that are made count.
async fn count_a_new_one(asker: Asker) -> laravel::Result<Result<(), Changed>> {
    let in_a_day = new_sites(config().section::<Hosting>().new_a_day);
    if let Err(too_many) = rate_limits::attempt(CHANGE_SITE, Who::Person(asker.by.person)).await? {
        return Ok(Err(Changed::TooMany(too_many)));
    }
    let from_here = match rate_limits::attempt(NEW_SITES_FROM_HERE, asker.by.ip).await? {
        Ok(counted) => counted,
        Err(too_many) => return Ok(Err(Changed::ManyFromHere(too_many))),
    };
    // It's about nobody, so it's counted for nobody.
    if let Err(too_many) = rate_limits::attempt(in_a_day, Who::Thing(Uuid::nil())).await? {
        from_here.take_back().await?;
        return Ok(Err(Changed::ManyToday(too_many)));
    }
    Ok(Ok(()))
}

/// What someone can do with a site that is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Start,
    Stop,
    /// Whoever asks for this must have passed a fresh check (record 0003, Decision 44).
    Delete,
    BringBack,
}

pub async fn change(asker: Asker, name: Uuid, change: Change) -> laravel::Result<Changed> {
    let person = asker.by.person;
    let changed = db::transaction_with_attempts(people::TRIES, async |_| {
        let theirs = match lock(asker, name).await? {
            Ok(theirs) => theirs,
            Err(refused) => return Ok(refused),
        };
        // Stopping and deleting is up to them also when staff have frozen the name.
        let needs_the_name = matches!(change, Change::Start | Change::BringBack);
        if needs_the_name && (!theirs.may_change() || theirs.released_at.is_some()) {
            return Ok(Changed::UpToStaff);
        }
        let Some(site) = of_name(name).await? else {
            return Ok(Changed::Already);
        };
        let (from, to, action): (&[&str], _, _) = match change {
            Change::Start => (&[STOPPED], Wish::Runs, Action::SiteStarted),
            Change::Stop => (&[RUNS], Wish::Stopped, Action::SiteStopped),
            Change::Delete => (&[RUNS, STOPPED], Wish::Gone, Action::SiteDeleted),
            Change::BringBack => (&[GONE], Wish::Runs, Action::SiteBroughtBack),
        };
        if change == Change::BringBack && site.deleted_at.is_none_or(|at| at + KEPT_FOR <= now()) {
            return Ok(Changed::Already);
        }
        // Its backup has room already, so only the account's own limit counts.
        if change == Change::BringBack && matches!(room(person, theirs.account_id).await?, Room::Taken(_)) {
            return Ok(Changed::HasEnough);
        }
        let counted = match rate_limits::attempt(CHANGE_SITE, Who::Person(person)).await? {
            Ok(counted) => counted,
            Err(too_many) => return Ok(Changed::TooMany(too_many)),
        };
        let changed = table()
            .filter(col("id").eq(site.id) & col("round").eq(site.round) & col("wish").is_in(from.to_vec()))
            .update(values! {
                wish: stored(to), round: site.round + 1, changed_at: now(),
                deleted_at: (to == Wish::Gone).then(now),
            })
            .await?;
        if changed == 0 {
            counted.take_back().await?;
            return Ok(Changed::Already);
        }
        audit::record(asker.by, action, Some(site.id), None).await?;
        if to == Wish::Gone {
            emails::site_deleted(name, &who_may_change(theirs.account_id).await?).await?;
        }
        Ok(Changed::Done)
    })
    .await?;
    if changed == Changed::Done {
        wishes::announce();
    }
    Ok(changed)
}

/// Lock the person and the account, and look at the name after that.
async fn lock(asker: Asker, name: Uuid) -> laravel::Result<Result<SiteName, Changed>> {
    if !people::lock_for(asker).await? {
        return Ok(Err(Changed::Nobody));
    }
    let Some(before) = site_names::find(asker.by.person, name).await? else {
        return Ok(Err(Changed::NotTheirs));
    };
    people::lock_account(before.account_id).await?;
    Ok(match site_names::find(asker.by.person, name).await? {
        None => Err(Changed::NotTheirs),
        Some(theirs) if !theirs.role_allows() => Err(Changed::NotAllowed),
        Some(theirs) => Ok(theirs),
    })
}

/// An account is being deleted, and its sites go with it. Nothing says any more whose they were, so nobody can bring
/// them back.
pub(crate) async fn account_deleted(account: Uuid) -> laravel::Result<()> {
    let theirs = || table().filter(col("account_id").eq(account));
    let ids: Vec<Uuid> = theirs().pluck("id").await?;
    sign_ins::of_sites(&ids).delete().await?;
    theirs()
        .filter(col("wish").ne(GONE))
        .update(values! { wish: GONE, round: col("round") + 1, changed_at: now(), deleted_at: now() })
        .await?;
    theirs()
        .update(values! { account_id: None::<Uuid>, made_by: None::<Uuid>, title: "" })
        .await?;
    Ok(())
}

/// These names are free for others from now on, so their sites are deleted. That happens when staff took a name a year ago
/// and nobody got it back. In the transaction that forgets the names.
pub(crate) async fn names_are_free(names: &[Uuid]) -> laravel::Result<()> {
    let gone = table()
        .filter(col("site_name_id").is_in(names.to_vec()) & col("wish").ne(GONE))
        .update(values! { wish: GONE, round: col("round") + 1, changed_at: now(), deleted_at: now() })
        .await?;
    if gone > 0 {
        tracing::info!("{gone} sites are deleted, because their names are free");
    }
    Ok(())
}

/// Whether somebody has the right to a site that runs, or that was stopped after `since`: their role in its account lets
/// them change it. Whoever made it and left the account has none. The row of `people` is in the query around this one.
#[must_use]
pub(crate) fn is_used_by_people(since: Timestamp) -> Condition {
    let may: Vec<_> = (Role::ALL.into_iter())
        .filter(|role| role.may_change_names())
        .map(Role::as_str)
        .collect();
    let has_right = db::table("memberships").filter(
        col("memberships.account_id").eq(col("hosted_sites.account_id"))
            & col("memberships.person_id").eq(col("people.id"))
            & col("memberships.role").is_in(may),
    );
    let was_stopped_lately = col("hosted_sites.wish").eq(STOPPED) & col("hosted_sites.changed_at").gt(since);
    let is_used = col("hosted_sites.wish").eq(RUNS) | was_stopped_lately;
    db::exists(table().filter(is_used & db::exists(has_right)))
}

/// Everyone who may change the sites of an account. They hear what happens to them.
async fn who_may_change(account: Uuid) -> laravel::Result<Vec<Uuid>> {
    let may: Vec<_> = (Role::ALL.into_iter())
        .filter(|role| role.may_change_names())
        .map(Role::as_str)
        .collect();
    db::table("memberships")
        .use_write_connection()
        .filter(col("account_id").eq(account) & col("role").is_in(may))
        .order_by(col("person_id"))
        .pluck("person_id")
        .await
}

/// Staff have released or frozen a name. If there's a site with it, it stops, and those who may change it get an email. In
/// the transaction that decides it.
pub(crate) async fn name_taken(account: Uuid, name: Uuid) -> laravel::Result<()> {
    if uses(name).await? {
        emails::site_stopped(name, &who_may_change(account).await?).await?;
        db::after_commit(async || {
            wishes::announce();
            Ok(())
        })
        .await?;
    }
    Ok(())
}

/// The addresses of the sites of these accounts that aren't deleted, without `https://`.
pub async fn of_accounts(accounts: &[Uuid]) -> laravel::Result<Vec<String>> {
    let sites: Vec<HostedSite> = from_all()
        .filter(col("account_id").is_in(accounts.to_vec()) & col("wish").ne(GONE))
        .order_by(col("name"))
        .get()
        .await?;
    Ok(sites.iter().map(|site| without_scheme(&site.address())).collect())
}

/// The same for what goes with a person: their own account, and organizations with nobody else in them.
pub async fn go_with(person: Uuid) -> laravel::Result<Vec<String>> {
    let mut accounts: Vec<Uuid> = people::personal_account_id(person).await?.into_iter().collect();
    let they_need = organizations::that_need(person).await?;
    accounts.extend(they_need.iter().filter(|one| one.is_alone).map(|one| one.id));
    of_accounts(&accounts).await
}

fn without_scheme(address: &str) -> String {
    let (_, host) = address.split_once("://").unwrap_or(("", address));
    host.to_owned()
}

/// A person is being deleted. The sites that they made for an organization stay with it.
pub(crate) async fn person_deleted(person: Uuid) -> laravel::Result<()> {
    sign_ins::of_person(person).delete().await?;
    table()
        .filter(col("made_by").eq(person))
        .update(values! { made_by: None::<Uuid> })
        .await?;
    Ok(())
}

fn from_all() -> Builder {
    table().use_write_connection().select(COLUMNS)
}

fn table() -> Builder {
    db::table("hosted_sites")
}
