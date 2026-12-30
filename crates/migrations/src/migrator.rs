use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::time::Duration;

use laravel::db::{Connection, DatabaseError, Driver};

use crate::aside::{Aside, exists};
use crate::copies::{HOW_TO_SAY_IT, KeepCopy};
use crate::kept::{self, Kept};
use crate::lock::{self, Lock};
use crate::operation::Operation;
use crate::records::{Record, Records, count};
use crate::release::Release;
use crate::sequence::{Listed, Sequence};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Back,
}

/// What a run would do, in order. Making one changes nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub direction: Direction,
    pub migrations: Vec<Planned>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Planned {
    pub name: String,
    pub release: Release,
    /// An earlier run stopped in the middle of it, and this one continues there.
    pub halfway: bool,
    /// What an earlier way back set aside, and was deleted since. This run makes it anew: a table with
    /// its first rows at most, and a column with what the migration fills in.
    pub starts_over: Vec<String>,
    /// What an upgrade removes, such as `table tags`. It's set aside for 90 days.
    pub removes: Vec<String>,
    /// What the migration removed and going back can't restore, because its data was deleted. A table
    /// comes back empty, and a column with its default in every row.
    pub lost: Vec<String>,
    /// Whether the migration's own function for the way back runs after such a loss, and so may miss
    /// what it reads.
    pub may_miss_data: bool,
}

impl Plan {
    /// Everything that going back can't restore: the migration that removed it, and what it is.
    pub fn lost(&self) -> impl Iterator<Item = (&str, &str)> {
        self.migrations
            .iter()
            .flat_map(|planned| planned.lost.iter().map(|what| (planned.name.as_str(), what.as_str())))
    }
}

/// Something that is set aside, until a run in the other direction puts it back or its time is up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetAside {
    /// What it was, such as `table posts` or `column posts.subtitle`.
    pub what: String,
    /// The migration that was undone, or that removed it.
    pub migration: String,
    /// `Back` when going back set it aside, and the next upgrade puts it back. `Forward` when an upgrade
    /// removed it, and going back needs it.
    pub by: Direction,
    /// The table it waits in.
    pub table: String,
    /// When it goes, in seconds since 1970. `None` when nobody wrote down when it was set aside: then its
    /// days start when the app next runs.
    pub until: Option<i64>,
}

/// Where a migration is, for a list of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub name: String,
    pub release: Release,
    pub state: State,
    /// Whether this program has the migration. If not, a newer one ran it.
    pub known: bool,
    /// What the migration removed and going back can't restore any more. See [`Planned::lost`].
    pub lost: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Pending,
    /// Stopped after some of its changes, which happens only on MySQL and MariaDB.
    Halfway {
        finished: i64,
        of: i64,
    },
    Done,
}

impl State {
    fn of(record: Option<&Record>) -> Self {
        match record {
            None => Self::Pending,
            Some(record) if record.is_done() => Self::Done,
            Some(record) => Self::Halfway {
                finished: record.finished,
                of: record.operations,
            },
        }
    }
}

/// Runs one sequence on one database.
#[derive(Debug)]
pub struct Migrator<'a> {
    db: Connection,
    sequence: &'a Sequence,
    copies: Option<Copies<'a>>,
}

#[derive(Clone, Copy, Debug)]
struct Copies<'a> {
    keep: &'a dyn KeepCopy,
    /// A person says that there is one, so none is made.
    exists: bool,
}

type Known = BTreeMap<String, Record>;

impl<'a> Migrator<'a> {
    #[must_use]
    pub const fn new(db: Connection, sequence: &'a Sequence) -> Self {
        Self {
            db,
            sequence,
            copies: None,
        }
    }

    /// Make sure of a copy of the database before anything changes. `exists` is whether a person has said that
    /// they have one. Then none is made, so that somebody whose disk is full can go on.
    #[must_use]
    pub const fn keeping(mut self, keep: &'a dyn KeepCopy, exists: bool) -> Self {
        self.copies = Some(Copies { keep, exists });
        self
    }

    /// The release that the database is at: the latest one with a migration that has run. `None` for a new database.
    ///
    /// # Errors
    ///
    /// Fails when the database can't be read.
    pub async fn release(&self) -> laravel::Result<Option<Release>> {
        Ok(newest(&self.read().await?))
    }

