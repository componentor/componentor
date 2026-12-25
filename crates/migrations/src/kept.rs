//! How long what is set aside is kept: 30 days when going back set it aside, and 90 days when an upgrade
//! did. Not for ever, because it can hold personal data.
//!
//! The times are in a table of their own, so that every version can keep them, also one that doesn't
//! know the migration. They come from the database's clock, which is the same for every copy.

use std::collections::BTreeSet;

use laravel::db::{AssertSqlSafe, Connection, Driver, Values, col};

use crate::aside::{Aside, exists, is_aside};
use crate::migrator::Direction;
use crate::records;

/// There only once something was set aside. Programs of every release read it, so it can only ever get
/// new columns that older programs may ignore.
pub(crate) const TABLE: &str = "migration_asides";

const DAY: i64 = 24 * 60 * 60;

/// How many days to keep what a run in this direction sets aside. The way back needs what an upgrade
/// removed, so that stays longer.
pub(crate) const fn days(by: Direction) -> i64 {
    match by {
        Direction::Back => 30,
        Direction::Forward => 90,
    }
}

/// One table that holds what was set aside.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Kept {
    /// The table it waits in.
    pub name: String,
    pub sequence: String,
    pub migration: String,
    /// What it was, such as `table posts`.
    pub what: String,
    /// The direction of the run that set it aside.
    pub by: Direction,
    /// When it was set aside, in seconds since 1970.
    pub since: i64,
    /// How long it's kept. Every program goes by this, so one with other limits keeps the promise too.
    pub days: i64,
    /// When it was deleted. The row stays until the migration sets it aside again, so that a run in
    /// the other direction can say what it can't put back.
    pub deleted: Option<i64>,
}

impl Kept {
    pub const fn until(&self) -> i64 {
        self.since + self.days * DAY
    }
}

pub(crate) async fn now(db: &Connection) -> laravel::Result<i64> {
    let sql = match db.driver() {
        Driver::Postgres => "SELECT CAST(EXTRACT(EPOCH FROM clock_timestamp()) AS BIGINT)",
        Driver::MySql | Driver::MariaDb => "SELECT CAST(UNIX_TIMESTAMP() AS SIGNED)",
        Driver::Sqlite => "SELECT CAST(strftime('%s', 'now') AS INTEGER)",
    };
    db.query(sql)
        .use_write_connection()
        .scalar::<i64>()
        .await?
        .ok_or_else(|| laravel::Error::msg("the database doesn't know the time"))
}

/// Everything in the table, also what is deleted. Changes nothing.
pub(crate) async fn read(db: &Connection) -> laravel::Result<Vec<Kept>> {
    if !exists(db, TABLE).await? {
        return Ok(Vec::new());
    }
    let rows = db
        .table(TABLE)
        .order_by("since")
        .order_by("name")
        .into_query()
        .select()
        .await?;
    rows.iter()
        .map(|row| {
            Ok(Kept {
                name: row.try_get("name")?,
                sequence: row.try_get("sequence")?,
                migration: row.try_get("migration")?,
                what: row.try_get("what")?,
                by: if row.try_get("by_upgrade")? {
                    Direction::Forward
                } else {
                    Direction::Back
                },
                since: row.try_get("since")?,
                days: row.try_get("days")?,
                deleted: row.try_get("deleted")?,
            })
        })
        .collect()
}

pub(crate) async fn prepare(db: &Connection) -> laravel::Result<()> {
    if exists(db, TABLE).await? {
        return Ok(());
    }
    db.schema()
        .create(TABLE, |table| {
            table.charset("utf8mb4");
            table.collation("utf8mb4_bin");
            table.string("name").length(63).primary();
            table.string("sequence").length(64);
            table.string("migration").length(191);
            table.string("what").length(200);
            table.boolean("by_upgrade").default(false);
            table.big_integer("since");
            table.big_integer("days").default(days(Direction::Back));
            table.big_integer("deleted").nullable();
        })
        .await
}

/// Write down that `kept` is about to be set aside, over whatever was known about a table with its name.
///
/// This comes before the table is made. If it came after, a crash between the two could leave the time of
/// an earlier visit, and the clean-up would delete new data too soon.
pub(crate) async fn note(db: &Connection, kept: &Kept) -> laravel::Result<()> {
    db.transaction(async |_| {
        forget(db, &kept.name).await?;
        db.table(TABLE)
            .insert(
                Values::new()
                    .set("name", kept.name.as_str())
                    .set("sequence", kept.sequence.as_str())
                    .set("migration", kept.migration.as_str())
                    .set("what", shortened(&kept.what))
                    .set("by_upgrade", kept.by == Direction::Forward)
                    .set("since", kept.since)
                    .set("days", kept.days)
                    .set("deleted", kept.deleted),
            )
            .await?;
        Ok(())
    })
    .await
}

