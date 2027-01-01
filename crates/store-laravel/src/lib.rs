//! The core's [`Storage`] port on Laravel for Rust's database layer (record 0002, decision 10).
//!
//! One adapter serves PostgreSQL, MySQL, MariaDB and SQLite. It holds no rules of its own: the
//! core decides what a changeset contains, and this crate writes it in one transaction. The
//! tables come from the server's Laravel migrations, and `componentor-storage-conformance` is the
//! proof that the two fit together on every database.
#![forbid(unsafe_code)]

mod convert;
mod files;
mod log;
mod newest;
mod places;
mod query;
mod saves;
mod sorted;

use std::fmt;
use std::sync::LazyLock;

use componentor_core::changeset::conflict;
use componentor_core::files::FileKey;
use componentor_core::ports::{Applied, ChangeQuery, Outline, PlaceLeft, Seq, Storage, StoredChange, Unused};
use componentor_core::{
    ChangeSet, Error, Guard, Id, Kind, LanguageTag, Operation, Page, Query, Record, Result, Revision, RevisionInfo,
    Row, Saved, Timestamp, Write,
};
use laravel::db::{self, AssertSqlSafe, Connection, DatabaseError, ErrorKind, Values, col};
use tokio::sync::watch;

use crate::convert::{read_id, read_record, read_scalar, record_values, uuid};

/// How often a changeset is tried when the database cancels it for a deadlock.
const ATTEMPTS: u32 = 3;

static WRITTEN: LazyLock<watch::Sender<()>> = LazyLock::new(|| watch::Sender::new(()));

/// Changes whenever this process has written something, once it's committed (record 0002, decision 12). What was
/// written is in the change log. Other copies of the server write there too, without a word here.
#[must_use]
pub fn written() -> watch::Receiver<()> {
    WRITTEN.subscribe()
}

/// Storage in a Laravel database connection.
#[derive(Clone, Default)]
pub struct LaravelStore {
    connection: Option<Connection>,
}

impl LaravelStore {
    /// Storage in the application's default connection.
    #[must_use]
    pub const fn new() -> Self {
        Self { connection: None }
    }

    /// Storage in `connection`, which can't be a handle from
    /// [`outside_transaction`](Connection::outside_transaction): writes through one never join the
    /// changeset's transaction, so applying changesets fails.
    #[must_use]
    pub const fn on(connection: Connection) -> Self {
        Self {
            connection: Some(connection),
        }
    }

    fn connection(&self) -> Result<Connection> {
        match &self.connection {
            Some(connection) => Ok(connection.clone()),
            None => db::default_connection().map_err(port),
        }
    }

    /// Write a changeset, and what `others` keep about the same: all of it or nothing. They can stop it with an [`Error`] of
    /// the core, and may be asked several times, because the database can cancel a transaction.
    ///
    /// # Errors
    ///
    /// As [`Storage::apply`], and with what stopped the others.
    pub async fn apply_beside<Writing: Future<Output = laravel::Result<()>> + Send>(
        &self,
        changes: &ChangeSet,
        others: impl Fn() -> Writing + Send + Sync,
    ) -> Result<Applied> {
        if changes.is_empty() {
            return Ok(Applied { seqs: Vec::new() });
        }
        let connection = self.connection()?;
        let result = match write_all(&connection, changes, &others, Inserts::Together).await {
            // The database doesn't say which of them. Nothing is written yet, so one at a time finds it.
            Err(error) if matches!(error.downcast_ref(), Some(Refused::OneIsTaken)) => {
                write_all(&connection, changes, &others, Inserts::OneByOne).await
            }
            result => result,
        };

        let error = match result {
            Ok(seqs) => {
                // Right away, or when the transaction around this one is done.
                let told = db::after_commit(async || {
                    WRITTEN.send_replace(());
                    Ok(())
                });
                told.await.map_err(port)?;
                return Ok(Applied { seqs });
            }
            Err(error) => error,
        };
        match error.downcast_ref::<Refused>() {
            Some(Refused::Moved(kind, id)) => Err(conflict(*kind, *id)),
            // The transaction is over, so ask which unique value was taken: the id, or another.
            Some(Refused::Taken(kind, id)) => {
                if self.load(*kind, *id).await?.is_some() || !self.revisions(*kind, *id).await?.is_empty() {
                    Err(conflict(*kind, *id))
                } else {
                    Err(duplicate(*kind, *id))
                }
            }
            Some(Refused::Clashes(kind, id)) => Err(duplicate(*kind, *id)),
            Some(Refused::Guard(error)) => Err(error.clone()),
            // Only when they're sent together, which was tried first.
            Some(Refused::OneIsTaken) => Err(port(error)),
            None if let Some(error) = error.downcast_ref::<Error>() => Err(error.clone()),
            None if gave_way(&error) => Err(Error::Conflict {
                kind: "change log",
                id: "head".into(),
            }),
            None => Err(port(error)),
        }
    }
}