    /// What [`forward`](Self::forward) would do.
    ///
    /// # Errors
    ///
    /// Fails when `forward` would refuse to begin, or the database can't be read.
    pub async fn plan_forward(&self, to: Option<Release>) -> laravel::Result<Plan> {
        self.plan(Direction::Forward, to, &self.read().await?, &self.data().await?)
    }

    /// What [`back`](Self::back) would do.
    ///
    /// # Errors
    ///
    /// Fails when `back` would refuse to begin, or the database can't be read.
    pub async fn plan_back(&self, to: Release) -> laravel::Result<Plan> {
        self.plan(Direction::Back, Some(to), &self.read().await?, &self.data().await?)
    }

    /// Run every migration that hasn't run, in order, up to and including the release `to`. Returns
    /// what ran. `say` hears what is happening.
    ///
    /// If another program is migrating the database, this waits for it, and then runs what is left.
    ///
    /// # Errors
    ///
    /// Fails when a migration fails, which the error explains, or when a newer program has changed
    /// the database so that this one can't use it.
    pub async fn forward(&self, to: Option<Release>, say: &mut (dyn FnMut(&str) + Send)) -> laravel::Result<Plan> {
        self.run(Direction::Forward, to, None, say).await
    }

    /// Undo every migration that belongs to a later release than `to`, the last one first. Returns
    /// what was undone.
    ///
    /// # Errors
    ///
    /// Fails when a way back fails, which the error explains, or when a newer program ran migrations
    /// that this one doesn't know. Also fails, before it changes anything, when data that the way back
    /// needs was deleted. [`back_without_data`](Self::back_without_data) goes on all the same.
    pub async fn back(&self, to: Release, say: &mut (dyn FnMut(&str) + Send)) -> laravel::Result<Plan> {
        self.run(Direction::Back, Some(to), None, say).await
    }

    /// [`back`](Self::back), also without the data that `accepted` says is [`lost`](Planned::lost). Those
    /// tables come back empty, and those columns with their default.
    ///
    /// # Errors
    ///
    /// Fails when `back` would, and when more is lost than `accepted` says.
    pub async fn back_without_data(
        &self,
        to: Release,
        accepted: &Plan,
        say: &mut (dyn FnMut(&str) + Send),
    ) -> laravel::Result<Plan> {
        self.run(Direction::Back, Some(to), Some(accepted), say).await
    }

    /// Every migration, in order. Those that only a newer program knows come last.
    ///
    /// # Errors
    ///
    /// Fails when the database can't be read.
    pub async fn status(&self) -> laravel::Result<Vec<Status>> {
        let records = self.read().await?;
        let data = self.data().await?;
        let ours = self.sequence.migrations().map(|migration| Status {
            name: migration.name.to_owned(),
            release: migration.release,
            state: State::of(records.get(migration.name)),
            known: true,
            lost: records.get(migration.name).map_or_else(Vec::new, |record| {
                let operations = migration.operations(self.sequence);
                let lost = operations
                    .iter()
                    .enumerate()
                    .filter_map(|(index, operation)| data.lost(index, operation, record));
                lost.map(|(_, what)| what).collect()
            }),
        });
        let newer = self.unknown(&records).map(|(name, record)| Status {
            name: name.clone(),
            release: record.release,
            state: State::of(Some(record)),
            known: false,
            lost: Vec::new(),
        });
        Ok(ours.chain(newer).collect())
    }

    /// What is set aside and still there, the first to go first. That includes what other
    /// sequences and newer programs set aside, if its time is known.
    ///
    /// # Errors
    ///
    /// Fails when the database can't be read.
    pub async fn set_aside(&self) -> laravel::Result<Vec<SetAside>> {
        let records = self.read().await?;
        let tables = kept::tables(&self.db).await?;
        let known = kept::read(&self.db).await?;
        let mut found: Vec<SetAside> = known
            .iter()
            .filter(|kept| kept.deleted.is_none() && tables.contains(&kept.name))
            .map(|kept| SetAside {
                what: kept.what.clone(),
                migration: kept.migration.clone(),
                table: kept.name.clone(),
                by: kept.by,
                until: Some(kept.until()),
            })
            .collect();
        found.sort_by_key(|set_aside| set_aside.until);
        found.extend(
            self.without_a_time(&records, &tables, &known, 0)
                .into_iter()
                .map(|kept| SetAside {
                    what: kept.what,
                    migration: kept.migration,
                    table: kept.name,
                    by: kept.by,
                    until: None,
                }),
        );
        Ok(found)
    }

