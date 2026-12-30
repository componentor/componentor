//! What people made in the database of a site, to compare it with that of another one (record 0010, decision 19).
//!
//! **All tables are compared that a changeset writes to,** which are those of every [`Kind`]. Each row has a version, and
//! the history says how it got there. The tables that aren't compared are in [`LEFT_OUT`], with the reason. A test fails
//! for a table that is in neither.
//!
//! **What "missing" means:** what was edited later is no loss, as long as the site went on from what is in the earlier
//! one. The history tells, because every change in it has a random ID:
//!
//! | The earlier one has a row, and the site has | It's |
//! |---|---|
//! | the same version with the same values | there |
//! | a later version, and both the change that made it and the one that made the earlier one are in its history | there |
//! | an earlier version, or the same with other values | missing |
//! | a later version, and that change isn't in its history, as after going back to an old backup | missing |
//! | no such row | missing, also when it was deleted on purpose |
//!
//! Most of what belongs to something else is a row too, such as the category of an entry, or a working copy that was
//! published. It comes and goes with ordinary editing, so it's only missing when the site's history doesn't have both
//! the change that made it and the one that deleted it. And each change that only the earlier one has is missing too.
//!
//! Passkeys, passwords and authentication apps are compared too ([`PROOFS`]): whoever lost one could no longer sign in with it.
//!
//! *What it can't see:* a row that somebody changed in the database without a new version, once people have edited it again.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hash, Hasher as _};

use componentor_core::{Kind, Operation};
use componentor_migrations::{Migrator, Release, is_aside};
use futures_util::TryStreamExt as _;
use laravel::db::{AssertSqlSafe, Connection, Row as Found};
use laravel::str::Uuid;
use sha2::{Digest as _, Sha256};

use super::stored::has;
use crate::migrations::SITE;

/// The tables that aren't compared, and why nobody would miss what only an earlier one has in them.
pub const LEFT_OUT: [(&str, &str); 37] = [
    ("sessions", LOGIN),
    ("links", LOGIN),
    ("connections", LOGIN),
    ("connection_tokens", LOGIN),
    ("connected_clients", LOGIN),
    (
        "recovery_codes",
        "used up one by one, and made again by whoever needs new ones",
    ),
    (
        "people",
        "when somebody was here last, and the language and colors of the dashboard, which are chosen again",
    ),
    (
        "audit_log",
        "the Event log says what happened on that site, and a restore doesn't bring it back either",
    ),
    ("refusals", "what AI tools weren't allowed to do. Nothing came of it"),
    ("amounts", COUNTER),
    ("rate_limits", COUNTER),
    (
        "unused_files",
        "files that wait to be deleted. The pictures themselves are compared",
    ),
    (
        "saves",
        "which save of a window was the last. What it saved is compared",
    ),
    (
        "old_addresses",
        "where entries were before. The entries are compared, with the addresses that they have",
    ),
    ("contact", "about the place where a site runs, and not about the site"),
    ("updates", "about the place where a site runs, and not about the site"),
    ("installed_packages", PLUGINS),
    ("package_versions", PLUGINS),
    ("package_parts", PLUGINS),
    ("package_keys", PLUGINS),
    ("package_sets", PLUGINS),
    ("package_copies", PLUGINS),
    ("package_places", PLUGINS),
    ("package_late", PLUGINS),
    ("package_tables", PLUGINS),
    ("package_given", "what plugins gave their elements. It's made again"),
    ("package_stamps", COUNTER),
    (
        "package_settings",
        "what was typed for plugins. Their secrets only work with the key of the site, and both are typed again",
    ),
    (
        "outgoing_emails",
        "emails that wait to be sent. One from an earlier time would come twice, or too late",
    ),
    ("setup", "that somebody set the site up. Then it has a person too"),
    (
        "change_log_head",
        "the number of the last change, which is in the history",
    ),
    ("migrations", PROGRAM),
    ("migration_steps", PROGRAM),
    ("changes", HISTORY),
    ("revisions", HISTORY),
    ("changes_for_later", LATER),
    ("revisions_for_later", LATER),
];
const LOGIN: &str = "what lets somebody or something in. A restore ends all of it anyway";
const PLUGINS: &str = "programs that can be installed again. What they have kept is compared";
const COUNTER: &str = "a counter that is only needed for a while";
const PROGRAM: &str = "written by the program, about its own tables";
const HISTORY: &str = "compared as the history, with its texts";
const LATER: &str = "history that a version waits with that doesn't know what it's about";