pub(crate) async fn forget(db: &Connection, name: &str) -> laravel::Result<()> {
    db.table(TABLE).filter(col("name").eq(name)).delete().await?;
    Ok(())
}

/// Forget the time of something that is back in place, but not that something was deleted: a function
/// that runs later on the way back can ask for that with [`was_deleted`].
pub(crate) async fn forget_the_time(db: &Connection, name: &str) -> laravel::Result<()> {
    db.table(TABLE)
        .filter(col("name").eq(name))
        .filter(col("deleted").is_null())
        .delete()
        .await?;
    Ok(())
}

/// Whether the data of something that an upgrade removed was deleted, so that going back made it anew:
/// a table is empty, and a column has its default. `what` is written as in the plan, `table tags` or
/// `column posts.open`.
///
/// For the way back of a [`write`](crate::Step::write) that reads what a migration removes. Without the
/// data it would take the defaults for the real values.
///
/// ```
/// # use laravel::db::Connection;
/// async fn back(db: &Connection) -> laravel::Result<()> {
///     if componentor_migrations::was_deleted(db, "column posts.headline").await? {
///         return Ok(());
///     }
///     db.query("UPDATE posts SET title = headline").update().await?;
///     Ok(())
/// }
/// ```
///
/// # Errors
///
/// Fails when the database can't be read.
pub async fn was_deleted(db: &Connection, what: &str) -> laravel::Result<bool> {
    if !exists(db, TABLE).await? {
        return Ok(false);
    }
    db.table(TABLE)
        .filter(col("what").eq(shortened(what)))
        .filter(col("by_upgrade").eq(true))
        .filter(col("deleted").is_not_null())
        .exists()
        .await
}

/// As much as the column `what` holds.
fn shortened(what: &str) -> String {
    what.chars().take(200).collect()
}

/// The names of all tables that something was set aside in, whoever did it.
pub(crate) async fn tables(db: &Connection) -> laravel::Result<BTreeSet<String>> {
    let mut tables = all_tables(db).await?;
    tables.retain(|name| is_aside(name));
    Ok(tables)
}

/// The names of all tables.
pub(crate) async fn all_tables(db: &Connection) -> laravel::Result<BTreeSet<String>> {
    let tables = db.schema().tables().await?;
    Ok(tables.into_iter().map(|table| table.name).collect())
}

/// Whether any migration of any sequence stopped halfway. It may need what is set aside to go on.
pub(crate) async fn is_halfway(db: &Connection) -> laravel::Result<bool> {
    if !exists(db, records::TABLE).await? {
        return Ok(false);
    }
    db.table(records::TABLE)
        .filter(col("underway").eq(true) | col("finished").ne(col("operations")))
        .exists()
        .await
}

/// Mark what is past its time as deleted, all in one write. From then on nothing puts it back, so what
/// was set aside together is also gone together, even if deleting the tables is interrupted.
pub(crate) async fn mark(db: &Connection, now: i64) -> laravel::Result<()> {
    db.query(AssertSqlSafe(format!(
        "UPDATE {TABLE} SET deleted = {now} WHERE deleted IS NULL AND since + days * {DAY} <= {now}"
    )))
    .update()
    .await?;
    Ok(())
}

/// Drop the tables that are marked as deleted. Returns what it dropped.
pub(crate) async fn sweep(db: &Connection) -> laravel::Result<Vec<Kept>> {
    let mut marked = read(db).await?;
    marked.retain(|kept| kept.deleted.is_some());
    if marked.is_empty() {
        return Ok(marked);
    }
    let tables = tables(db).await?;
    // `tables` holds only names that this crate makes, whatever the rows say.
    marked.retain(|kept| tables.contains(&kept.name));
    for kept in &marked {
        db.schema().drop_if_exists(&kept.name).await?;
    }
    Ok(marked)
}

/// What is known about `aside`, when `migration` sets it aside in the direction `by`.
pub(crate) fn kept(aside: &Aside, sequence: &str, migration: &str, what: String, by: Direction, since: i64) -> Kept {
    Kept {
        name: aside.name.clone(),
        sequence: sequence.to_owned(),
        migration: migration.to_owned(),
        what,
        by,
        since,
        days: days(by),
        deleted: None,
    }
}