    /// Delete what going back set aside 30 days ago or more, and what an upgrade set aside 90 days ago or
    /// more. Returns what was deleted, such as `table posts`. What has no time yet gets the present one.
    ///
    /// Any number of copies can do this at once: one works, and the others return at once. Nothing is
    /// deleted while the database is being migrated, or while a migration has stopped halfway.
    ///
    /// Only a table that this crate made and wrote down can be deleted.
    ///
    /// # Errors
    ///
    /// Fails when the database can't be read or changed. The next call goes on.
    pub async fn clean_up(&self) -> laravel::Result<Vec<String>> {
        if !self.has_something_to_clean().await? {
            return Ok(Vec::new());
        }
        let Some(mut lock) = Lock::try_take(&self.db).await? else {
            return Ok(Vec::new());
        };
        let cleaned = self.clean_up_locked(&mut lock).await;
        let released = lock.release().await;
        let cleaned = cleaned?;
        released?;
        Ok(cleaned.into_iter().map(|kept| kept.what).collect())
    }

    async fn has_something_to_clean(&self) -> laravel::Result<bool> {
        let records = self.read().await?;
        let tables = kept::tables(&self.db).await?;
        let known = kept::read(&self.db).await?;
        let now = kept::now(&self.db).await?;
        let due = |kept: &Kept| match kept.deleted {
            Some(_) => tables.contains(&kept.name),
            None => kept.until() <= now || !tables.contains(&kept.name),
        };
        Ok(known.iter().any(due) || !self.without_a_time(&records, &tables, &known, now).is_empty())
    }

    async fn clean_up_locked(&self, lock: &mut Lock) -> laravel::Result<Vec<Kept>> {
        // Only now is it certain that nobody else is migrating.
        if kept::is_halfway(&self.db).await? {
            return Ok(Vec::new());
        }
        let records = self.read().await?;
        let tables = kept::tables(&self.db).await?;
        let known = kept::read(&self.db).await?;
        let now = kept::now(&self.db).await?;
        kept::prepare(&self.db).await?;
        for kept in self.without_a_time(&records, &tables, &known, now) {
            kept::note(&self.db, &kept).await?;
        }
        for kept in &known {
            // A program stopped between writing the time and setting the data aside.
            if kept.deleted.is_none() && !tables.contains(&kept.name) {
                kept::forget(&self.db, &kept.name).await?;
            }
        }
        lock.check().await?;
        kept::mark(&self.db, now).await?;
        kept::sweep(&self.db).await
    }

    /// What was set aside before times were written down. Only what this program's own migrations set
    /// aside is certain to be ours: on the way back by one that isn't in place, and by an upgrade if it is.
    fn without_a_time(&self, records: &Known, tables: &BTreeSet<String>, known: &[Kept], now: i64) -> Vec<Kept> {
        let mut found = Vec::new();
        if tables.is_empty() {
            return found;
        }
        for migration in self.sequence.migrations() {
            let by = match records.get(migration.name) {
                None => Direction::Back,
                Some(record) if record.is_done() => Direction::Forward,
                // Where its data belongs is only certain when it's finished or undone.
                Some(_) => continue,
            };
            for operation in migration.operations(self.sequence) {
                if let Some((aside, what)) = operation.sets_aside(by == Direction::Forward)
                    && tables.contains(&aside.name)
                    && !known.iter().any(|kept| kept.name == aside.name)
                {
                    found.push(kept::kept(aside, self.sequence.name, migration.name, what, by, now));
                }
            }
        }
        found
    }

    /// Why this program is too old for the database, or `None` when it can use it.
    ///
    /// # Errors
    ///
    /// Fails when the database can't be read.
    pub async fn too_old(&self) -> laravel::Result<Option<String>> {
        Ok(self.too_old_for(&self.read().await?))
    }

    async fn read(&self) -> laravel::Result<Known> {
        lock::open(&self.db).await?;
        self.records().read(self.sequence).await
    }

    async fn data(&self) -> laravel::Result<Data> {
        Ok(Data {
            known: kept::read(&self.db).await?,
            tables: kept::all_tables(&self.db).await?,
        })
    }

