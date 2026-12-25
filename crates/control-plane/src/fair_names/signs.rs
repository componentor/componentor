//! What makes an account worth a look (record 0003, Decision 50). A sign is not proof.
//!
//! The database does the counting, and gives only the accounts that come into question. Two signs are about a time that
//! can begin at any moment, and databases count time in different ways. So for those accounts, one after the other,
//! the times are looked at here.
//!
//! Only names that an account has now count. Whoever has released them isn't keeping them from anyone.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::time::Duration;

use laravel::db::{self, Builder, col};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use super::owned_by;
use crate::audit::{ADDRESSES_FOR, Action};
use crate::people;
use crate::session::now;
use crate::site_names::by_staff::is_held;

/// An account with more names than this, or a person whose accounts have more together.
pub const MANY_NAMES: u64 = 20;

/// More names than this, reserved within [`FAST_WITHIN`].
pub const FAST_NAMES: usize = 10;
pub const FAST_WITHIN: Duration = Duration::from_hours(24);

/// At least so many accounts, made from one IP address within [`CONNECTED_WITHIN`], with more names than
/// [`CONNECTED_NAMES`] together.
pub const CONNECTED_ACCOUNTS: usize = 3;
pub const CONNECTED_WITHIN: Duration = Duration::from_hours(7 * 24);
pub const CONNECTED_NAMES: i64 = 20;

/// A name that was released and taken back at least so many times.
///
/// It's counted by the ID of the reservation. A name that was free for a moment, and that the same account reserved
/// again, has a new ID and counts from the start. To connect the two, we would have to keep names that people have
/// released, or something that shows what they were. For now that isn't worth it: anyone could have had the name in
/// between, and there's nothing to win. **Look at it again before hosting opens:** a new reservation gets 90 new days.
pub const TAKEN_BACK: i64 = 3;

/// How far back the job looks for names that were reserved fast. It runs every day, so this is more than enough.
const LOOKS_BACK: Duration = Duration::from_hours(30 * 24);

/// How many IP addresses one query is about.
const AT_ONCE: usize = 500;

/// How many connected accounts a page shows.
const MOST_CONNECTED: u64 = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Many,
    Fast,
    Connected,
    TakenBack,
}

impl Kind {
    const ALL: [Self; 4] = [Self::Many, Self::Fast, Self::Connected, Self::TakenBack];

    /// As the table `name_review_signs` has it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Many => "many",
            Self::Fast => "fast",
            Self::Connected => "connected",
            Self::TakenBack => "taken_back",
        }
    }

    #[must_use]
    pub fn from_stored(kind: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|known| known.as_str() == kind)
    }
}

/// A sign with its figures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sign {
    pub kind: Kind,
    /// Many: how many names. Fast: the most within the time. Connected: how many they have together. Taken back: how
    /// many names it happened to.
    pub names: i64,
    /// Many and connected: how many accounts have them.
    pub accounts: Option<i64>,
    /// Taken back: how often it happened to one of them, at most.
    pub times: Option<i64>,
}

impl Sign {
    const fn new(kind: Kind, names: i64) -> Self {
        Self {
            kind,
            names,
            accounts: None,
            times: None,
        }
    }
}

/// Whether there are signs, and none but a shared IP address.
#[must_use]
pub fn are_only_an_address(kinds: &[Kind]) -> bool {
    !kinds.is_empty() && kinds.iter().all(|kind| *kind == Kind::Connected)
}

/// Every account that shows a sign now, with what it shows.
pub async fn find() -> laravel::Result<BTreeMap<Uuid, Vec<Sign>>> {
    let mut found: BTreeMap<Uuid, Vec<Sign>> = BTreeMap::new();
    for (account, sign) in [many().await?, fast().await?, connected().await?, taken_back().await?].concat() {
        found.entry(account).or_default().push(sign);
    }
    Ok(found)
}

