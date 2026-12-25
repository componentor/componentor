//! What the site has heard about new versions, what was chosen, and what somebody has asked for. It's in the database, so
//! that several servers with one database agree.

use std::collections::BTreeMap;
use std::time::Duration;

use componentor_accounts::audit::{self, Action, By};
use componentor_accounts::people::TRIES;
use componentor_accounts::session::now;
use componentor_core::Error;
use componentor_core::access::roles::MANAGE_OPTIONS;
use componentor_core::access::users::Standing;
use componentor_migrations::Release;
use componentor_releases::{List, Trust};
use componentor_store_laravel::LaravelStore;
use laravel::db::{self, Builder, Connection, FromRow, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;

use super::programs::this;
use crate::changes::id;
use crate::contact::Here;

const TABLE: &str = "updates";
/// The only row.
const ONE: i32 = 1;
/// How often a site asks, and how much earlier or later it may be.
const EVERY: u64 = 6 * 60 * 60;
const SPREAD: u64 = 60 * 60;
/// The first time comes within this after the setup.
const FIRST_WITHIN: u64 = 60 * 60;
/// How much higher than the last one the number of a list from the same key may be. We make a few lists each month, so no
/// honest one jumps like this, and whoever has stolen a key can't use up all numbers at once.
const HIGHEST_JUMP: u64 = 1000;

#[derive(Debug, Clone, FromRow)]
pub(super) struct Row {
    pub asks: bool,
    pub patches: bool,
    next_at: Timestamp,
    pub heard_at: Option<Timestamp>,
    numbers: String,
    list: Option<String>,
    newest: Option<String>,
    withdrawn: Option<String>,
    patch_since: Option<Timestamp>,
    patch_for: Option<String>,
    behind: Option<String>,
    pub asked: Option<Uuid>,
    wanted: Option<String>,
    pub copy_exists: bool,
}

impl Row {
    /// The list, if it's still signed with a key that counts.
    pub fn list(&self, trust: &Trust) -> Option<List> {
        trust.open(self.list.as_deref()?).ok()
    }

    /// The highest number of a list from each key.
    fn numbers(&self) -> BTreeMap<String, u64> {
        // Nobody but this writes it. If it can't be read, the signature still counts.
        serde_json::from_str(&self.numbers).unwrap_or_default()
    }

    /// Since when a patch for this version could have been installed.
    pub fn patch_since(&self) -> Option<Timestamp> {
        since(self.patch_since, self.patch_for.as_deref())
    }

    /// A version that is out, although the list doesn't say so.
    pub fn behind(&self) -> Option<Release> {
        ahead(self.behind.as_deref())
    }

    /// What a person has asked for last.
    pub fn wanted(&self) -> Option<Release> {
        self.wanted.as_deref()?.parse().ok()
    }
}

/// What was written down for another version, or by a clock that was wrong, says nothing.
fn since(since: Option<Timestamp>, version: Option<&str>) -> Option<Timestamp> {
    since.filter(|since| *since <= now() && version == Some(this().to_string().as_str()))
}

/// A version, if it's newer than this one.
fn ahead(version: Option<&str>) -> Option<Release> {
    version?.parse().ok().filter(|version| *version > this())
}

/// One of the two switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Switch {
    /// Whether the site asks for new versions at all.
    Asks,
    /// Whether patches install themselves.
    Patches,
}

fn row() -> Builder {
    db::table(TABLE).filter(col("id").eq(ONE))
}

pub(super) async fn read() -> laravel::Result<Option<Row>> {
    row().use_write_connection().first().await
}

fn in_a_while(least: u64, most: u64) -> laravel::Result<Timestamp> {
    let mut random = [0; 8];
    getrandom::fill(&mut random).map_err(std::io::Error::from)?;
    let wait = least + u64::from_ne_bytes(random) % (most - least);
    Ok(now() + Duration::from_secs(wait))
}

/// The row that a site has before anybody chose something.
async fn begin() -> laravel::Result<()> {
    let first = values! {
        id: ONE, asks: true, patches: true, next_at: in_a_while(0, FIRST_WITHIN)?, numbers: "{}", copy_exists: false,
    };
    db::table(TABLE).insert_or_ignore(first).await?;
    Ok(())
}