/// What people have set up to prove who they are, by the column that never changes with use. They have no versions and no
/// history, so each that isn't in both is missing. That a passkey was used, or got another name, is no loss.
pub const PROOFS: [(&str, &str); 3] = [
    ("passkeys", "credential_hash"),
    ("second_steps", "app_secret"),
    ("passwords", "id"),
];

/// The tables that plugins have of their own begin like this. Nobody here knows what is in them, and they have no history. So
/// each row that isn't in both is missing, also one that the plugin has deleted since.
const OF_PLUGINS: &str = "plugin_";

/// What people would miss even when it was deleted on purpose. Everything else belongs to one of these.
const OF_ITS_OWN: [Kind; 12] = [
    Kind::User,
    Kind::Post,
    Kind::Media,
    Kind::Menu,
    Kind::IconSet,
    Kind::Icon,
    Kind::Term,
    Kind::Language,
    Kind::Role,
    Kind::PostType,
    Kind::Taxonomy,
    Kind::FieldGroup,
];

/// What one and several are called.
const fn names(kind: Kind) -> (&'static str, &'static str) {
    match kind {
        Kind::Option => ("setting", "settings"),
        Kind::User => ("person", "people"),
        Kind::UserIdentity => ("other account of a person", "other accounts of people"),
        Kind::Role => ("role", "roles"),
        Kind::RoleCapability => ("right of a role", "rights of roles"),
        Kind::UserRole => ("role that a person has", "roles that people have"),
        Kind::PostType => ("type of entry", "types of entries"),
        Kind::Post => ("entry", "entries"),
        Kind::Draft => ("working copy of an entry", "working copies of entries"),
        Kind::Kept => ("answer to changes of AI tools", "answers to changes of AI tools"),
        Kind::Language => ("language", "languages"),
        Kind::TextTranslation => ("translated text", "translated texts"),
        Kind::Translation => ("note about a translation", "notes about translations"),
        Kind::Taxonomy => ("kind of category", "kinds of categories"),
        Kind::Term => ("category or tag", "categories and tags"),
        Kind::TermRelationship => ("category or tag of an entry", "categories and tags of entries"),
        Kind::FieldGroup => ("group of fields", "groups of fields"),
        Kind::Relation => ("connection between entries", "connections between entries"),
        Kind::Media => ("picture", "pictures"),
        Kind::MediaFile => ("earlier file of a picture", "earlier files of pictures"),
        Kind::Menu => ("menu", "menus"),
        Kind::MenuLocation => ("choice of a menu for a place", "choices of menus for places"),
        Kind::IconSet => ("icon set", "icon sets"),
        Kind::Icon => ("icon", "icons"),
        _ => ("other thing", "other things"),
    }
}

const KINDS: usize = Kind::ALL.len();

fn number_of(kind: Kind) -> usize {
    Kind::ALL.iter().position(|one| *one == kind).expect("it's one of all")
}

/// How a column is read, where `restore` changes it without a new version (`stored::wait_again`). Nothing for one that
/// isn't compared at all.
fn compared<'a>(table: &str, column: &'a str) -> Option<&'a str> {
    match (table, column) {
        (_, "id" | "version") | ("media_files", "created_at") => None,
        ("media", "trashed_at") => Some("trashed_at IS NULL"),
        _ => Some(column),
    }
}