/// How many names an account has, in the way [`Kind::Many`] counts: a personal account stands for its owner, with
/// every account that they own.
pub async fn count(account: Uuid) -> laravel::Result<u64> {
    let kind: Option<String> = from("accounts").filter(col("id").eq(account)).value("kind").await?;
    let mut accounts = vec![account];
    if kind.as_deref() == Some(people::PERSONAL) {
        for person in super::members(account).await? {
            accounts.extend(owned_by(person).await?);
        }
    }
    held().filter(col("account_id").is_in(accounts)).count().await
}

async fn many() -> laravel::Result<Vec<(Uuid, Sign)>> {
    #[derive(db::FromRow)]
    struct Account {
        account_id: Uuid,
        names: i64,
    }
    #[derive(db::FromRow)]
    struct Owner {
        person_id: Uuid,
        accounts: i64,
        names: i64,
    }
    let alone: Vec<Account> = held()
        .filter(col("account_id").is_not_null())
        .group_by(["account_id"])
        .having(col("*").count().gt(MANY_NAMES))
        .select([col("account_id").into(), col("*").count().alias("names")])
        .get()
        .await?;
    let mut found: Vec<_> = alone
        .iter()
        .map(|one| {
            let accounts = Some(1);
            (
                one.account_id,
                Sign {
                    accounts,
                    ..Sign::new(Kind::Many, one.names)
                },
            )
        })
        .collect();

    let together: Vec<Owner> = held()
        .join(
            "memberships",
            col("memberships.account_id").eq(col("site_names.account_id")),
        )
        .filter(col("memberships.role").eq(people::OWNER))
        .group_by(["memberships.person_id"])
        .having(col("*").count().gt(MANY_NAMES) & col("site_names.account_id").count_distinct().gt(1))
        .select([
            col("memberships.person_id").alias("person_id"),
            col("site_names.account_id").count_distinct().alias("accounts"),
            col("*").count().alias("names"),
        ])
        .get()
        .await?;
    for owner in together {
        // One of their accounts can be on the list by itself. Then that is enough.
        let theirs = owned_by(owner.person_id).await?;
        if alone.iter().any(|one| theirs.contains(&one.account_id)) {
            continue;
        }
        if let Some(account) = people::personal_account_id(owner.person_id).await? {
            let accounts = Some(owner.accounts);
            found.push((
                account,
                Sign {
                    accounts,
                    ..Sign::new(Kind::Many, owner.names)
                },
            ));
        }
    }
    Ok(found)
}

async fn fast() -> laravel::Result<Vec<(Uuid, Sign)>> {
    let lately = || held().filter(col("reserved_at").gt(now() - LOOKS_BACK));
    let candidates: Vec<Uuid> = lately()
        .filter(col("account_id").is_not_null())
        .group_by(["account_id"])
        .having(col("*").count().gt(u64::try_from(FAST_NAMES)?))
        .pluck("account_id")
        .await?;
    let mut found = Vec::new();
    for account in candidates {
        let times: Vec<Timestamp> = lately()
            .filter(col("account_id").eq(account))
            .order_by(col("reserved_at"))
            .pluck("reserved_at")
            .await?;
        let most = within(&times, FAST_WITHIN).map(|(from, to)| to - from).max();
        if let Some(most) = most.filter(|most| *most > FAST_NAMES) {
            found.push((account, Sign::new(Kind::Fast, i64::try_from(most)?)));
        }
    }
    Ok(found)
}

async fn connected() -> laravel::Result<Vec<(Uuid, Sign)>> {
    let ways: Vec<String> = with_everything_owned(made())
        .left_join(
            "site_names",
            col("site_names.account_id").eq(col("memberships.account_id")) & is_held(),
        )
        .group_by(["audit_log.ip_address"])
        .having(
            col("accounts.id")
                .count_distinct()
                .ge(u64::try_from(CONNECTED_ACCOUNTS)?)
                & col("site_names.id")
                    .count_distinct()
                    .gt(u64::try_from(CONNECTED_NAMES)?),
        )
        .pluck("audit_log.ip_address")
        .await?;
    // One can be in more than one group, and the largest says most.
    let mut largest: BTreeMap<Uuid, Sign> = BTreeMap::new();
    for some in ways.chunks(AT_ONCE) {
        for owners in made_from(some).await?.values() {
            for (owner, sign) in owners.iter().zip(largest_groups(owners)) {
                // Those without names have nothing to look at.
                let Some(sign) = sign.filter(|_| !owner.names.is_empty()) else {
                    continue;
                };
                let before = largest.entry(owner.id).or_insert(sign);
                if before.names < sign.names {
                    *before = sign;
                }
            }
        }
    }
    Ok(largest.into_iter().collect())
}