impl fmt::Debug for LaravelStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LaravelStore")
            .field("connection", &self.connection.as_ref().map(Connection::name))
            .finish()
    }
}

impl Storage for LaravelStore {
    async fn load(&self, kind: Kind, id: Id) -> Result<Option<Record>> {
        let rows = self
            .connection()?
            .table(kind.table())
            .filter(col("id").eq(uuid(id)))
            .into_query()
            .select()
            .await
            .map_err(port)?;
        rows.first().map(|row| read_record(kind, row)).transpose()
    }

    async fn query(&self, query: &Query) -> Result<Page> {
        query.validate()?;
        let connection = self.connection()?;
        let sorted = query::build(&connection, query).map_err(port)?;
        let rows = sorted::rows(sorted, None).await.map_err(port)?;
        let mut records = rows
            .iter()
            .map(|row| read_record(query.kind, row))
            .collect::<Result<Vec<_>>>()?;
        // One row more than the limit was read, only to learn whether there is another page.
        let limit = query.limit as usize;
        let more = records.len() > limit;
        records.truncate(limit);
        let next = records.last().filter(|_| more).map(|last| query.cursor_after(last));
        Ok(Page { records, next })
    }

    async fn rows(&self, query: &Query, columns: &[&str]) -> Result<Vec<Row>> {
        query.validate()?;
        let columns = query.columns(columns)?;
        let names: Vec<&str> = std::iter::once("id")
            .chain(columns.iter().map(|column| column.name))
            .collect();
        let connection = self.connection()?;
        let sorted = query::build(&connection, query).map_err(port)?;
        let mut rows = sorted::rows(sorted, Some(&names)).await.map_err(port)?;
        rows.truncate(query.limit as usize);
        let read = |row| {
            let values = columns
                .iter()
                .map(|column| Ok((column.name.to_owned(), read_scalar(column, row)?)));
            Ok(Row {
                id: read_id(row, "id")?,
                values: values.collect::<Result<_>>()?,
            })
        };
        rows.iter().map(read).collect()
    }

    async fn newest_of_each(&self, query: &Query, most: u32, copies_by: Option<Id>) -> Result<Vec<Outline>> {
        query.validate()?;
        newest::of_each(&self.connection()?, query, most, copies_by).await
    }

    async fn apply(&self, changes: &ChangeSet) -> Result<Applied> {
        if let Some(beside) = changes.beside.first() {
            return Err(Error::Invalid(format!(
                "this can't be written here, because `{}` keeps something about it",
                beside.of
            )));
        }
        self.apply_beside(changes, || std::future::ready(Ok(()))).await
    }

    async fn last_save(&self, window: Id) -> Result<Option<Saved>> {
        saves::last(&self.connection()?, window).await
    }

    async fn places_left(&self, post_type: &str, language: &LanguageTag, slugs: &[String]) -> Result<Vec<PlaceLeft>> {
        places::left(&self.connection()?, post_type, language, slugs).await
    }

    async fn published_parts(&self, size: u32) -> Result<Vec<Id>> {
        // The same on every database.
        const SQL: &str = "SELECT translation_group FROM (SELECT translation_group, ROW_NUMBER() OVER \
                           (ORDER BY translation_group, id) AS nth FROM posts WHERE status = 'publish') numbered \
                           WHERE nth % {size} = {first} ORDER BY translation_group";
        let sql = SQL
            .replace("{size}", &size.max(1).to_string())
            .replace("{first}", if size > 1 { "1" } else { "0" });
        let connection = self.connection()?;
        let rows = connection.query(AssertSqlSafe(sql)).select().await.map_err(port)?;
        let mut groups = rows
            .iter()
            .map(|row| read_id(row, "translation_group"))
            .collect::<Result<Vec<_>>>()?;
        groups.dedup();
        Ok(groups)
    }