    const fn records(&self) -> Records<'_> {
        Records {
            db: &self.db,
            sequence: self.sequence.name,
        }
    }

    /// The migrations of a newer program.
    fn unknown<'r>(&self, records: &'r Known) -> impl Iterator<Item = (&'r String, &'r Record)> {
        records.iter().filter(|(name, _)| self.sequence.find(name).is_none())
    }

    fn too_old_for(&self, records: &Known) -> Option<String> {
        let program = self.sequence.program;
        let needed = self.unknown(records).map(|(_, record)| record.usable_from).max()?;
        let newest = self.unknown(records).map(|(_, record)| record.release).max()?;
        (program < needed).then(|| {
            format!(
                "This program is version {program}, but version {newest} has changed the database, which now needs \
                 version {needed} or newer. Start a newer version, or run `migrate:back {program}` with version \
                 {newest} first."
            )
        })
    }

    fn plan(&self, direction: Direction, to: Option<Release>, records: &Known, data: &Data) -> laravel::Result<Plan> {
        let within = |release: Release| to.is_none_or(|to| release <= to);
        let mut chosen: Vec<Listed> = match direction {
            Direction::Forward => {
                if let Some(problem) = self.too_old_for(records) {
                    return Err(laravel::Error::msg(problem));
                }
                self.sequence
                    .migrations()
                    .filter(|migration| within(migration.release))
                    .filter(|migration| !records.get(migration.name).is_some_and(Record::is_done))
                    .collect()
            }
            Direction::Back => {
                if let Some((name, record)) = self.unknown(records).find(|(_, record)| !within(record.release)) {
                    return Err(laravel::Error::msg(format!(
                        "Only the version that ran a migration can undo it. Use version {} or newer to undo `{name}`.",
                        record.release
                    )));
                }
                self.sequence
                    .migrations()
                    .filter(|migration| !within(migration.release) && records.contains_key(migration.name))
                    .collect()
            }
        };
        if direction == Direction::Back {
            chosen.reverse();
        }

        let halfway = |name: &str| records.get(name).is_some_and(|record| !record.is_done());
        // A run that leaves one of these alone would seem to succeed on a database that isn't whole.
        if let Some((name, record)) = records
            .iter()
            .find(|(name, _)| halfway(name) && !chosen.iter().any(|migration| migration.name == *name))
        {
            let release = record.release;
            return Err(laravel::Error::msg(format!(
                "`{name}` stopped halfway. Finish it first with `migrate`, using version {release} or newer, or undo \
                 it by going back to a release before {release}."
            )));
        }
        // An earlier way back may have gone on without data, and stopped at a release between.
        let mut misses_data = self.sequence.migrations().any(|migration| {
            !records.contains_key(migration.name)
                && data.deleted(self.sequence, &migration, Direction::Forward).count() > 0
        });
        let mut migrations = Vec::new();
        for migration in &chosen {
            let mut planned = Planned {
                name: migration.name.to_owned(),
                release: migration.release,
                halfway: halfway(migration.name),
                starts_over: Vec::new(),
                removes: Vec::new(),
                lost: Vec::new(),
                may_miss_data: false,
            };
            let operations = migration.operations(self.sequence);
            match (direction, records.get(migration.name)) {
                (Direction::Back, Some(record)) => {
                    for (index, operation) in operations.iter().enumerate().rev() {
                        if let Some((_, what)) = data.lost(index, operation, record) {
                            planned.lost.push(what);
                            misses_data = true;
                        }
                        let undone = record.is_done() || count(index) < record.finished;
                        planned.may_miss_data |= misses_data && undone && operation.is_write();
                    }
                }
                _ => {
                    planned.starts_over = data
                        .deleted(self.sequence, migration, Direction::Back)
                        .map(|kept| kept.what.clone())
                        .collect();
                    planned.removes = operations
                        .iter()
                        .filter_map(|operation| operation.sets_aside(true))
                        .map(|(_, what)| what)
                        .collect();
                }
            }
            migrations.push(planned);
        }
        Ok(Plan { direction, migrations })
    }

    async fn run(
        &self,
        direction: Direction,
        to: Option<Release>,
        accepted: Option<&Plan>,
        say: &mut (dyn FnMut(&str) + Send),
    ) -> laravel::Result<Plan> {
        let mut lock = Lock::take(&self.db, || {
            say("Another program is migrating this database. Waiting for it to finish...");
        })
        .await?;
        let ran = self.run_locked(&mut lock, direction, to, accepted, say).await;
        let released = lock.release().await;
        let ran = ran?;
        released?;
        Ok(ran)
    }

    /// [`forward`](Self::forward) to the latest release, for a database that nobody else can be using.
    pub(crate) async fn forward_alone(&self) -> laravel::Result<Plan> {
        self.run_locked(&mut Lock::Alone, Direction::Forward, None, None, &mut |_| {})
            .await
    }

    async fn run_locked(
        &self,
        lock: &mut Lock,
        direction: Direction,
        to: Option<Release>,
        accepted: Option<&Plan>,
        say: &mut (dyn FnMut(&str) + Send),
    ) -> laravel::Result<Plan> {
        // Only now is it certain that nobody else changes the records.
        let mut records = self.read().await?;
        // A clean-up may have stopped between deciding and deleting.
        kept::sweep(&self.db).await?;
        let data = self.data().await?;
        let plan = self.plan(direction, to, &records, &data)?;
        refuse_to_lose(&plan, accepted)?;
        if let Some(copies) = self.copies
            && !plan.migrations.is_empty()
        {
            if copies.exists {
                say("Making no copy of the database, because you said that you have one.");
            } else if let Some(why) = copies.keep.needs_word(&self.db).await? {
                return Err(laravel::Error::msg(format!("{why} {HOW_TO_SAY_IT}")));
            } else {
                copies.keep.make(&self.db, newest(&records), say).await?;
            }
        }
        self.records().prepare(self.sequence).await?;
        // The table is there only once something is set aside, which going back nearly always does.
        if match direction {
            Direction::Forward => plan.migrations.iter().any(|planned| !planned.removes.is_empty()),
            Direction::Back => !plan.migrations.is_empty(),
        } {
            kept::prepare(&self.db).await?;
        }
        let keeps = exists(&self.db, kept::TABLE).await?;
        // Everything that one run sets aside goes at the same time too.
        let now = kept::now(&self.db).await?;
        for planned in &plan.migrations {
            let name = &planned.name;
            let migration = self.sequence.find(name).expect("a plan holds only our migrations");
            say(&match direction {
                Direction::Forward => format!("Migrating `{name}`..."),
                Direction::Back => format!("Undoing `{name}`..."),
            });
            if !planned.starts_over.is_empty() {
                say(&format!(
                    "What it had set aside was deleted after {} days, so it starts over: {}.",
                    kept::days(Direction::Back),
                    planned.starts_over.join(", ")
                ));
            }
            let operations = migration.operations(self.sequence);
            if !planned.lost.is_empty() {
                say(&format!(
                    "The data of these was deleted, so they come back without it: {}.",
                    planned.lost.join(", ")
                ));
                self.note_loss(&migration, &operations, &records, &data, now).await?;
            }
            let mut walk = Walk {
                records: self.records(),
                name,
                record: records.remove(name).unwrap_or(Record {
                    release: migration.release,
                    usable_from: migration.usable_from,
                    operations: count(operations.len()),
                    finished: 0,
                    underway: false,
                    is_written: false,
                }),
                operations,
                lock,
                now,
                keeps,
            };
            if let Err(error) = walk.run(&self.db, direction).await {
                let advice = self.advice(&migration, direction, &walk.record, !planned.lost.is_empty());
                return Err(error.context(format!("migration `{name}` failed. {advice}\nWhat went wrong")));
            }
        }
        // Not when a newer version has begun something here that this one doesn't know: that isn't over yet.
        if let (Some(copies), Direction::Forward, None) = (self.copies, direction, to)
            && !plan.migrations.is_empty()
            && self.unknown(&records).next().is_none()
        {
            copies.keep.finished(&self.db).await?;
        }
        Ok(plan)
    }

    /// Write down what going back can't restore, also when nobody had written its time down. It must be
    /// known until the way back is finished, even if this run stops, for the functions that ask.
    async fn note_loss(
        &self,
        migration: &Listed,
        operations: &[Operation],
        records: &Known,
        data: &Data,
        now: i64,
    ) -> laravel::Result<()> {
        let Some(record) = records.get(migration.name) else {
            return Ok(());
        };
        for (index, operation) in operations.iter().enumerate() {
            if let Some((aside, what)) = data.lost(index, operation, record)
                && !data.is_deleted(&aside.name)
            {
                let mut kept = kept::kept(aside, self.sequence.name, migration.name, what, Direction::Forward, now);
                kept.deleted = Some(now);
                kept::note(&self.db, &kept).await?;
            }
        }
        Ok(())
    }

    /// What state a failure left, and what to do about it.
    fn advice(&self, migration: &Listed, direction: Direction, record: &Record, data_was_lost: bool) -> String {
        let nothing = if data_was_lost { "nothing more" } else { "nothing" };
        let again = "Fix what went wrong and run the same command again";
        if commits_each_change(self.db.driver()) {
            let before = self.sequence.migrations().map(|other| other.release);
            let undo = match before.filter(|release| *release < migration.release).max() {
                Some(before) if direction == Direction::Forward => {
                    format!(", or undo it with `migrate:back {before}`")
                }
                _ => String::new(),
            };
            format!(
                "It stopped with {} of {} changes in place, and {nothing} is lost. {again}: it continues from there{undo}.",
                record.finished, record.operations
            )
        } else {
            format!("None of its changes were kept. {again}.")
        }
    }
}

