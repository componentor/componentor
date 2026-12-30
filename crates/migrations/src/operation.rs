//! The changes a migration can make. Each one can be put in place and taken away.

use std::collections::BTreeSet;
use std::fmt;
use std::pin::Pin;

use laravel::db::schema::{Blueprint, IntoColumns};
use laravel::db::{Connection, Driver};

use crate::aside::{Aside, execute, exists, has_rows, quote};
use crate::deep_json::{self, is_mariadb};

type Define = Box<dyn Fn(&mut Blueprint) + Send + Sync>;
type Work =
    Box<dyn for<'a> Fn(&'a Connection) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send + 'a>> + Send + Sync>;

/// An `async fn(&Connection) -> laravel::Result<()>` that reads and writes rows.
///
/// Its queries join the migration's transaction. It must not change tables: MySQL and MariaDB would
/// commit in the middle, so there the migration fails instead.
pub trait Job<'a>: Send + Sync {
    type Done: Future<Output = laravel::Result<()>> + Send + 'a;

    fn start(&self, db: &'a Connection) -> Self::Done;
}

impl<'a, F, D> Job<'a> for F
where
    F: Fn(&'a Connection) -> D + Send + Sync,
    D: Future<Output = laravel::Result<()>> + Send + 'a,
{
    type Done = D;

    fn start(&self, db: &'a Connection) -> D {
        self(db)
    }
}

fn work(job: impl for<'a> Job<'a> + 'static) -> Work {
    Box::new(move |db| Box::pin(job.start(db)))
}

/// What one migration changes, in order. Going back undoes the changes in reverse.
///
/// Neither direction deletes at once. A table or a column that a version has no place for is set aside
/// with everything in it, and is back in place after the next run in the other direction, unless its
/// time was up: 30 days after going back, and 90 days after an upgrade.
#[derive(Debug)]
pub struct Step {
    sequence: &'static str,
    migration: &'static str,
    pub(crate) operations: Vec<Operation>,
}

impl Step {
    pub(crate) const fn new(sequence: &'static str, migration: &'static str) -> Self {
        Self {
            sequence,
            migration,
            operations: Vec::new(),
        }
    }

    /// Create a table. Going back sets it aside.
    pub fn add_table(&mut self, table: &str, define: impl Fn(&mut Blueprint) + Send + Sync + 'static) -> Added<'_> {
        let aside = self.aside(table);
        self.push(
            true,
            What::Table {
                name: table.to_owned(),
                define: Box::new(define),
                aside,
            },
        );
        self.push(
            true,
            What::FirstRows {
                table: table.to_owned(),
                fill: None,
            },
        );
        self.added()
    }

    /// Set a table aside. Going back puts it in place again.
    ///
    /// `define` is the whole table as it is just before this, with its indexes. Once the data is
    /// deleted, going back makes an empty table with it.
    pub fn remove_table(&mut self, table: &str, define: impl Fn(&mut Blueprint) + Send + Sync + 'static) {
        let aside = self.aside(table);
        self.push(
            false,
            What::Table {
                name: table.to_owned(),
                define: Box::new(define),
                aside,
            },
        );
    }

    /// Add one column, which must be nullable or have a default. Going back sets its values aside.
    pub fn add_column(
        &mut self,
        table: &str,
        column: &str,
        define: impl Fn(&mut Blueprint) + Send + Sync + 'static,
    ) -> Added<'_> {
        for what in self.column(table, column, Box::new(define)) {
            self.push(true, what);
        }
        self.added()
    }

    /// Set a column's values aside and remove it. Going back adds the column again with `define`, so
    /// it must be nullable or have a default, and puts the values back. Once they are deleted, every
    /// row keeps that default.
    pub fn remove_column(
        &mut self,
        table: &str,
        column: &str,
        define: impl Fn(&mut Blueprint) + Send + Sync + 'static,
    ) {
        for what in self.column(table, column, Box::new(define)).into_iter().rev() {
            self.push(false, what);
        }
    }

    /// Let a JSON column hold values with any number of levels inside each other. Every value stays as it is.
    ///
    /// MariaDB keeps JSON as text, and checks each value with a function that gives up at 32 levels. This takes away that
    /// check. The other databases have a type of their own for JSON, or no such limit, so nothing changes there. On
    /// MariaDB, no query can use a JSON function on such a value: it gives NULL.
    ///
    /// Going back leaves the column without the check. The older version works with it too, and the check can't come back
    /// while there is a value that it refuses.
    pub fn allow_deep_json(&mut self, table: &str, column: &str) {
        self.push(
            true,
            What::DeepJson {
                table: table.to_owned(),
                column: column.to_owned(),
            },
        );
    }

    /// Add an index. Going back removes it.
    pub fn add_index(&mut self, table: &str, columns: impl IntoColumns) {
        self.push(true, index(table, columns, false));
    }

    /// Add an index that allows each value only once. Going back removes it.
    pub fn add_unique(&mut self, table: &str, columns: impl IntoColumns) {
        self.push(true, index(table, columns, true));
    }

    /// Remove an index. Going back adds it again.
    pub fn remove_index(&mut self, table: &str, columns: impl IntoColumns) {
        self.push(false, index(table, columns, false));
    }

    /// Remove a unique index. Going back adds it again, which fails while two rows share a value.
    pub fn remove_unique(&mut self, table: &str, columns: impl IntoColumns) {
        self.push(false, index(table, columns, true));
    }

    /// Change rows that exist already, with a function for each direction. To fill what the migration
    /// itself adds, use [`Added::filled_by`].
    ///
    /// If the way back reads something that this or a later migration removes, that may be deleted by
    /// then. Ask [`was_deleted`](crate::was_deleted) first.
    ///
    /// Without the way back it doesn't compile:
    ///
    /// ```
    /// # use laravel::db::Connection;
    /// async fn shout(db: &Connection) -> laravel::Result<()> { Ok(()) }
    /// async fn whisper(db: &Connection) -> laravel::Result<()> { Ok(()) }
    ///
    /// fn change(step: &mut componentor_migrations::Step) {
    ///     step.write(shout, whisper);
    /// }
    /// ```
    ///
    /// ```compile_fail,E0061
    /// # use laravel::db::Connection;
    /// async fn shout(db: &Connection) -> laravel::Result<()> { Ok(()) }
    ///
    /// fn change(step: &mut componentor_migrations::Step) {
    ///     step.write(shout);
    /// }
    /// ```
    ///
    /// The version before must have stopped for it, because it could write rows in the old way after this has
    /// changed them. Then the site is gone for a moment. If that can't do any harm, use
    /// [`write_beside`](Self::write_beside).
    pub fn write(&mut self, forward: impl for<'a> Job<'a> + 'static, back: impl for<'a> Job<'a> + 'static) {
        self.push_write(forward, back, false);
    }

    /// As [`write`](Self::write), while the version before goes on answering and writing.
    ///
    /// That is right only if both are true: the version before can read the rows as `forward` leaves them, and
    /// this version can read rows that the one before writes after that.
    pub fn write_beside(&mut self, forward: impl for<'a> Job<'a> + 'static, back: impl for<'a> Job<'a> + 'static) {
        self.push_write(forward, back, true);
    }

    fn push_write(
        &mut self,
        forward: impl for<'a> Job<'a> + 'static,
        back: impl for<'a> Job<'a> + 'static,
        beside: bool,
    ) {
        self.push(
            true,
            What::Write {
                forward: work(forward),
                back: work(back),
                beside,
            },
        );
    }

    fn push(&mut self, adds: bool, what: What) {
        self.operations.push(Operation { adds, what });
    }

    fn added(&mut self) -> Added<'_> {
        Added {
            operations: &mut self.operations,
        }
    }

    fn aside(&self, label: &str) -> Aside {
        // The place in the migration makes the name its own, and a migration that has run never changes.
        Aside::new(self.sequence, self.migration, self.operations.len(), label)
    }

    /// The column, its values, and the table where they waited. Going back runs these in reverse, so the
    /// column goes only after its values are safe.
    fn column(&self, table: &str, column: &str, define: Define) -> [What; 3] {
        let aside = self.aside(&format!("{table}_{column}"));
        [
            What::Column {
                table: table.to_owned(),
                name: column.to_owned(),
                define,
            },
            What::Values {
                table: table.to_owned(),
                name: column.to_owned(),
                fill: None,
                beside: true,
                aside: aside.clone(),
            },
            What::Tidy { aside },
        ]
    }
}