async fn taken_back() -> laravel::Result<Vec<(Uuid, Sign)>> {
    #[derive(db::FromRow)]
    struct Name {
        account_id: Uuid,
        times: i64,
    }
    let names: Vec<Name> = from("audit_log")
        .join("site_names", col("site_names.id").eq(col("audit_log.target_id")))
        .filter(col("audit_log.action").eq(Action::SiteNameTakenBack.as_str()))
        .filter(col("site_names.account_id").is_not_null() & is_held())
        .group_by(["site_names.id", "site_names.account_id"])
        .having(col("*").count().ge(TAKEN_BACK))
        .select([
            col("site_names.account_id").alias("account_id"),
            col("*").count().alias("times"),
        ])
        .get()
        .await?;
    let mut found: BTreeMap<Uuid, Sign> = BTreeMap::new();
    for name in names {
        let sign = found.entry(name.account_id).or_insert(Sign::new(Kind::TakenBack, 0));
        sign.names += 1;
        sign.times = sign.times.max(Some(name.times));
    }
    Ok(found.into_iter().collect())
}

/// An account that was made from some IP address.
#[derive(Debug, Clone, db::FromRow)]
pub struct Made {
    pub id: Uuid,
    pub made_at: Timestamp,
    /// Of every account that its owner owns.
    pub names: i64,
}

/// The same with the names that count: a personal account stands for its owner, as in [`Kind::Many`], or people would
/// only have to give their names to an organization.
#[derive(Debug, Clone)]
struct Owner {
    id: Uuid,
    made_at: Timestamp,
    /// How many names each account of theirs has, if it has any. Two people can own the same one.
    names: Vec<(Uuid, i64)>,
}

/// The other accounts that were made from the same IP address within [`CONNECTED_WITHIN`]. Nothing says that once the
/// log has forgotten the address.
pub async fn connected_to(account: Uuid) -> laravel::Result<Vec<Made>> {
    #[derive(db::FromRow)]
    struct Way {
        ip_address: String,
        happened_at: Timestamp,
    }
    let way: Option<Way> = made()
        .filter(col("accounts.id").eq(account))
        .select(["audit_log.ip_address", "audit_log.happened_at"])
        .first()
        .await?;
    let Some(way) = way else { return Ok(Vec::new()) };
    let names = held()
        .join(
            "memberships",
            col("memberships.account_id").eq(col("site_names.account_id")),
        )
        .filter(col("memberships.person_id").eq(col("audit_log.person_id")))
        .filter(col("memberships.role").eq(people::OWNER))
        .select([col("*").count()]);
    made()
        .filter(col("audit_log.ip_address").eq(way.ip_address))
        .select([
            col("accounts.id").alias("id"),
            col("audit_log.happened_at").alias("made_at"),
            names.alias("names"),
        ])
        .filter(col("accounts.id").ne(account))
        .filter(
            col("audit_log.happened_at").gt(way.happened_at - CONNECTED_WITHIN)
                & col("audit_log.happened_at").lt(way.happened_at + CONNECTED_WITHIN),
        )
        .order_by(col("audit_log.happened_at"))
        .order_by(col("accounts.id"))
        .limit(MOST_CONNECTED)
        .get()
        .await
}