fn newest(records: &Known) -> Option<Release> {
    records.values().map(|record| record.release).max()
}

/// What is known about data that was set aside.
struct Data {
    known: Vec<Kept>,
    /// Every table in the database.
    tables: BTreeSet<String>,
}

impl Data {
    fn is_deleted(&self, aside: &str) -> bool {
        self.known
            .iter()
            .any(|kept| kept.name == aside && kept.deleted.is_some())
    }

    /// What this change removed, if its data isn't there any more. Whether the data is there decides, not
    /// whether anybody wrote down that it was deleted.
    fn lost<'o>(&self, index: usize, operation: &'o Operation, record: &Record) -> Option<(&'o Aside, String)> {
        let (aside, what) = operation.sets_aside(true)?;
        let index = count(index);
        let removed = record.is_done()
            || index < record.finished
            || (record.underway && index == record.finished && operation.is_away(&self.tables));
        let waits = self.tables.contains(&aside.name) && !self.is_deleted(&aside.name);
        (removed && !waits).then_some((aside, what))
    }

    /// What `migration` set aside in the direction `by`, and was deleted.
    fn deleted<'d>(&'d self, sequence: &Sequence, migration: &Listed, by: Direction) -> impl Iterator<Item = &'d Kept> {
        let (sequence, name) = (sequence.name, migration.name);
        self.known.iter().filter(move |kept| {
            kept.by == by && kept.deleted.is_some() && kept.sequence == sequence && kept.migration == name
        })
    }
}

