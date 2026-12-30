//! What the database says about the migrations that ran.

use std::collections::BTreeMap;

use laravel::db::{Connection, Values, col};

use crate::aside::exists;
use crate::release::Release;
use crate::sequence::Sequence;

/// Holds the sequences of every app and, later, plugin that uses the database.
///
/// Programs of every release read this table, also before they migrate, so it can only ever get new
/// columns that older programs may ignore.
pub(crate) const TABLE: &str = "migration_steps";

/// Laravel's own record. Our databases have one from before this crate.
const LARAVEL: &str = "migrations";

/// How far one migration has come.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Record {
    pub release: Release,
    /// The oldest release that can use the database after the migration.
    pub usable_from: Release,
    pub operations: i64,
    /// The changes before this one are in place.
    pub finished: i64,
    /// The change number `finished` was begun, and may be half done. Only on MySQL and MariaDB, which
    /// commit each change to a table by itself.
    pub underway: bool,
    /// Whether the table has it already. Only whoever holds the lock writes there, so nobody has to ask again.
    pub is_written: bool,
}

impl Record {
    pub const fn is_done(&self) -> bool {
        self.finished == self.operations && !self.underway
    }
}

/// The records of one sequence.
#[derive(Clone, Debug)]
pub(crate) struct Records<'a> {
    pub db: &'a Connection,
    pub sequence: &'static str,
}

impl Records<'_> {
    /// Read the records, and the migrations that Laravel ran before this crate as done. Changes
    /// nothing.
    pub async fn read(&self, sequence: &Sequence) -> laravel::Result<BTreeMap<String, Record>> {
        let mut records = BTreeMap::new();
        if exists(self.db, TABLE).await? {
            let rows = self
                .db
                .table(TABLE)
                .filter(col("sequence").eq(self.sequence))
                .into_query()
                .select()
                .await?;
            for row in rows {
                records.insert(
                    row.try_get::<String>("name")?,
                    Record {
                        release: row.try_get::<String>("release")?.parse()?,
                        usable_from: row.try_get::<String>("usable_from")?.parse()?,
                        operations: row.try_get("operations")?,
                        finished: row.try_get("finished")?,
                        underway: row.try_get("underway")?,
                        is_written: true,
                    },
                );
            }
        }
        for (name, record) in self.ran_by_laravel(sequence).await? {
            records.entry(name).or_insert(record);
        }
        Ok(records)
    }

    async fn ran_by_laravel(&self, sequence: &Sequence) -> laravel::Result<Vec<(String, Record)>> {
        if !exists(self.db, LARAVEL).await? {
            return Ok(Vec::new());
        }
        let ran: Vec<String> = self.db.table(LARAVEL).pluck("migration").await?;
        Ok(sequence
            .migrations()
            .filter(|migration| ran.iter().any(|name| name == migration.name))
            .map(|migration| {
                let operations = count(migration.operations(sequence).len());
                (
                    migration.name.to_owned(),
                    Record {
                        release: migration.release,
                        usable_from: migration.usable_from,
                        operations,
                        finished: operations,
                        underway: false,
                        // `prepare` does it, before anything runs.
                        is_written: true,
                    },
                )
            })
            .collect())
    }

    /// Create the table, and write down what Laravel ran.
    pub async fn prepare(&self, sequence: &Sequence) -> laravel::Result<()> {
        if !exists(self.db, TABLE).await? {
            self.db
                .schema()
                .create(TABLE, |table| {
                    table.charset("utf8mb4");
                    table.collation("utf8mb4_bin");
                    table.string("sequence").length(64);
                    table.string("name").length(191);
                    table.string("release").length(32);
                    table.string("usable_from").length(32);
                    table.big_integer("operations");
                    table.big_integer("finished");
                    table.boolean("underway");
                    table.primary(["sequence", "name"]);
                })
                .await?;
        }
        self.db
            .transaction(async |_| {
                for (name, record) in self.ran_by_laravel(sequence).await? {
                    if !self.has(&name).await? {
                        self.insert(&name, &record).await?;
                    }
                }
                Ok(())
            })
            .await
    }

    pub async fn save(&self, name: &str, record: &Record) -> laravel::Result<()> {
        if record.is_written {
            self.row(name)
                .update(
                    Values::new()
                        .set("operations", record.operations)
                        .set("finished", record.finished)
                        .set("underway", record.underway),
                )
                .await?;
            Ok(())
        } else {
            self.insert(name, record).await
        }
    }

    /// Forget a migration that was undone, in Laravel's record too. Otherwise it would count as done
    /// the next time.
    pub async fn forget(&self, name: &str) -> laravel::Result<()> {
        let laravel = exists(self.db, LARAVEL).await?;
        self.db
            .transaction(async |_| {
                self.row(name).delete().await?;
                if laravel {
                    self.db
                        .table(LARAVEL)
                        .filter(col("migration").eq(name))
                        .delete()
                        .await?;
                }
                Ok(())
            })
            .await
    }

    async fn has(&self, name: &str) -> laravel::Result<bool> {
        self.row(name).exists().await
    }

    async fn insert(&self, name: &str, record: &Record) -> laravel::Result<()> {
        self.db
            .table(TABLE)
            .insert(
                Values::new()
                    .set("sequence", self.sequence)
                    .set("name", name)
                    .set("release", record.release.to_string())
                    .set("usable_from", record.usable_from.to_string())
                    .set("operations", record.operations)
                    .set("finished", record.finished)
                    .set("underway", record.underway),
            )
            .await?;
        Ok(())
    }

    fn row(&self, name: &str) -> laravel::db::Builder {
        self.db
            .table(TABLE)
            .filter(col("sequence").eq(self.sequence))
            .filter(col("name").eq(name))
    }
}

pub(crate) fn count(operations: usize) -> i64 {
    i64::try_from(operations).expect("a migration has few changes")
}