/// Everything that people made in one database.
#[derive(Debug, Default)]
pub struct Content {
    tables: [Table; KINDS],
    /// The last change of each thing, with the number of its kind.
    last: HashMap<(usize, Uuid), Last>,
    changes: Chain,
    /// The versions that the history kept, without those of working copies: a later one of the same sitting takes
    /// their place.
    revisions: Chain,
    /// Those of working copies, by their IDs.
    drafts: HashMap<Uuid, DraftRevision>,
    /// The number of the last one of each.
    last_draft: HashMap<Uuid, i64>,
    /// Each of [`PROOFS`], with the person it's for.
    proofs: HashSet<u64>,
    /// Each row of [`OF_PLUGINS`], by its table and ID.
    of_plugins: HashSet<u64>,
}

#[derive(Debug, Default)]
struct Table {
    /// An older version of the program had fewer columns.
    columns: Vec<String>,
    rows: HashMap<Uuid, Row>,
    /// What is in each column of each row, as a number that is another one for another value.
    values: Vec<u64>,
}

#[derive(Debug, Clone, Copy)]
struct Row {
    version: i64,
    /// Where its values begin.
    values: usize,
}

/// The last change of something.
#[derive(Debug, Clone, Copy)]
struct Last {
    /// Which one it is in the history.
    place: usize,
    revision: i64,
    is_delete: bool,
}

#[derive(Debug, Clone, Copy)]
struct DraftRevision {
    draft: Uuid,
    number: i64,
    snapshot: u64,
}

/// A list that only ever gets longer, as a number for each length. Two are the same up to a length when they have the
/// same number for it.
#[derive(Debug, Default)]
struct Chain(Vec<u64>);

impl Chain {
    fn add(&mut self, one: impl Hash) {
        self.0.push(number(&(self.0.last(), one)));
    }

    /// How many are the same in both, from the beginning.
    fn shared(&self, other: &Self) -> usize {
        self.0
            .iter()
            .zip(&other.0)
            .take_while(|(this, that)| this == that)
            .count()
    }
}

fn number(value: &impl Hash) -> u64 {
    // Always the same for the same value, but only in this program.
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

/// How much of what is missing.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Differences {
    gone: [usize; KINDS],
    other: [usize; KINDS],
    /// Changes in the history.
    pub history: usize,
    /// Of [`PROOFS`].
    pub proofs: usize,
    /// Of [`OF_PLUGINS`].
    pub of_plugins: usize,
}

type Named = (usize, (&'static str, &'static str));

impl Differences {
    /// What isn't there at all.
    pub fn gone(&self) -> impl Iterator<Item = Named> {
        named(self.gone).chain([
            (self.proofs, ("way to sign in", "ways to sign in")),
            (self.of_plugins, ("row of a plugin", "rows of plugins")),
        ])
    }

    /// What is there, but not as the earlier one has it.
    pub fn other(&self) -> impl Iterator<Item = Named> {
        named(self.other)
    }
}

/// First what people care about most.
fn named(numbers: [usize; KINDS]) -> impl Iterator<Item = Named> {
    let others = Kind::ALL.into_iter().filter(|kind| !OF_ITS_OWN.contains(kind));
    let all = OF_ITS_OWN.into_iter().chain(others);
    all.map(move |kind| (numbers[number_of(kind)], names(kind)))
}

impl Content {
    /// Read all of it. Only for SQLite.
    pub async fn of(db: &Connection) -> laravel::Result<Self> {
        let mut content = Self::default();
        content.read_history(db).await?;
        for (table, column) in PROOFS {
            content.read_proofs(db, table, column).await?;
        }
        for table in tables(db).await?.iter().filter(|table| table.starts_with(OF_PLUGINS)) {
            each(db, table, "CAST(id AS BLOB) AS c0", |row| {
                let [id] = blobs(row)?;
                content.of_plugins.insert(number(&(table, id)));
                Ok(())
            })
            .await?;
        }
        for (table, kind) in content.tables.iter_mut().zip(Kind::ALL) {
            table.read(db, kind.table()).await?;
        }
        Ok(content)
    }