/// Fail if `plan` can't restore something that isn't in `accepted`.
fn refuse_to_lose(plan: &Plan, accepted: Option<&Plan>) -> laravel::Result<()> {
    let accepted: BTreeSet<_> = accepted.into_iter().flat_map(Plan::lost).collect();
    let refused: Vec<_> = plan
        .lost()
        .filter(|lost| !accepted.contains(lost))
        .map(|(migration, what)| format!("{what} (removed by `{migration}`)"))
        .collect();
    if refused.is_empty() {
        return Ok(());
    }
    Err(laravel::Error::msg(format!(
        "Going back can't restore this, because its data was deleted: {}. Nothing was changed. See `migrate:back --plan`. \
         To go back all the same, with empty tables and with the default in every row of a column, add \
         `--without-data`. Only a backup from before the data was deleted still has it.",
        refused.join(", ")
    )))
}

/// MySQL and MariaDB commit at every change to a table, so a migration can't be one transaction.
const fn commits_each_change(driver: Driver) -> bool {
    matches!(driver, Driver::MySql | Driver::MariaDb)
}

/// How often a table that others use is asked for, and how long they get in between. In all, that is at least ten minutes,
/// as somebody else's copy of the database may take.
const TURNS: u32 = 600;
const BETWEEN_TURNS: Duration = Duration::from_secs(1);

/// Whether PostgreSQL says that others have a table, or that this and another one waited for each other.
fn is_taken(error: &laravel::Error) -> bool {
    let server = error
        .downcast_ref::<DatabaseError>()
        .and_then(DatabaseError::as_server_error);
    server.is_some_and(|server| matches!(server.code.as_deref(), Some("55P03" | "40P01")))
}

/// One migration on its way forward or back.
struct Walk<'a> {
    records: Records<'a>,
    name: &'a str,
    operations: Vec<Operation>,
    record: Record,
    lock: &'a mut Lock,
    /// When the run began, for what it sets aside.
    now: i64,
    /// Whether there is a table of what was set aside.
    keeps: bool,
}