/// The accounts that were made from each of these IP addresses, in the order in which they were made. All in one
/// query, because each reads the log of [`ADDRESSES_FOR`].
async fn made_from(ips: &[String]) -> laravel::Result<BTreeMap<String, Vec<Owner>>> {
    /// One for each account that somebody owns.
    #[derive(db::FromRow)]
    struct Owned {
        ip_address: String,
        id: Uuid,
        made_at: Timestamp,
        account_id: Uuid,
        names: i64,
    }
    let names = held()
        .filter(col("site_names.account_id").eq(col("memberships.account_id")))
        .select([col("*").count()]);
    let rows: Vec<Owned> = with_everything_owned(made())
        .filter(col("audit_log.ip_address").is_in(ips.to_vec()))
        .select([
            col("audit_log.ip_address").alias("ip_address"),
            col("accounts.id").alias("id"),
            col("audit_log.happened_at").alias("made_at"),
            col("memberships.account_id").alias("account_id"),
            names.alias("names"),
        ])
        .order_by(col("audit_log.happened_at"))
        .order_by(col("accounts.id"))
        .get()
        .await?;
    let mut owners: BTreeMap<String, Vec<Owner>> = BTreeMap::new();
    for row in rows {
        let here = owners.entry(row.ip_address).or_default();
        if here.last().is_none_or(|owner| owner.id != row.id) {
            here.push(Owner {
                id: row.id,
                made_at: row.made_at,
                names: Vec::new(),
            });
        }
        if row.names > 0 {
            let owner = here.last_mut().expect("it was added just above");
            owner.names.push((row.account_id, row.names));
        }
    }
    Ok(owners)
}

/// Every account of whoever made these, also the organizations that they own.
fn with_everything_owned(made: Builder) -> Builder {
    made.join(
        "memberships",
        col("memberships.person_id").eq(col("audit_log.person_id")) & col("memberships.role").eq(people::OWNER),
    )
}

/// The accounts that are still there, with the entry about how each was made. Only while the address may be kept,
/// whether or not the clean-up has been there.
fn made() -> Builder {
    from("audit_log")
        .join("accounts", col("accounts.id").eq(col("audit_log.target_id")))
        .filter(col("audit_log.action").eq(Action::AccountCreated.as_str()))
        .filter(col("audit_log.happened_at").gt(now() - ADDRESSES_FOR))
        .filter(col("audit_log.ip_address").is_not_null())
}

/// For each of these accounts, which are in the order in which they were made from one address: the group within
/// [`CONNECTED_WITHIN`] that it's in and that has the most names, if one is a sign.
///
/// It takes one step for each account, however many there are. A mobile network can have very many at one address.
fn largest_groups(owners: &[Owner]) -> Vec<Option<Sign>> {
    let times: Vec<_> = owners.iter().map(|owner| owner.made_at).collect();
    // How many in the group own each account. Its names count once.
    let mut owned_by: HashMap<Uuid, usize> = HashMap::new();
    let (mut names, mut end) = (0, 0);
    // The groups that can still be the largest one for somebody, with the largest first. Each has where it ends.
    let mut groups: VecDeque<(usize, Sign)> = VecDeque::new();
    let mut found = Vec::with_capacity(owners.len());
    for (from, to) in within(&times, CONNECTED_WITHIN) {
        for (account, how_many) in owners[end..to].iter().flat_map(|owner| &owner.names) {
            let by = owned_by.entry(*account).or_default();
            if *by == 0 {
                names += how_many;
            }
            *by += 1;
        }
        end = to;
        if to - from >= CONNECTED_ACCOUNTS && names > CONNECTED_NAMES {
            // This one ends no earlier than those before it.
            while groups.back().is_some_and(|(_, sign)| sign.names < names) {
                groups.pop_back();
            }
            let accounts = i64::try_from(to - from).ok();
            groups.push_back((
                to,
                Sign {
                    accounts,
                    ..Sign::new(Kind::Connected, names)
                },
            ));
        }
        while groups.front().is_some_and(|(to, _)| *to <= from) {
            groups.pop_front();
        }
        found.push(groups.front().map(|(_, sign)| *sign));
        // The next group begins after this one.
        for (account, how_many) in &owners[from].names {
            let by = owned_by.get_mut(account).expect("it was in the group");
            *by -= 1;
            if *by == 0 {
                names -= how_many;
            }
        }
    }
    found
}