    /// The same of an earlier backup or site. Fails when it can have something that this version doesn't know.
    pub async fn of_earlier(db: &Connection) -> laravel::Result<Self> {
        let program: Release = env!("CARGO_PKG_VERSION").parse()?;
        if let Some(release) = Migrator::new(db.clone(), &SITE).release().await?
            && release > program
        {
            return Err(laravel::Error::msg(format!(
                "it's from version {release}, and this is version {program}"
            )));
        }
        let tables = tables(db).await?;
        // What an upgrade set aside is data that the version after it had no use for.
        for table in tables.iter().filter(|table| !is_known(table) && !is_aside(table)) {
            let any = format!("SELECT EXISTS (SELECT 1 FROM {})", quoted(table));
            if db.query(AssertSqlSafe(any)).scalar::<i64>().await? == Some(1) {
                return Err(laravel::Error::msg(format!(
                    "it has a table that this version doesn't know: {}",
                    table.escape_debug()
                )));
            }
        }
        Self::of(db).await
    }

    async fn read_proofs(&mut self, db: &Connection, table: &str, column: &str) -> laravel::Result<()> {
        // An app came later than the table it's in.
        if !columns_of(db, table).await?.iter().any(|name| name == column) {
            return Ok(());
        }
        let what = format!("CAST(person_id AS BLOB) AS c0, CAST({column} AS BLOB) AS c1");
        each(db, table, &what, |row| {
            let [person, proof] = blobs(row)?;
            if !proof.is_empty() {
                self.proofs.insert(number(&(table, person, proof)));
            }
            Ok(())
        })
        .await
    }

    async fn read_history(&mut self, db: &Connection) -> laravel::Result<()> {
        // Raw, because SQLite takes anything for an ID or a number. Something strange must not be a reason to have no
        // backup.
        let changes = "CAST(id AS BLOB) AS c0, CAST(hlc AS BLOB) AS c1, CAST(entity_id AS BLOB) AS c2, \
                       CAST(entity_kind AS BLOB) AS c3, CAST(operation AS BLOB) AS c4, CAST(fields AS BLOB) AS c5, \
                       CAST(revision AS INTEGER) AS revision";
        let kinds: HashMap<&[u8], usize> = Kind::ALL
            .iter()
            .map(|kind| (kind.as_str().as_bytes(), number_of(*kind)))
            .collect();
        each(db, "changes", changes, |row| {
            let [id, hlc, entity, kind, operation, fields] = blobs(row)?;
            let revision = row.try_get::<Option<i64>>("revision")?.unwrap_or(0);
            self.changes
                .add((id, hlc, &entity, &kind, &operation, fields, revision));
            if let Some(kind) = kinds.get(kind.as_slice()) {
                let last = Last {
                    place: self.changes.0.len() - 1,
                    revision,
                    is_delete: operation == Operation::Delete.as_str().as_bytes(),
                };
                self.last.insert((*kind, id_of(&entity)), last);
            }
            Ok(())
        })
        .await?;
        let revisions = "CAST(id AS BLOB) AS c0, CAST(hlc AS BLOB) AS c1, CAST(entity_id AS BLOB) AS c2, \
                         CAST(entity_kind AS BLOB) AS c3, CAST(snapshot AS BLOB) AS c4, \
                         CAST(number AS INTEGER) AS number";
        each(db, "revisions", revisions, |row| {
            let [id, hlc, entity, kind, snapshot] = blobs(row)?;
            let number = row.try_get::<Option<i64>>("number")?.unwrap_or(0);
            if kind == Kind::Draft.as_str().as_bytes() {
                let draft = id_of(&entity);
                let one = DraftRevision {
                    draft,
                    number,
                    snapshot: self::number(&snapshot),
                };
                self.drafts.insert(id_of(&id), one);
                let last = self.last_draft.entry(draft).or_insert(number);
                *last = number.max(*last);
            } else {
                self.revisions.add((id, hlc, entity, kind, snapshot, number));
            }
            Ok(())
        })
        .await
    }