impl fmt::Debug for Walk<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Walk").field("name", &self.name).finish_non_exhaustive()
    }
}

impl Walk<'_> {
    async fn run(&mut self, db: &Connection, direction: Direction) -> laravel::Result<()> {
        let operations = count(self.operations.len());
        if self.record.is_done() {
            // Later versions of this crate may count the same changes in another way.
            self.record.finished = operations;
        } else if self.record.operations != operations {
            return Err(laravel::Error::msg(
                "it was changed after it began, so it can't continue. Use the version that began it",
            ));
        }
        self.record.operations = operations;

        match db.driver() {
            Driver::MySql | Driver::MariaDb => self.walk(db, direction).await,
            Driver::Postgres => self.walk_between_others(db, direction).await,
            // SQLite changes some columns by building the table again, which references to it would stop.
            Driver::Sqlite => {
                db.schema()
                    .without_foreign_key_constraints(async |_| self.walk(db, direction).await)
                    .await
            }
        }
    }

    /// One transaction, for PostgreSQL. A change of a table waits for everybody who uses it, and whoever comes after waits
    /// behind it. The site may be running, so this gives up soon, lets them all go first, and begins again. It gives up
    /// before PostgreSQL looks for circles of waiting, so nobody else's work is cut off for this.
    async fn walk_between_others(&mut self, db: &Connection, direction: Direction) -> laravel::Result<()> {
        let before = self.record.clone();
        let mut tries = 0;
        loop {
            let done = db.transaction(async |_| {
                db.query("SET LOCAL lock_timeout = '800ms'").statement().await?;
                self.walk(db, direction).await
            });
            let Err(error) = done.await else { return Ok(()) };
            tries += 1;
            if tries == TURNS || !is_taken(&error) {
                return Err(error);
            }
            self.record = before.clone();
            tokio::time::sleep(BETWEEN_TURNS).await;
        }
    }

    async fn walk(&mut self, db: &Connection, direction: Direction) -> laravel::Result<()> {
        let forward = direction == Direction::Forward;
        while let Some(next) = self.next(forward) {
            self.lock.check().await?;
            self.change(db, next, forward).await?;
        }
        self.lock.check().await?;
        if forward {
            self.records.save(self.name, &self.record).await
        } else {
            self.records.forget(self.name).await
        }
    }

    /// The change to make next. One that is underway comes first in either direction.
    fn next(&self, forward: bool) -> Option<i64> {
        let Record {
            finished,
            operations,
            underway,
            ..
        } = self.record;
        if forward {
            (finished < operations).then_some(finished)
        } else if underway {
            Some(finished)
        } else {
            (finished > 0).then(|| finished - 1)
        }
    }

    async fn change(&mut self, db: &Connection, index: i64, forward: bool) -> laravel::Result<()> {
        let operation = &self.operations[usize::try_from(index)?];
        let interrupted = self.record.underway;
        let mut after = Record {
            finished: if forward { index + 1 } else { index },
            underway: false,
            ..self.record.clone()
        };
        if operation.only_writes(forward) {
            // The rows and the record of them are one transaction, so this is never half done.
            db.transaction(async |_| {
                // MySQL and MariaDB end the savepoint, and so this fails, if the function changes a table.
                db.transaction(async |_| operation.run(db, forward, interrupted).await)
                    .await?;
                self.records.save(self.name, &after).await
            })
            .await?;
        } else {
            if !interrupted {
                operation.check(db, forward).await?;
                self.record.finished = index;
                self.record.underway = true;
                self.records.save(self.name, &self.record).await?;
                after.is_written = true;
            }
            if let Some((aside, what)) = operation.sets_aside(forward) {
                let by = if forward { Direction::Forward } else { Direction::Back };
                let kept = kept::kept(aside, self.records.sequence, self.name, what, by, self.now);
                kept::note(db, &kept).await?;
            }
            operation.run(db, forward, interrupted).await?;
            if self.keeps
                && let Some(aside) = operation.puts_back(forward)
            {
                if forward {
                    kept::forget(db, &aside.name).await?;
                } else {
                    kept::forget_the_time(db, &aside.name).await?;
                }
            }
            self.records.save(self.name, &after).await?;
        }
        after.is_written = true;
        self.record = after;
        Ok(())
    }
}

#[cfg(test)]
#[path = "migrator_tests.rs"]
mod tests;