fn index(table: &str, columns: impl IntoColumns, unique: bool) -> What {
    What::Index {
        table: table.to_owned(),
        columns: columns.into_columns(),
        unique,
    }
}

/// A table or column that a [`Step`] just added.
#[derive(Debug)]
pub struct Added<'a> {
    operations: &'a mut Vec<Operation>,
}

impl Added<'_> {
    /// Write the first rows of the table, or the values of the column.
    ///
    /// What was set aside always wins: the rows aren't written to a table that already has some, and
    /// a column's old values are put back over these.
    ///
    /// For a column, the version before must have stopped, as for [`Step::write`]: rows that it adds after this get
    /// the column's default. If this version can live with that, use [`filled_beside`](Self::filled_beside).
    pub fn filled_by(self, job: impl for<'a> Job<'a> + 'static) {
        self.fill(job, false);
    }

    /// As [`filled_by`](Self::filled_by), while the version before goes on adding rows.
    pub fn filled_beside(self, job: impl for<'a> Job<'a> + 'static) {
        self.fill(job, true);
    }

    fn fill(self, job: impl for<'a> Job<'a> + 'static, is_beside: bool) {
        for operation in self.operations.iter_mut().rev() {
            match &mut operation.what {
                // The version before doesn't know the table.
                What::FirstRows { fill, .. } => *fill = Some(work(job)),
                What::Values { fill, beside, .. } => {
                    *fill = Some(work(job));
                    *beside = is_beside;
                }
                _ => continue,
            }
            return;
        }
    }
}