    fn table(&self, kind: Kind) -> &Table {
        &self.tables[number_of(kind)]
    }

    pub fn has_any(&self, kind: Kind) -> bool {
        !self.table(kind).rows.is_empty()
    }

    /// Whether at least one is in both. IDs are random, so two sites never have the same ones.
    pub fn shares(&self, other: &Self, kind: Kind) -> bool {
        let theirs = &other.table(kind).rows;
        self.table(kind).rows.keys().any(|id| theirs.contains_key(id))
    }

    fn is_known(&self, kind: usize, id: Uuid, row: &Row) -> bool {
        let last = self.last.get(&(kind, id));
        last.is_some_and(|last| !last.is_delete && last.revision == row.version)
    }

    /// The versions of working copies that are missing or are others here. Saving again in one sitting takes the place
    /// of the version before, so one that a later one came after may be gone.
    fn lacks_drafts(&self, earlier: &Self) -> usize {
        let is_missing = |(id, theirs): &(&Uuid, &DraftRevision)| match self.drafts.get(id) {
            Some(ours) => ours.snapshot != theirs.snapshot,
            None => self
                .last_draft
                .get(&theirs.draft)
                .is_none_or(|last| *last <= theirs.number),
        };
        earlier.drafts.iter().filter(is_missing).count()
    }

    /// What `earlier` has and this one doesn't, as the table at the top says.
    pub fn lacks(&self, earlier: &Self) -> Differences {
        let shared = self.changes.shared(&earlier.changes);
        let revisions = self.revisions.shared(&earlier.revisions);
        let mut missing = Differences {
            proofs: earlier.proofs.difference(&self.proofs).count(),
            of_plugins: earlier.of_plugins.difference(&self.of_plugins).count(),
            history: (earlier.changes.0.len() - shared)
                .max(earlier.revisions.0.len() - revisions)
                .max(self.lacks_drafts(earlier)),
            ..Differences::default()
        };
        for (number, kind) in Kind::ALL.into_iter().enumerate() {
            let (this, that) = (&self.tables[number], &earlier.tables[number]);
            let columns = that.columns_in(this);
            for (id, theirs) in &that.rows {
                let last = earlier.last.get(&(number, *id));
                // One that a migration made has no change of its own.
                let went_on = last.map_or(theirs.version == 1, |last| {
                    last.revision == theirs.version && last.place < shared
                });
                match this.rows.get(id) {
                    None => {
                        let was_deleted = || self.last.get(&(number, *id)).is_some_and(|last| last.is_delete);
                        if OF_ITS_OWN.contains(&kind) || !went_on || !was_deleted() {
                            missing.gone[number] += 1;
                        }
                    }
                    // Whatever made the later version is in the history, or it's no version that people made.
                    Some(ours) if ours.version > theirs.version && went_on && self.is_known(number, *id, ours) => {}
                    Some(ours) if ours.version == theirs.version => {
                        let is_same = |(of_theirs, of_ours): &(usize, usize)| {
                            that.values[theirs.values + of_theirs] == this.values[ours.values + of_ours]
                        };
                        missing.other[number] += usize::from(!columns.iter().all(is_same));
                    }
                    Some(_) => missing.other[number] += 1,
                }
            }
        }
        missing
    }
}

async fn tables(db: &Connection) -> laravel::Result<Vec<String>> {
    db.query("SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\'")
        .select_as()
        .await
}

