//! Copies from before an upgrade and replaced sites go after 90 days (record 0010, decision 24).
//!
//! They hold personal data, so they don't stay forever. But nothing goes that somebody could still need. All of this
//! must be true of one that is deleted:
//!
//! - It has been here for [`KEPT_FOR`], as this server has counted it. The time in its name says nothing.
//! - The site itself is whole, up to date and has content, and the [rule](earlier::rule) says that it has everything
//!   that the old one has.
//! - Another good copy or replaced site stays. The newest copy always does.
//! - No upgrade or restore is unfinished, nobody migrates, and no backup is being made.
//!
//! **How the days are counted:** a file beside the database has how long each one has been here. Only time that a server
//! was running counts, measured from one look to the next by a clock that nobody can set. What the date is says nothing,
//! and neither does the time that the server was off. So a wrong date can't make anything older, but a server that is
//! off half of the time keeps everything twice as long.
//!
//! With two servers on one database, only one of them [counts](Counting) and deletes: the one that has a lock. When it
//! stops, another one goes on.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use componentor_accounts::audit::Action;
use componentor_migrations::{Migrator, State};
use laravel::container::Inject;
use laravel::db::{self, Connection, DatabaseManager};
use laravel::str::uuid7;
use serde::{Deserialize, Serialize};

use super::earlier::{self, Fate, Seen, Why};
use super::in_use::{Deleting, Lock, deleting, lock_file, nobody_migrates};
use super::make::Partial;
use super::replaced::{self, Current, Kept};
use super::{owner, place, restore, stored, upgrade};
use crate::files::FilesOn;
use crate::migrations::SITE;

const DAY: Duration = Duration::from_hours(24);
/// How long they stay at least. What an upgrade sets aside in the database stays as long (record 0001, decision 82).
pub const KEPT_FOR: Duration = DAY.saturating_mul(90);
/// How often the time is written down. What a server ran after the last time isn't counted.
pub const EVERY: Duration = Duration::from_hours(1);
/// When one that had to stay is looked at again. That means reading all of it.
const AGAIN: Duration = DAY.saturating_mul(7);
pub(super) const AGES: &str = ".ages";
pub(super) const COUNTING: &str = ".counting";

/// The time that this server has counted, while it's the one that does.
#[derive(Debug, Default)]
pub struct Counting(Mutex<Option<Turn>>);

#[derive(Debug)]
struct Turn {
    _lock: File,
    last: Instant,
}

impl Counting {
    /// How long it's been since the last time this was asked. Nothing when another server counts, or when the disk can't
    /// lock files, so that nobody can tell.
    fn since_last(&self, database: &Path) -> io::Result<Option<Duration>> {
        let mut turn = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let now = Instant::now();
        if let Some(turn) = &mut *turn {
            return Ok(Some(now - std::mem::replace(&mut turn.last, now)));
        }
        let lock = lock_file(&place::beside(database, COUNTING))?;
        if Lock::of(lock.try_lock()) != Lock::Taken {
            return Ok(None);
        }
        *turn = Some(Turn { _lock: lock, last: now });
        Ok(Some(Duration::ZERO))
    }
}

/// How long everything has been here.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Ages {
    /// By the name of the file.
    of: BTreeMap<String, Age>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Age {
    /// Another file can get the same name.
    bytes: u64,
    /// For how many milliseconds it has been here.
    here: u64,
    /// When it's looked at next, counted in the same way.
    due: u64,
}