/// One change. Its number in the migration is how far a migration has come, so each has a single
/// effect that can be repeated.
pub(crate) struct Operation {
    /// Whether going forward puts it in place, or takes it away.
    adds: bool,
    what: What,
}

enum What {
    Table {
        name: String,
        define: Define,
        aside: Aside,
    },
    FirstRows {
        table: String,
        fill: Option<Work>,
    },
    Column {
        table: String,
        name: String,
        define: Define,
    },
    Values {
        table: String,
        name: String,
        fill: Option<Work>,
        /// Whether the version before may go on adding rows meanwhile.
        beside: bool,
        aside: Aside,
    },
    Tidy {
        aside: Aside,
    },
    Index {
        table: String,
        columns: Vec<String>,
        unique: bool,
    },
    DeepJson {
        table: String,
        column: String,
    },
    Write {
        forward: Work,
        back: Work,
        /// Whether the version before may go on writing meanwhile.
        beside: bool,
    },
}

impl fmt::Debug for Operation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.adds { "add " } else { "remove " })?;
        match &self.what {
            What::Table { name, .. } => write!(f, "table {name}"),
            What::FirstRows { table, .. } => write!(f, "first rows of {table}"),
            What::Column { table, name, .. } => write!(f, "column {table}.{name}"),
            What::Values { table, name, .. } => write!(f, "values of {table}.{name}"),
            What::Tidy { aside } => write!(f, "leftover {aside}"),
            What::Index { table, columns, .. } => write!(f, "index on {table} ({})", columns.join(", ")),
            What::DeepJson { table, column } => write!(f, "deep JSON in {table}.{column}"),
            What::Write { .. } => f.write_str("rows"),
        }
    }
}

impl Operation {
    /// Whether it only writes rows. Every database can undo that when it fails.
    pub fn only_writes(&self, forward: bool) -> bool {
        match self.what {
            What::FirstRows { .. } | What::Write { .. } => true,
            // Taking values away makes a table for them.
            What::Values { .. } => self.adds == forward,
            What::Table { .. }
            | What::Column { .. }
            | What::Tidy { .. }
            | What::Index { .. }
            | What::DeepJson { .. } => false,
        }
    }