/// Whether it's time to ask. Of several servers with one database, only one is told so.
///
/// # Errors
///
/// Fails when the database can't be read or written.
pub async fn take_turn() -> laravel::Result<bool> {
    let Some(row) = read().await? else {
        begin().await?;
        return Ok(false);
    };
    // Further ahead than any turn is a clock that was wrong.
    let latest = now() + Duration::from_secs(EVERY + SPREAD);
    if !row.asks || (row.next_at > now() && row.next_at <= latest) {
        return Ok(false);
    }
    let taken = self::row()
        .filter(col("asks").eq(true) & col("next_at").eq(row.next_at))
        .update(values! { next_at: in_a_while(EVERY - SPREAD, EVERY + SPREAD)? })
        .await?;
    Ok(taken == 1)
}

/// What came of a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    Yes,
    /// Its number is lower than that of a list this site has had, or it's from a key that a later one has replaced.
    Old,
    /// Its number is much higher than that of the last one.
    TooHigh,
}

/// Remember a list whose signatures are right, unless it's older than the one that is there.
///
/// Each key has numbers of its own. So whoever steals one can use up the numbers of that key only, and lists of the next
/// key are heard as before. From then on, those of the stolen one aren't, even by a program that still knows it.
pub(super) async fn hear(envelope: &str, list: &List, trust: &Trust) -> laravel::Result<Heard> {
    begin().await?;
    let names = trust.names();
    let place = |key: &str| names.iter().position(|name| *name == key);
    let newest = list.newest().map(|release| release.version.to_string());
    let withdrawn: Vec<_> = list
        .releases
        .iter()
        .filter(|release| release.withdrawn.is_some())
        .map(|release| release.version.to_string())
        .collect();
    loop {
        let Some(row) = read().await? else {
            return Ok(Heard::Old);
        };
        let mut numbers = row.numbers();
        // What a key has said that no longer counts doesn't count either.
        numbers.retain(|key, _| place(key).is_some());
        if numbers.keys().any(|key| place(key) > place(&list.key)) {
            return Ok(Heard::Old);
        }
        if let Some(last) = numbers.get(&list.key) {
            if list.number < *last {
                return Ok(Heard::Old);
            }
            if list.number - last > HIGHEST_JUMP {
                return Ok(Heard::TooHigh);
            }
        }
        numbers.insert(list.key.clone(), list.number);
        // Another server may hear at the same time. Then this looks again.
        let heard = self::row()
            .filter(col("numbers").eq(row.numbers.clone()))
            .update(values! {
                heard_at: now(), numbers: serde_json::to_string(&numbers)?, list: envelope.to_owned(),
                newest: newest.clone(), withdrawn: withdrawn.join(" "),
            })
            .await?;
        // MySQL counts only rows that became different, and this one is the same when two servers hear at once.
        let row = read().await?;
        let is_there = row.is_some_and(|row| row.numbers() == numbers && row.list.as_deref() == Some(envelope));
        if heard == 1 || is_there {
            return Ok(Heard::Yes);
        }
    }
}

/// Write down whether componentor.com knew a newer version before the list was asked for, and the list still doesn't have
/// it. Somebody in between may be holding back the lists.
pub(super) async fn compare(known: Option<Release>, trust: &Trust) -> laravel::Result<()> {
    let Some(row) = read().await? else { return Ok(()) };
    let list = row.list(trust);
    let has_it = |version: Release| {
        let first = list.as_ref().and_then(|list| list.releases.first());
        first.is_some_and(|first| first.version >= version)
    };
    let behind = known.filter(|version| !has_it(*version));
    let behind = behind.map(|version| version.to_string());
    if behind != row.behind {
        self::row().update(values! { behind: behind }).await?;
    }
    Ok(())
}

/// There is a patch for this version. Returns since when.
pub(super) async fn there_is_a_patch(row: &Row) -> laravel::Result<Timestamp> {
    if let Some(since) = row.patch_since() {
        return Ok(since);
    }
    let since = now();
    self::row()
        .update(values! { patch_since: since, patch_for: this().to_string() })
        .await?;
    Ok(since)
}

/// What every page of the dashboard asks for, without the list, which is long.
#[derive(Debug, FromRow)]
pub(super) struct Short {
    pub patches: bool,
    newest: Option<String>,
    withdrawn: Option<String>,
    patch_since: Option<Timestamp>,
    patch_for: Option<String>,
    behind: Option<String>,
}

impl Short {
    pub fn newest(&self) -> Option<Release> {
        ahead(self.newest.as_deref())
    }

    pub fn behind(&self) -> Option<Release> {
        ahead(self.behind.as_deref())
    }

    /// Whether nobody should use the version that runs.
    pub fn is_withdrawn(&self) -> bool {
        let this = this().to_string();
        self.withdrawn
            .as_deref()
            .unwrap_or_default()
            .split(' ')
            .any(|version| version == this)
    }