impl Ages {
    /// Nothing is known when the file is missing or can't be understood, so everything begins again.
    fn read(file: &Path) -> io::Result<Self> {
        match std::fs::read(file) {
            Ok(text) => Ok(serde_json::from_slice(&text).unwrap_or_default()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    /// Whole, or not at all.
    fn write(&self, file: &Path) -> io::Result<()> {
        if self.of.is_empty() {
            return place::remove(file);
        }
        let new = place::beside(file, &format!("-{}", uuid7().simple()));
        let written = (|| {
            io::Write::write_all(&mut place::private_file(&new)?, &serde_json::to_vec(self)?)?;
            std::fs::rename(&new, file)
        })();
        place::remove(&new)?;
        written
    }

    /// Everything that is here has been here for `more` time.
    fn look(&mut self, more: Duration, there: &BTreeMap<String, u64>) {
        self.of = there
            .iter()
            .map(|(name, &bytes)| {
                let age = match self.of.remove(name) {
                    Some(age) if age.bytes == bytes => Age {
                        here: age.here.saturating_add(millis(more)),
                        ..age
                    },
                    _ => Age {
                        bytes,
                        here: 0,
                        due: millis(KEPT_FOR),
                    },
                };
                (name.clone(), age)
            })
            .collect();
    }

    fn is_due(&self, name: &str) -> bool {
        self.of
            .get(name)
            .is_some_and(|age| age.here >= age.due.max(millis(KEPT_FOR)))
    }

    fn look_later(&mut self, name: &str) {
        if let Some(age) = self.of.get_mut(name) {
            age.due = age.here.saturating_add(millis(AGAIN));
        }
    }
}

fn millis(time: Duration) -> u64 {
    u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// Count the time, and delete what may go. The server does this when it starts, and once a day.
///
/// Only for SQLite. With the other databases, there are no copies of ours, and only damaged pictures were kept.
pub async fn clean_up(counting: Inject<Counting>) -> laravel::Result<()> {
    match its_turn(&counting)? {
        Some((database, more)) => clean_up_after(&database, more).await,
        None => Ok(()),
    }
}

/// Only count the time, which is done more often: many servers never run for a whole day.
pub async fn count(counting: Inject<Counting>) -> laravel::Result<()> {
    if let Some((database, more)) = its_turn(&counting)? {
        Here::look(&database, more)?;
    }
    Ok(())
}

/// The database, and how much time to add, if this is the server that counts.
fn its_turn(counting: &Counting) -> laravel::Result<Option<(PathBuf, Duration)>> {
    let Some(database) = place::sqlite_file(&db::default_connection()?) else {
        return Ok(None);
    };
    let more = counting.since_last(&database)?;
    Ok(more.map(|more| (database, more)))
}

/// Everything old that is beside the database now, and for how long it has been.
struct Here {
    folder: PathBuf,
    copies: Vec<PathBuf>,
    replaced: Vec<Kept>,
    ages: Ages,
    /// Where the ages are.
    file: PathBuf,
}

impl Here {
    fn look(database: &Path, more: Duration) -> laravel::Result<Self> {
        let folder = upgrade::folder_beside(database);
        let copies = if folder.is_dir() {
            upgrade::copies(&folder)?
        } else {
            Vec::new()
        };
        let replaced = replaced::list(database)?;
        let file = place::beside(database, AGES);
        let mut ages = Ages::read(&file)?;
        let mut there = BTreeMap::new();
        for path in copies.iter().chain(replaced.iter().map(|kept| &kept.name)) {
            // What was beside a database that was gone can be all there is.
            let bytes = path.symlink_metadata().map_or(0, |about| about.len());
            there.insert(name_of(path), bytes);
        }
        ages.look(more, &there);
        ages.write(&file)?;
        Ok(Self {
            folder,
            copies,
            replaced,
            ages,
            file,
        })
    }
}

/// [`clean_up`] when the server ran for this long since the last time. For tests, which can't wait for 90 days.
pub async fn clean_up_after(database: &Path, more: Duration) -> laravel::Result<()> {
    let Here {
        folder,
        copies,
        replaced,
        mut ages,
        file,
    } = Here::look(database, more)?;
    // The newest copy stays whatever its age, so it's no reason to read anything.
    let older = copies.split_last().map_or(&[][..], |(_, older)| older);
    let due: BTreeSet<String> = older
        .iter()
        .chain(replaced.iter().map(|kept| &kept.name))
        .map(|path| name_of(path))
        .filter(|name| ages.is_due(name))
        .collect();
    if due.is_empty() {
        return Ok(());
    }
    let Some(_quiet) = quiet(database, &folder, &copies)? else {
        return Ok(());
    };
    let manager = laravel::resolve::<DatabaseManager>().await?;
    let current = match Current::look(database, &manager).await? {
        Ok(current) => current,
        Err(problem) => {
            tracing::warn!("{problem} So no old copy of the site was deleted");
            return Ok(());
        }
    };
    let db = db::default_connection()?;
    let mut old = Old {
        db: &db,
        database,
        folder: &folder,
        current: &current,
        manager: &manager,
        copies,
        replaced,
    };
    let done = old.delete(&due, &mut ages).await;
    current.close().await;
    ages.write(&file)?;
    done
}

/// What keeps everything else away until it's dropped.
struct Quiet {
    _migrating: File,
    _deleting: Deleting,
}

/// Make sure that nothing is under way which could need an old copy. Nothing when it is, or when nobody can tell
/// because the disk has no locks.
fn quiet(database: &Path, folder: &Path, copies: &[PathBuf]) -> laravel::Result<Option<Quiet>> {
    let Some(migrating) = nobody_migrates(database)? else {
        return Ok(None);
    };
    let deleting = deleting()?;
    if matches!(deleting, Deleting::NotNow) {
        return Ok(None);
    }
    // No restore can begin while this program runs. One that was stopped has left this, and may be tried again.
    if place::beside(database, restore::RESTORING).symlink_metadata().is_ok() {
        tracing::info!("A restore was stopped halfway, so no old copy of the site is deleted");
        return Ok(None);
    }
    if upgrade::is_unfinished(folder, copies)? {
        tracing::info!("The last upgrade isn't finished, so no old copy of the site is deleted");
        return Ok(None);
    }
    Ok(Some(Quiet {
        _migrating: migrating,
        _deleting: deleting,
    }))
}

struct Old<'a> {
    db: &'a Connection,
    database: &'a Path,
    folder: &'a Path,
    current: &'a Current,
    manager: &'a DatabaseManager,
    copies: Vec<PathBuf>,
    replaced: Vec<Kept>,
}

/// Whether a site could be brought back with it.
const fn is_good(fate: &Fate) -> bool {
    matches!(fate, Fate::MayGo | Fate::IsKept(Why::HasMore(_)))
}

impl Old<'_> {
    async fn delete(&mut self, due: &BTreeSet<String>, ages: &mut Ages) -> laravel::Result<()> {
        // A newer version may have begun something that this one knows nothing of.
        let migrations = Migrator::new(self.current.db().clone(), &SITE).status().await?;
        if migrations.iter().any(|one| !one.known || one.state != State::Done) {
            return Ok(());
        }
        let safe = self.newest_good_copy().await?;
        if let Some((_, older)) = self.copies.split_last() {
            for path in older {
                let name = name_of(path);
                if !due.contains(&name) {
                    continue;
                }
                let seen = Seen::at(path)?;
                let goes = safe.as_ref().is_some_and(|safe| safe != path)
                    && !self.is_led_to(path)
                    && self.look(path).await? == Fate::MayGo
                    && Seen::at(path)? == seen;
                if goes {
                    place::remove(path)?;
                    self.write_down(path, Action::OldCopyDeleted).await?;
                } else {
                    ages.look_later(&name);
                }
            }
        }
        self.delete_replaced(due, safe.is_some(), ages).await
    }

    /// Without a good copy, the newest good one of these stays.
    async fn delete_replaced(&self, due: &BTreeSet<String>, has_copy: bool, ages: &mut Ages) -> laravel::Result<()> {
        if !self.replaced.iter().any(|kept| due.contains(&name_of(&kept.name))) {
            return Ok(());
        }
        let files = FilesOn::chosen()?;
        let is_anothers = owner::is_anothers(&files, self.database).await?;
        let mut another_stays = has_copy;
        for kept in self.replaced.iter().rev() {
            let name = name_of(&kept.name);
            if another_stays && !due.contains(&name) {
                continue;
            }
            let fate = self.current.look_at(kept, self.manager).await?;
            let goes = fate == Fate::MayGo
                && !self.is_led_to(&kept.name)
                && due.contains(&name)
                && another_stays
                && !is_anothers
                && !self.is_shared(kept).await?;
            if goes {
                replaced::remove(kept, Some(self.current), &files, self.manager).await?;
                self.write_down(&kept.name, Action::ReplacedSiteDeleted).await?;
            } else {
                // One that has only files of pictures brings nothing back.
                another_stays |= is_good(&fate) && kept.has_database();
                ages.look_later(&name);
            }
        }
        Ok(())
    }

    /// Whether another copy or replaced site is only a link to this one.
    fn is_led_to(&self, path: &Path) -> bool {
        let replaced = self.replaced.iter().map(|kept| kept.name.as_path());
        place::is_led_to(path, self.copies.iter().map(PathBuf::as_path).chain(replaced))
    }

    /// Whether pictures would go with this one that another replaced site has too. Also when that can't be read.
    async fn is_shared(&self, kept: &Kept) -> laravel::Result<bool> {
        let Some(only) = self.current.lacks(kept, self.manager).await? else {
            return Ok(false);
        };
        if only.is_empty() {
            return Ok(false);
        }
        for other in &self.replaced {
            if other.name == kept.name || !other.has_database() {
                continue;
            }
            match other.keys(self.manager).await {
                Ok(theirs) if only.iter().all(|key| !theirs.contains(key)) => {}
                _ => return Ok(true),
            }
        }
        Ok(false)
    }

    async fn newest_good_copy(&self) -> laravel::Result<Option<PathBuf>> {
        for path in self.copies.iter().rev() {
            if is_good(&self.look(path).await?) {
                return Ok(Some(path.clone()));
            }
        }
        Ok(None)
    }

    /// What the rule says about a copy, compared with the site as it is at this moment.
    async fn look(&self, path: &Path) -> laravel::Result<Fate> {
        let newer = self.current.newer(owner::id(self.database).ok()).await?;
        let scratch = Partial::begin(&self.folder.join("comparing"))?;
        earlier::look(path, &newer, self.manager, &scratch.database()).await
    }

    /// The Event log says what kind it was and when. The server's log has its name too.
    async fn write_down(&self, path: &Path, action: Action) -> laravel::Result<()> {
        let days = KEPT_FOR.as_secs() / DAY.as_secs();
        tracing::info!("Deleted `{}`, which was here for at least {days} days", path.display());
        stored::write_down(self.db, action).await
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::time::Duration;

    use super::{AGAIN, Ages, Counting, DAY, KEPT_FOR};

    /// Two servers can have clocks that differ by a day, and be started again and again.
    #[test]
    fn of_two_servers_one_counts_and_only_the_time_that_goes_by() {
        let folder = tempfile::tempdir().unwrap();
        let database = folder.path().join("database.sqlite");
        let began = std::time::Instant::now();
        let (one, other) = (Counting::default(), Counting::default());
        assert_eq!(one.since_last(&database).unwrap(), Some(Duration::ZERO));
        let mut counted = Duration::ZERO;
        for _ in 0..50 {
            assert_eq!(other.since_last(&database).unwrap(), None);
            counted += one.since_last(&database).unwrap().unwrap();
        }
        // A program that another test starts at this moment has the lock too until it runs, so it can take a while.
        let begins = |server: &Counting| loop {
            if let Some(first) = server.since_last(&database).unwrap() {
                break first;
            }
            std::thread::yield_now();
        };
        // The other goes on from when it learns that the first one has stopped, and so does each that is started.
        drop(one);
        assert_eq!(begins(&other), Duration::ZERO);
        counted += other.since_last(&database).unwrap().unwrap();
        drop(other);
        for _ in 0..50 {
            counted += begins(&Counting::default());
        }
        assert!(counted <= began.elapsed());
    }

    #[test]
    fn whatever_is_here_gets_older_and_a_new_file_begins_again() {
        let there = BTreeMap::from([("a".to_owned(), 5)]);
        let mut ages = Ages::default();
        ages.look(DAY, &there);
        assert_eq!(ages.of["a"].here, 0, "nobody knows how long it was here before");
        // Short times add up.
        for _ in 0..3 {
            ages.look(Duration::from_millis(700), &there);
        }
        assert_eq!(ages.of["a"].here, 2_100);
        ages.look(Duration::MAX, &there);
        assert_eq!(ages.of["a"].here, u64::MAX);
        ages.look(DAY, &BTreeMap::from([("a".to_owned(), 6)]));
        assert_eq!(ages.of["a"].here, 0);
        ages.look(DAY, &BTreeMap::new());
        assert!(ages.of.is_empty());
    }

    #[test]
    fn one_that_had_to_stay_is_looked_at_again_a_week_later() {
        let there = BTreeMap::from([("a".to_owned(), 5)]);
        let mut ages = Ages::default();
        let pass = |ages: &mut Ages, days: u64| {
            for _ in 0..days {
                ages.look(DAY, &there);
            }
        };
        pass(&mut ages, 1);
        let days = |time: Duration| time.as_secs() / DAY.as_secs();
        pass(&mut ages, days(KEPT_FOR) - 1);
        assert!(!ages.is_due("a"));
        pass(&mut ages, 1);
        assert!(ages.is_due("a"));
        ages.look_later("a");
        pass(&mut ages, days(AGAIN) - 1);
        assert!(!ages.is_due("a"));
        pass(&mut ages, 1);
        assert!(ages.is_due("a"));
    }

    /// A file that somebody changed, or half of one, must not make anything older.
    #[test]
    fn ages_that_can_t_be_read_begin_again() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("ages");
        assert_eq!(Ages::read(&file).unwrap(), Ages::default());
        for text in [
            "",
            "{\"of\":1",
            "[]",
            "{\"of\":{\"a\":{\"bytes\":1,\"here\":-1,\"due\":0}}}",
        ] {
            std::fs::write(&file, text).unwrap();
            assert_eq!(Ages::read(&file).unwrap(), Ages::default(), "{text}");
        }
        let mut ages = Ages::default();
        ages.look(DAY, &BTreeMap::from([("a".to_owned(), 5)]));
        ages.write(&file).unwrap();
        assert_eq!(Ages::read(&file).unwrap(), ages);
        ages.look(DAY, &BTreeMap::new());
        ages.write(&file).unwrap();
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
    }
}