    /// Whether the version before must have stopped when this is changed forward. Whether it can use what the change
    /// leaves is another question, which the release answers.
    pub const fn needs_a_stop(&self) -> bool {
        matches!(
            self.what,
            What::Values { beside: false, .. } | What::Write { beside: false, .. }
        )
    }

    /// What this change sets aside in this direction, and what it is.
    pub fn sets_aside(&self, forward: bool) -> Option<(&Aside, String)> {
        match &self.what {
            What::Table { name, aside, .. } if self.adds != forward => Some((aside, format!("table {name}"))),
            What::Values { table, name, aside, .. } if self.adds != forward => {
                Some((aside, format!("column {table}.{name}")))
            }
            _ => None,
        }
    }

    /// The table whose data is back in place, or gone, after this change is made in this direction.
    pub fn puts_back(&self, forward: bool) -> Option<&Aside> {
        match &self.what {
            What::Table { aside, .. } | What::Tidy { aside } if self.adds == forward => Some(aside),
            _ => None,
        }
    }

    /// Whether it's a function of the migration's own.
    pub const fn is_write(&self) -> bool {
        matches!(self.what, What::Write { .. })
    }

    /// Whether an interrupted change has already taken its data out of the database's own tables. The
    /// values of a column stay in place until a later change.
    pub fn is_away(&self, tables: &BTreeSet<String>) -> bool {
        matches!(&self.what, What::Table { name, .. } if !tables.contains(name))
    }

    /// Fail if the database isn't as the change expects, before anything is touched. Only for a first
    /// attempt: after an interruption, half of the change may be there.
    pub async fn check(&self, db: &Connection, forward: bool) -> laravel::Result<()> {
        let puts = self.adds == forward;
        let problem = match &self.what {
            What::Table { name, aside, .. } => {
                let (there, set_aside) = (exists(db, name).await?, exists(db, &aside.name).await?);
                match (puts, there, set_aside) {
                    (true, true, _) => Some(format!(
                        "there is already a table `{name}`, which this migration didn't make"
                    )),
                    (false, false, _) => Some(format!("the table `{name}` is missing")),
                    (false, true, true) => Some(format!("there is already a table `{aside}`")),
                    _ => None,
                }
            }
            What::Column { table, name, .. } => match (puts, db.schema().has_column(table, name).await?) {
                (true, true) => Some(format!(
                    "`{table}` already has a column `{name}`, which this migration didn't make"
                )),
                (false, false) => Some(format!("`{table}` has no column `{name}`")),
                _ => None,
            },
            What::Index { table, columns, unique } => match (puts, has_index(db, table, columns, *unique).await?) {
                (true, true) => Some(format!("`{table}` already has an index on {}", columns.join(", "))),
                (false, false) => Some(format!("`{table}` has no index on {}", columns.join(", "))),
                _ => None,
            },
            What::DeepJson { table, column } => {
                let is_there = db.schema().has_column(table, column).await?;
                (!is_there).then(|| format!("`{table}` has no column `{column}`"))
            }
            What::FirstRows { .. } | What::Values { .. } | What::Tidy { .. } | What::Write { .. } => None,
        };
        problem.map_or(Ok(()), |problem| Err(laravel::Error::msg(problem)))
    }

    /// Make the change, or finish it if it was interrupted, in either direction.
    pub async fn run(&self, db: &Connection, forward: bool, interrupted: bool) -> laravel::Result<()> {
        if self.adds == forward {
            self.put(db, interrupted).await
        } else {
            self.take_away(db, interrupted).await
        }
    }