    pub fn patch_since(&self) -> Option<Timestamp> {
        since(self.patch_since, self.patch_for.as_deref())
    }
}

/// Nothing when the site doesn't ask.
pub(super) async fn short() -> laravel::Result<Option<Short>> {
    row()
        .filter(col("asks").eq(true))
        .select(["patches", "newest", "withdrawn", "patch_since", "patch_for", "behind"])
        .first()
        .await
}

async fn may_change(by: By) -> laravel::Result<()> {
    let standing = Standing::of(&LaravelStore::new(), id(by.person)).await?;
    if standing.has(MANAGE_OPTIONS) {
        return Ok(());
    }
    Err(Error::NotAllowed("this takes the right to change the site's settings".into()).into())
}

/// Turn a switch on or off.
///
/// # Errors
///
/// Fails with [`Error::NotAllowed`] for someone who may not change the site's settings.
pub async fn choose(by: By, switch: Switch, on: bool) -> laravel::Result<()> {
    db::transaction_with_attempts(TRIES, async |_| {
        may_change(by).await?;
        begin().await?;
        let (name, action) = match (switch, on) {
            (Switch::Asks, true) => ("asks", Action::UpdateChecksOn),
            (Switch::Asks, false) => ("asks", Action::UpdateChecksOff),
            (Switch::Patches, true) => ("patches", Action::PatchesOn),
            (Switch::Patches, false) => ("patches", Action::PatchesOff),
        };
        let changed = row()
            .filter(col(name).ne(on))
            .update(values! { patch_since: None::<Timestamp> }.set(name, on))
            .await?;
        if changed == 0 {
            return Ok(());
        }
        audit::record(by, action, None, None).await
    })
    .await
}

/// Write down what somebody wants, for every server of the site. Without a person, it's someone with access to the
/// server. Returns the number of the request.
///
/// # Errors
///
/// Fails with [`Error::NotAllowed`] for someone who may not change the site's settings.
pub(super) async fn want(by: Option<By>, version: Release, copy_exists: bool) -> laravel::Result<Uuid> {
    let asked = uuid7();
    db::transaction_with_attempts(TRIES, async |_| {
        if let Some(by) = by {
            may_change(by).await?;
        }
        begin().await?;
        row()
            .update(values! { asked: asked, wanted: version.to_string(), copy_exists: copy_exists })
            .await?;
        let action = if version < this() {
            Action::GoingBackStarted
        } else {
            Action::UpdateStarted
        };
        let version = version.to_string();
        match by {
            Some(by) => audit::record(by, action, None, Some(&version)).await,
            None => audit::record_by_app_with(Uuid::nil(), action, &version).await,
        }
    })
    .await?;
    Ok(asked)
}

/// When somebody last changed something on the site.
pub(super) async fn last_change() -> laravel::Result<Option<Timestamp>> {
    db::table("changes")
        .use_write_connection()
        .order_by(col("seq").desc())
        .value("created_at")
        .await
}

/// Give a restored database what belongs to its place: what was chosen there, and what it has heard. A backup may be
/// from before somebody turned something off, or have an old list.
///
/// # Errors
///
/// Fails when the restored database can't be written.
pub async fn keep_to_place(restored: &Connection, here: Here<'_>) -> laravel::Result<()> {
    let table = || restored.table(TABLE);
    let old = match here {
        Here::Site(db) => row_of(db).await.unwrap_or_else(|error| {
            tracing::debug!(%error, "the site that is replaced doesn't say what was chosen about updates");
            None
        }),
        Here::Nothing | Here::Unreadable => None,
    };
    match old {
        Some(old) => {
            table().delete().await?;
            table()
                .insert(values! {
                    id: ONE, asks: old.asks, patches: old.patches, next_at: old.next_at, heard_at: old.heard_at,
                    numbers: old.numbers, list: old.list, newest: old.newest, withdrawn: old.withdrawn,
                    behind: old.behind, copy_exists: false,
                })
                .await?;
        }
        // The choices stay. What somebody asked for was for another place.
        None => {
            table()
                .update(values! { asked: None::<Uuid>, wanted: None::<String>, copy_exists: false })
                .await?;
        }
    }
    Ok(())
}

async fn row_of(db: &Connection) -> laravel::Result<Option<Row>> {
    if !db.schema().has_table(TABLE).await? {
        return Ok(None);
    }
    db.table(TABLE).first().await
}