    async fn changes_after(&self, after: Seq, limit: u32) -> Result<Vec<StoredChange>> {
        log::changes_after(&self.connection()?, after, limit).await
    }

    async fn revisions(&self, kind: Kind, id: Id) -> Result<Vec<Revision>> {
        log::revisions(&self.connection()?, kind, id).await
    }

    async fn history(&self, kind: Kind, id: Id) -> Result<Vec<RevisionInfo>> {
        log::history(&self.connection()?, kind, id).await
    }

    async fn revision(&self, kind: Kind, id: Id, number: u64) -> Result<Option<Revision>> {
        log::revision(&self.connection()?, kind, id, number).await
    }

    async fn revisions_numbered(&self, kind: Kind, id: Id, numbers: &[u64]) -> Result<Vec<Revision>> {
        log::revisions_numbered(&self.connection()?, kind, id, numbers).await
    }

    async fn changes(&self, query: &ChangeQuery) -> Result<Vec<StoredChange>> {
        log::changes(&self.connection()?, query).await
    }

    async fn set_aside(&self, key: &FileKey, until: Timestamp) -> Result<()> {
        files::set_aside(&self.connection()?, key, until).await.map_err(port)
    }

    async fn unused_files(&self, which: Unused<'_>, limit: u32) -> Result<Vec<FileKey>> {
        let keys = files::unused(&self.connection()?, which, limit).await.map_err(port)?;
        keys.iter().map(|key| files::key(key)).collect()
    }

    async fn forget_files(&self, key: &FileKey) -> Result<()> {
        files::forget(&self.connection()?, key).await.map_err(port)
    }

    async fn count(&self, query: &Query) -> Result<u64> {
        query.validate()?;
        let rows = query::matching(&self.connection()?, query).map_err(port)?;
        rows.count().await.map_err(port)
    }

    async fn space_used(&self) -> Result<u64> {
        files::space_used(&self.connection()?).await.map_err(port)
    }
}

/// Whether new rows of one table that follow each other are sent together. It's one question to the database instead of
/// hundreds, such as for what each role may do when a site is set up.
#[derive(Debug, Clone, Copy)]
enum Inserts {
    Together,
    OneByOne,
}

/// New rows in one statement. SQLite allows 32,766 parameters in one, and a kind has far fewer columns than 65.
const BATCH: usize = 500;

/// Write all of `changes` in one transaction, and give their positions in the change log.
async fn write_all<Writing: Future<Output = laravel::Result<()>> + Send>(
    connection: &Connection,
    changes: &ChangeSet,
    others: &(impl Fn() -> Writing + Send + Sync),
    inserts: Inserts,
) -> laravel::Result<Vec<Seq>> {
    connection
        .transaction_with_attempts(ATTEMPTS, async |_| {
            if !connection.in_transaction() {
                return Err(NotAtomic.into());
            }
            // First, because it locks the change log until the transaction ends. No other changeset
            // can then be written until this one is done, so the guards see everything there is, and
            // two changesets never wait for each other's rows.
            let positions = log::take_positions(connection, changes.events.len()).await?;
            write_rows(connection, &changes.writes, inserts).await?;
            log::insert_revisions(connection, &changes.revisions).await?;
            let sittings = log::supersede(connection, &changes.superseded).await?;
            log::append_changes(connection, &positions, &changes.events, &sittings).await?;
            files::write(connection, changes).await?;
            saves::write(connection, changes).await?;
            places::write(connection, changes).await?;
            others().await?;
            for guard in &changes.guards {
                check(connection, guard).await?;
            }
            Ok(positions)
        })
        .await
}