/// Whether what is in a table is compared, or is known to be nothing that people would miss.
fn is_known(table: &str) -> bool {
    Kind::ALL.iter().any(|kind| kind.table() == table)
        || PROOFS.iter().any(|(proof, _)| *proof == table)
        || LEFT_OUT.iter().any(|(left_out, _)| *left_out == table)
        || table.starts_with(OF_PLUGINS)
}

impl Table {
    async fn read(&mut self, db: &Connection, table: &str) -> laravel::Result<()> {
        let all = columns_of(db, table).await?;
        let mut what = "CAST(id AS BLOB) AS c0, CAST(version AS INTEGER) AS version".to_owned();
        for column in all {
            let Some(value) = compared(table, &column) else {
                continue;
            };
            let value = if value == column {
                quoted(value)
            } else {
                value.to_owned()
            };
            self.columns.push(column);
            write!(what, ", CAST({value} AS BLOB) AS c{}", self.columns.len())?;
        }
        each(db, table, &what, |row| {
            let [id] = blobs(row)?;
            let there = Row {
                version: row.try_get::<Option<i64>>("version")?.unwrap_or(0),
                values: self.values.len(),
            };
            for index in 1..=self.columns.len() {
                let value: Option<Vec<u8>> = row.try_get(format!("c{index}").as_str())?;
                self.values.push(number(&value));
            }
            self.rows.insert(id_of(&id), there);
            Ok(())
        })
        .await
    }

    /// Where each column that both have is in this one, and in the other.
    fn columns_in(&self, other: &Self) -> Vec<(usize, usize)> {
        let find = |name: &String| other.columns.iter().position(|theirs| theirs == name);
        let ours = self.columns.iter().enumerate();
        ours.filter_map(|(index, name)| Some((index, find(name)?))).collect()
    }
}

/// The names of a table's columns. None without the table.
async fn columns_of(db: &Connection, table: &str) -> laravel::Result<Vec<String>> {
    let columns = format!("SELECT name FROM pragma_table_info('{table}')");
    db.query(AssertSqlSafe(columns)).select_as().await
}

/// Read `what` of all rows of a table in the order in which they were written. None without the table.
async fn each(
    db: &Connection,
    table: &str,
    what: &str,
    mut take: impl FnMut(&Found) -> laravel::Result<()> + Send,
) -> laravel::Result<()> {
    if !has(db, table).await? {
        return Ok(());
    }
    // One after another, because the texts in a few hundred rows can be more than fits into the memory.
    let query = format!("SELECT {what} FROM {table} ORDER BY rowid");
    let mut rows = db.query(AssertSqlSafe(query)).cursor();
    while let Some(row) = rows.try_next().await? {
        take(&row)?;
    }
    Ok(())
}

