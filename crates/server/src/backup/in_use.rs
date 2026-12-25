//! Who uses the database of a SQLite site right now (record 0010, decision 9).
//!
//! Each program holds a lock on a file beside the database for as long as it runs. The operating system gives it back
//! when the program ends, however it ends. Restoring needs the lock for itself, so it can't begin while the site runs,
//! and nothing can start until it's done.
//!
//! Some disks, mostly shared ones, can't lock files. Everything works there too, but the person must know whether the
//! site is stopped, and is told so.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use laravel::db;

use super::place::{MIGRATING, beside, remove_database, sqlite_file};
use super::restore::RESTORING;

pub(super) const IN_USE: &str = ".in-use";
pub(super) const BACKING_UP: &str = ".backing-up";

/// The lock of this program.
#[derive(Debug, Default)]
pub struct InUse(Mutex<Option<File>>);

impl InUse {
    /// Say that this program uses the database. Fails when another one is putting a backup in its place.
    pub fn begin(&self, database: &Path) -> laravel::Result<()> {
        let file = match lock_file(&beside(database, IN_USE)) {
            Ok(file) => file,
            Err(error) => {
                // Then the database can't be opened or written either, and what needs it says so.
                tracing::debug!(%error, "couldn't say that the database is in use");
                return Ok(());
            }
        };
        match Lock::of(file.try_lock_shared()) {
            Lock::Taken => {
                forget_stopped_restore(database);
                *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(file);
                Ok(())
            }
            Lock::Refused => Err(laravel::Error::msg(
                "A backup is being restored to this site. Start again when that is done.",
            )),
            Lock::Impossible => {
                tracing::warn!("This disk can't lock files. Stop the site yourself before you restore a backup");
                Ok(())
            }
        }
    }

    /// Take the database for this program alone, until the file is dropped.
    pub fn alone(&self, database: &Path) -> laravel::Result<Alone> {
        drop(self.0.lock().unwrap_or_else(PoisonError::into_inner).take());
        let file = lock_file(&beside(database, IN_USE))?;
        Ok(match Lock::of(file.try_lock()) {
            Lock::Taken => Alone::Yes(file),
            Lock::Refused => Alone::No,
            Lock::Impossible => Alone::NobodyKnows,
        })
    }
}

/// Remove the database that a restore left when it was killed. It has everything of a site in it.
///
/// Only a restore makes one, and only while it has the database for itself. So whoever shares the lock knows that this
/// one is nobody's, and that no other can begin. Several that start at once may all remove it.
fn forget_stopped_restore(database: &Path) {
    let left = beside(database, RESTORING);
    if left.symlink_metadata().is_err() {
        return;
    }
    match remove_database(&left) {
        Ok(()) => tracing::info!("Removed `{}`, which a restore left that was stopped", left.display()),
        Err(error) => tracing::warn!(%error, "couldn't remove `{}`, which a stopped restore left", left.display()),
    }
}

/// Whether this is the only program that uses the database.
#[derive(Debug)]
pub enum Alone {
    /// Until the file is dropped.
    Yes(File),
    No,
    /// The disk can't lock files, so a person must know.
    NobodyKnows,
}

/// What came of asking for a lock without waiting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Lock {
    Taken,
    /// Another program has it.
    Refused,
    /// This disk has no locks.
    Impossible,
}

impl Lock {
    pub fn of(asked: Result<(), TryLockError>) -> Self {
        match asked {
            Ok(()) => Self::Taken,
            Err(TryLockError::WouldBlock) => Self::Refused,
            Err(TryLockError::Error(error)) => {
                tracing::debug!(%error, "this disk can't lock files");
                Self::Impossible
            }
        }
    }
}

/// It's empty, so anybody may read it. That is enough to lock it, also when somebody else made it.
pub(super) fn lock_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    let opened = options.create(true).truncate(false).read(true).write(true).open(path);
    match opened {
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => File::open(path),
        opened => opened,
    }
}

/// Keep all files of pictures where they are until the lock is dropped. Waits for whoever is deleting some, and for
/// another backup. Those who delete share the lock, so that they never stand in each other's way.
///
/// Nothing on a disk without locks. Then a picture can be deleted meanwhile, and the backup says that it's missing.
pub async fn keep_pictures(database: &Path) -> laravel::Result<Option<File>> {
    let file = lock_file(&beside(database, BACKING_UP))?;
    Ok(tokio::task::spawn_blocking(move || match file.lock() {
        Ok(()) => Some(file),
        Err(error) => {
            tracing::warn!(%error, "This disk can't lock files, so pictures can be deleted while they're backed up");
            None
        }
    })
    .await?)
}

/// Whether files of pictures may be deleted now.
#[derive(Debug)]
pub enum Deleting {
    /// Until this is dropped.
    Allowed(#[allow(dead_code, reason = "the lock lasts as long as the file is open")] Option<File>),
    /// A backup is being made, which needs them.
    NotNow,
}

/// Ask before deleting files of pictures. What isn't deleted now is deleted by the next clean-up.
pub fn deleting() -> laravel::Result<Deleting> {
    let Some(database) = sqlite_file(&db::default_connection()?) else {
        // Such a database can have several servers, and a lock on this one says nothing about the others. A backup
        // of its pictures looks again whether one that is gone is still used.
        return Ok(Deleting::Allowed(None));
    };
    let file = lock_file(&beside(&database, BACKING_UP))?;
    Ok(match Lock::of(file.try_lock_shared()) {
        Lock::Taken => Deleting::Allowed(Some(file)),
        Lock::Refused => Deleting::NotNow,
        Lock::Impossible => Deleting::Allowed(None),
    })
}

/// Keep everybody from migrating this database until the file is dropped. Nothing when somebody does, or when the disk
/// can't lock files, so that nobody can tell.
pub(super) fn nobody_migrates(database: &Path) -> laravel::Result<Option<File>> {
    let file = lock_file(&beside(database, MIGRATING))?;
    Ok((Lock::of(file.try_lock()) == Lock::Taken).then_some(file))
}

/// Whether another program has a database open, by the locks that SQLite itself takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Others {
    No,
    Yes,
    /// The disk doesn't say.
    NobodyKnows,
}

/// Ask for SQLite's locks without taking any. That works for a damaged database too, and changes nothing in it.
///
/// Whoever has one of our databases open holds such a lock all the time, because it keeps a log beside it (WAL). Without
/// the log, SQLite only holds one while it reads or writes, so nobody can know more than this.
pub fn others(database: &Path) -> Others {
    #[cfg(unix)]
    {
        use rustix::process::{Flock, FlockOffsetType, FlockType, fcntl_getlk};
        // Where SQLite puts them: in the database, and in the file with its shared memory.
        for (end, start, length) in [("", 0x4000_0000, 512), ("-shm", 120, 9)] {
            let file = match File::open(beside(database, end)) {
                Ok(file) => file,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(_) => return Others::NobodyKnows,
            };
            let mut wanted = Flock::from(FlockType::WriteLock);
            (wanted.start, wanted.length, wanted.offset_type) = (start, length, FlockOffsetType::Set);
            match fcntl_getlk(&file, &wanted) {
                Ok(None) => {}
                Ok(Some(_)) => return Others::Yes,
                Err(error) => {
                    tracing::debug!(%error, "this disk doesn't say who has a file open");
                    return Others::NobodyKnows;
                }
            }
        }
        Others::No
    }
    #[cfg(not(unix))]
    {
        let _ = database;
        Others::NobodyKnows
    }
}