/// Write the rows, in their order.
async fn write_rows(connection: &Connection, writes: &[Write], inserts: Inserts) -> laravel::Result<()> {
    let is_new = |write: &Write| write.expected_version.is_none();
    let belong = |one: &Write, next: &Write| {
        matches!(inserts, Inserts::Together) && is_new(one) && is_new(next) && one.record.kind == next.record.kind
    };
    for batch in writes.chunk_by(belong).flat_map(|alike| alike.chunks(BATCH)) {
        if let [write] = batch {
            write_row(connection, write).await?;
            continue;
        }
        let rows = batch.iter().map(|write| record_values(&write.record));
        let rows = rows.collect::<laravel::Result<Vec<_>>>()?;
        match connection.table(batch[0].record.kind.table()).insert(rows).await {
            Ok(_) => {}
            Err(error) if db::is_unique_violation(&error) => return Err(Refused::OneIsTaken.into()),
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// Why a write was refused. Returned through the transaction so that it rolls back.
#[derive(Debug, Clone)]
enum Refused {
    /// The row isn't at the version the write expects.
    Moved(Kind, Id),
    /// An insert found one of its unique values, perhaps its id, already taken.
    Taken(Kind, Id),
    /// One of several new rows has a unique value that is taken.
    OneIsTaken,
    /// An update found one of its unique values taken by another row.
    Clashes(Kind, Id),
    /// A guard found something else than it should.
    Guard(Error),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the write was refused: {self:?}")
    }
}

impl std::error::Error for Refused {}

/// The connection's queries don't join its transactions, so a changeset couldn't be atomic.
#[derive(Debug)]
struct NotAtomic;

impl fmt::Display for NotAtomic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a changeset can't be applied through a handle that works outside transactions")
    }
}

impl std::error::Error for NotAtomic {}

async fn check(connection: &Connection, guard: &Guard) -> laravel::Result<()> {
    // The lock makes MySQL and MariaDB read what is stored now, not when the transaction began.
    let rows = query::build(connection, &guard.query)?
        .select(["id", "version"])
        .lock_for_update()
        .into_query()
        .select()
        .await?;
    let found = rows
        .iter()
        .map(|row| Ok((convert::read_id(row, "id")?, convert::read_unsigned(row, "version")?)));
    let mut found = found.collect::<Result<Vec<_>>>()?;
    // Not every database orders ids as the core does.
    found.sort_unstable();
    let expected = |((id, version), (expected, at)): (&(Id, u64), &(Id, Option<u64>))| {
        id == expected && at.is_none_or(|at| at == *version)
    };
    if found.len() == guard.rows.len() && found.iter().zip(&guard.rows).all(expected) {
        Ok(())
    } else {
        Err(Refused::Guard(guard.refused.clone()).into())
    }
}

async fn write_row(connection: &Connection, write: &Write) -> laravel::Result<()> {
    let record = &write.record;
    let (kind, id) = (record.kind, record.id);
    let table = connection.table(kind.table());

    let Some(expected) = write.expected_version else {
        return match table.insert(record_values(record)?).await {
            Ok(_) => Ok(()),
            Err(error) if db::is_unique_violation(&error) => Err(Refused::Taken(kind, id).into()),
            Err(error) => Err(error),
        };
    };

    let current = table
        .filter(col("id").eq(uuid(id)))
        .filter(col("version").eq(convert::signed(expected)?));
    let affected = if write.operation == Operation::Delete {
        current.delete().await
    } else {
        let values: Values = record_values(record)?;
        current.update(values).await
    };
    match affected {
        Ok(0) => Err(Refused::Moved(kind, id).into()),
        Ok(_) => Ok(()),
        Err(error) if db::is_unique_violation(&error) => Err(Refused::Clashes(kind, id).into()),
        Err(error) => Err(error),
    }
}

fn duplicate(kind: Kind, id: Id) -> Error {
    Error::Duplicate {
        kind: kind.as_str(),
        id: id.to_string(),
    }
}

/// Whether the database undid this transaction for the sake of another one. In a transaction of the caller's,
/// only the caller can start over, so they have to hear that it's worth it.
fn gave_way(error: &laravel::Error) -> bool {
    // MariaDB: "Record has changed since last read". Someone wrote after this transaction began.
    const CHANGED_SINCE_READ: u16 = 1020;
    // MySQL: "Table definition has changed, please retry transaction". A new version of the site changed the table after
    // this transaction began, while this one still answers.
    const TABLE_CHANGED: u16 = 1412;
    error
        .downcast_ref::<DatabaseError>()
        .and_then(DatabaseError::as_server_error)
        .is_some_and(|server| {
            matches!(
                server.kind,
                ErrorKind::Deadlock | ErrorKind::SerializationFailure | ErrorKind::Busy | ErrorKind::Locked
            ) || matches!(server.mysql_errno, Some(CHANGED_SINCE_READ | TABLE_CHANGED))
        })
}

/// A database failure, as the core sees it.
#[allow(clippy::needless_pass_by_value)] // It's passed to `map_err`.
fn port(error: laravel::Error) -> Error {
    Error::Port {
        port: "storage",
        message: format!("{error:#}"),
    }
}