/// The first columns of a row, whatever is in them.
fn blobs<const COUNT: usize>(row: &Found) -> laravel::Result<[Vec<u8>; COUNT]> {
    let mut all = [const { Vec::new() }; COUNT];
    for (index, value) in all.iter_mut().enumerate() {
        *value = row
            .try_get::<Option<Vec<u8>>>(format!("c{index}").as_str())?
            .unwrap_or_default();
    }
    Ok(all)
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// The ID that is written in these bytes, or for anything else a number that nothing else has.
fn id_of(bytes: &[u8]) -> Uuid {
    Uuid::try_parse_ascii(bytes).unwrap_or_else(|_| {
        let hash = Sha256::digest(bytes);
        Uuid::from_bytes(*hash.first_chunk().expect("32 bytes have 16"))
    })
}

#[cfg(test)]
impl Content {
    /// Something in this version, made by no change.
    pub fn add(&mut self, kind: Kind, id: u128, version: i64, values: &[&str]) {
        let table = &mut self.tables[number_of(kind)];
        table.columns = (0..values.len()).map(|number| number.to_string()).collect();
        let row = Row {
            version,
            values: table.values.len(),
        };
        table.values.extend(values.iter().map(number));
        table.rows.insert(Uuid::from_u128(id), row);
    }

    /// A change that made this version of something. `hlc` tells it from others.
    pub fn change(&mut self, kind: Kind, id: u128, revision: i64, hlc: &str, is_delete: bool) {
        self.changes.add((id, revision, hlc));
        let last = Last {
            place: self.changes.0.len() - 1,
            revision,
            is_delete,
        };
        self.last.insert((number_of(kind), Uuid::from_u128(id)), last);
    }
}

#[cfg(test)]
mod tests {
    use componentor_core::Kind;

    use super::{Content, OF_ITS_OWN};

    /// Something that was made and then changed, as far as `to`, and perhaps deleted. Changes of `later` and after it
    /// are others than elsewhere.
    fn made(kind: Kind, to: i64, is_deleted: bool, later: i64) -> Content {
        let mut content = Content::default();
        let hlc = |version: i64| if version >= later { "elsewhere" } else { "here" };
        for version in 1..=to {
            content.add(kind, 1, version, &[&format!("{version} {}", hlc(version))]);
            content.change(kind, 1, version, hlc(version), false);
        }
        if is_deleted {
            content.tables.iter_mut().for_each(|table| table.rows.clear());
            content.change(kind, 1, to + 1, hlc(to + 1), true);
        }
        content
    }

    #[test]
    fn a_later_version_is_only_one_when_the_site_went_on_from_the_earlier_one() {
        const NEVER: i64 = 99;
        for kind in Kind::ALL {
            let version = |to| made(kind, to, false, NEVER);
            let elsewhere = |to, later| made(kind, to, false, later);
            for (site, earlier, gone, other, history) in [
                (version(3), version(3), 0, 0, 0),
                (version(3), version(1), 0, 0, 0),
                (version(3), version(2), 0, 0, 0),
                // It went back to an old backup, and perhaps on from there.
                (version(1), version(3), 0, 1, 2),
                (elsewhere(2, 2), version(2), 0, 1, 1),
                (elsewhere(3, 2), version(2), 0, 1, 1),
                (elsewhere(3, 2), version(1), 0, 0, 0),
                (made(kind, 1, true, 2), version(2), 1, 0, 1),
            ] {
                let missing = site.lacks(&earlier);
                let of = |all: &[usize]| all.iter().sum::<usize>();
                let found = (of(&missing.gone), of(&missing.other), missing.history);
                assert_eq!(found, (gone, other, history), "{kind}: {site:?} {earlier:?}");
            }
            // Deleting is a part of ordinary editing, but not for what people would look for.
            let deleted = made(kind, 2, true, NEVER).lacks(&version(2));
            assert_eq!(
                deleted.gone.iter().sum::<usize>(),
                usize::from(OF_ITS_OWN.contains(&kind)),
                "{kind}"
            );
            // A row that is gone without a change was lost.
            let mut lost = version(2);
            lost.tables.iter_mut().for_each(|table| table.rows.clear());
            assert_eq!(lost.lacks(&version(2)).gone.iter().sum::<usize>(), 1, "{kind}");
        }
    }

    #[test]
    fn what_no_change_made_is_compared_by_its_version_and_values() {
        let with = |version, values: &[&str]| {
            let mut content = Content::default();
            content.add(Kind::Option, 1, version, values);
            content
        };
        for (site, earlier, other) in [
            (with(1, &["a", "b"]), with(1, &["a", "b"]), 0),
            // A column that came with an upgrade.
            (with(1, &["a", "b"]), with(1, &["a"]), 0),
            (with(1, &["a", "b"]), with(1, &["a", "c"]), 1),
            // Only the program makes later versions, and always with a change.
            (with(2, &["b"]), with(1, &["a"]), 1),
            (with(3, &["b"]), with(2, &["a"]), 1),
            (with(1, &["a"]), with(2, &["a"]), 1),
        ] {
            assert_eq!(
                site.lacks(&earlier).other.iter().sum::<usize>(),
                other,
                "{site:?} {earlier:?}"
            );
        }
    }
}