/// For each of these times, which are in order: from it to the first one that is `time` later or more.
fn within(times: &[Timestamp], time: Duration) -> impl Iterator<Item = (usize, usize)> {
    let mut to = 0;
    times.iter().enumerate().map(move |(from, first)| {
        while to < times.len() && times[to] < *first + time {
            to += 1;
        }
        (from, to)
    })
}

fn held() -> Builder {
    from("site_names").filter(is_held())
}

fn from(table: &str) -> Builder {
    db::table(table).use_write_connection()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::time::Duration;

    use laravel::time::Timestamp;

    use laravel::str::{Uuid, uuid7};

    use super::{
        CONNECTED_ACCOUNTS, CONNECTED_NAMES, CONNECTED_WITHIN, Kind, Owner, are_only_an_address, largest_groups, within,
    };

    #[test]
    fn a_time_ends_just_before_it_is_over() {
        let times: Vec<_> = [0, 5, 9, 10, 15, 15]
            .map(|second| Timestamp::from_second(second).unwrap())
            .to_vec();
        let found: Vec<_> = within(&times, Duration::from_secs(10)).collect();
        assert_eq!(found, [(0, 3), (1, 4), (2, 6), (3, 6), (4, 6), (5, 6)]);
        assert_eq!(within(&[], Duration::from_secs(10)).count(), 0);
    }

    /// Compared with looking at every group for every account.
    #[test]
    fn everyone_is_in_the_largest_group_around_them() {
        let mut number = 1_u64;
        let mut next = |most: u64| {
            number = number
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            i64::try_from((number >> 33) % most).unwrap()
        };
        // Some of them own the same organizations.
        let organizations: Vec<_> = (0..5).map(|names| (uuid7(), names * 3 + 1)).collect();
        let together = |owners: &[Owner]| -> i64 {
            let accounts: BTreeMap<Uuid, i64> = owners.iter().flat_map(|owner| owner.names.clone()).collect();
            accounts.values().sum()
        };
        for _ in 0..200 {
            let mut at = 0;
            let owners: Vec<_> = (0..next(40))
                .map(|_| {
                    at += next(4 * 24 * 3600);
                    let made_at = Timestamp::from_second(at).unwrap();
                    let mut names = vec![(uuid7(), next(15))];
                    names.extend(organizations.iter().filter(|_| next(4) == 0));
                    Owner {
                        id: uuid7(),
                        made_at,
                        names,
                    }
                })
                .collect();
            let times: Vec<_> = owners.iter().map(|owner| owner.made_at).collect();
            let groups: Vec<_> = within(&times, CONNECTED_WITHIN)
                .map(|(from, to)| (from, to, together(&owners[from..to])))
                .filter(|(from, to, names)| to - from >= CONNECTED_ACCOUNTS && *names > CONNECTED_NAMES)
                .collect();
            for (index, found) in largest_groups(&owners).into_iter().enumerate() {
                let around = groups.iter().filter(|(from, to, _)| (*from..*to).contains(&index));
                let most = around.clone().map(|(_, _, names)| *names).max();
                assert_eq!(found.map(|sign| sign.names), most);
                assert!(found.is_none_or(|sign| around.into_iter().any(|(from, to, names)| {
                    (sign.names, sign.accounts) == (*names, i64::try_from(to - from).ok())
                })));
            }
        }
    }

    #[test]
    fn an_address_is_the_only_sign_or_one_of_several() {
        assert!(are_only_an_address(&[Kind::Connected]));
        assert!(are_only_an_address(&[Kind::Connected, Kind::Connected]));
        assert!(!are_only_an_address(&[Kind::Connected, Kind::Fast]));
        assert!(!are_only_an_address(&[]));
    }
}