    async fn put(&self, db: &Connection, interrupted: bool) -> laravel::Result<()> {
        match &self.what {
            What::Table { name, define, aside } => {
                if exists(db, name).await? {
                    // An earlier attempt got this far. MySQL and MariaDB add the indexes after the
                    // table, so an empty one may lack some. One with rows was put back whole.
                    if has_rows(db, name).await? {
                        return Ok(());
                    }
                    db.schema().drop(name).await?;
                }
                if exists(db, &aside.name).await? {
                    db.schema().rename(&aside.name, name).await
                } else {
                    db.schema().create(name, define).await
                }
            }
            What::FirstRows { table, fill } => match fill {
                Some(fill) if !has_rows(db, table).await? => fill(db).await,
                _ => Ok(()),
            },
            What::Column {
                table, name, define, ..
            } => {
                if db.schema().has_column(table, name).await? {
                    return Ok(());
                }
                db.schema().alter(table, define).await?;
                if !db.schema().has_column(table, name).await? {
                    return Err(laravel::Error::msg(format!(
                        "the definition doesn't add a column `{name}`"
                    )));
                }
                Ok(())
            }
            What::Values {
                table,
                name,
                fill,
                aside,
                ..
            } => {
                if interrupted && !exists(db, &aside.name).await? {
                    // Taking them away was interrupted before the copy was complete, so they're here.
                    return Ok(());
                }
                if let Some(fill) = fill {
                    fill(db).await?;
                }
                aside.restore_values(db, table, name).await
            }
            What::Tidy { aside } => {
                // A copy that was never finished holds the same data.
                db.schema().drop_if_exists(aside.unfinished()).await?;
                db.schema().drop_if_exists(&aside.name).await
            }
            What::Index { table, columns, unique } => {
                if has_index(db, table, columns, *unique).await? {
                    return Ok(());
                }
                db.schema()
                    .alter(table, |table| {
                        if *unique {
                            table.unique(columns);
                        } else {
                            table.index(columns);
                        }
                    })
                    .await
            }
            What::DeepJson { table, column } => deep_json::allow(db, table, column).await,
            What::Write { forward, .. } => forward(db).await,
        }
    }

    async fn take_away(&self, db: &Connection, interrupted: bool) -> laravel::Result<()> {
        match &self.what {
            What::Table { name, define, aside } => {
                if !exists(db, name).await? {
                    return Ok(());
                }
                if interrupted && !has_rows(db, name).await? {
                    // It may lack indexes, see `put`.
                    db.schema().drop(name).await?;
                    if self.adds {
                        // The next way forward creates it again.
                        return Ok(());
                    }
                    // After an upgrade a missing table means that its data was deleted, so this one is
                    // made whole and kept.
                    db.schema().create(name, define).await?;
                }
                db.schema().rename(name, &aside.name).await
            }
            What::Values { table, name, aside, .. } => aside.keep_values(db, table, name).await,
            What::Column { table, name, .. } => {
                if !db.schema().has_column(table, name).await? {
                    return Ok(());
                }
                if is_mariadb(db).await? {
                    return drop_for_good(db, table, name).await;
                }
                db.schema()
                    .alter(table, |table| {
                        table.drop_column(name.as_str());
                    })
                    .await
            }
            What::Index { table, columns, unique } => {
                if !has_index(db, table, columns, *unique).await? {
                    return Ok(());
                }
                db.schema()
                    .alter(table, |table| {
                        if *unique {
                            table.drop_unique(columns);
                        } else {
                            table.drop_index(columns);
                        }
                    })
                    .await
            }
            What::Write { back, .. } => back(db).await,
            // The rows leave with their table, and a leftover is made by setting values aside.
            // And an older version can use a column without the check.
            What::FirstRows { .. } | What::Tidy { .. } | What::DeepJson { .. } => Ok(()),
        }
    }
}

async fn has_index(db: &Connection, table: &str, columns: &[String], unique: bool) -> laravel::Result<bool> {
    let indexes = db.schema().indexes(table).await?;
    Ok(indexes
        .iter()
        .any(|index| !index.primary && index.unique == unique && index.columns == columns))
}

/// MariaDB only hides a column that is dropped, and goes on counting it. After a number of visits to an older version, it
/// says that a row can't have so many. So it makes the table again without the column, while others go on using it.
async fn drop_for_good(db: &Connection, table: &str, name: &str) -> laravel::Result<()> {
    let quote = |name: &str| quote(Driver::MariaDb, name);
    execute(
        db,
        format!("ALTER TABLE {} DROP COLUMN {}, FORCE", quote(table), quote(name)),
    )
    .await
}
