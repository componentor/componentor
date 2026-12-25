//! Room on the server's own disk for files that arrive (record 0009, "As built").
//!
//! Each person can have ten files on their way, and there is no limit for all of them together. So a few people could
//! fill the disk, and then nothing works any more: no page can be saved, and nobody can sign in. That's why something is
//! always left for the rest of the site, and whoever comes when there is no more is asked to try again soon.
//!
//! **Nobody gets room by only saying that they need it.** A file has as much as has arrived of it, and [`AHEAD`] for what
//! comes next. Otherwise, a few slow connections that announce large files would keep everybody else out for hours. Its
//! copies get theirs when it's their turn to be made, one picture at a time.
//!
//! **Nobody gets most of it either.** All files of one person that are on their way can have a quarter of the room. One
//! file is always fine, if there is room for it at all.
//!
//! Storage that isn't on this disk has no such limit.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use laravel::str::Uuid;

use crate::backup::place;

/// What the disk has, in bytes.
#[derive(Debug, Clone, Copy)]
pub struct Space {
    pub free: u64,
    pub whole: u64,
}

/// There is no room on the disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Full;

/// What is always left for the rest of the site: a tenth of the disk, but not less or more than this.
const LEFT: [u64; 2] = [100_000_000, 500_000_000];
/// What a file gets before it's here.
const AHEAD: u64 = 2 << 20;
/// How many bytes arrive before the disk is asked again. Others write to it too.
const BETWEEN: u64 = 1 << 20;
/// All files of one person can have one of so many parts of the room.
const PARTS: u64 = 4;

type Ask = fn(&Path) -> Option<Space>;

#[derive(Debug)]
pub(super) struct Disk {
    given: Mutex<Given>,
    ask: Ask,
}

/// What the files have that are on their way.
#[derive(Debug, Default, PartialEq, Eq)]
struct Given {
    /// Bytes that they may write, and haven't yet.
    ahead: u64,
    /// Bytes that they have written. The disk doesn't count those as free any more.
    written: u64,
    /// How many files each person has, and how large they say these are.
    people: BTreeMap<Uuid, (usize, u64)>,
}

impl Default for Disk {
    fn default() -> Self {
        Self::that_has(space)
    }
}

impl Disk {
    pub fn that_has(ask: Ask) -> Self {
        Self {
            given: Mutex::default(),
            ask,
        }
    }

    fn given(&self) -> MutexGuard<'_, Given> {
        self.given.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How many bytes more can be written in this folder.
    fn room(&self, folder: &Path) -> u64 {
        // Where the system doesn't say it, there is only what `is_full` finds.
        let room = |Space { free, whole }| free.saturating_sub((whole / 10).clamp(LEFT[0], LEFT[1]));
        (self.ask)(folder).map_or(u64::MAX, room)
    }

    /// Room for a file of `person` that says it has so many bytes, or 0 when it doesn't say it. `folder` is where the files
    /// are, if they are on this server.
    pub fn promise(self: &Arc<Self>, folder: Option<PathBuf>, person: Uuid, bytes: u64) -> Result<Promise, Full> {
        let mut promise = Promise {
            disk: Arc::clone(self),
            folder: None,
            person,
            bytes,
            has_grown: false,
            ahead: 0,
            written: 0,
            unseen: 0,
        };
        let Some(folder) = folder else { return Ok(promise) };
        let mut given = self.given();
        let room = self.room(&folder);
        // One that doesn't fit now hears it before it's sent, but the room isn't taken from the others.
        if room < given.ahead.saturating_add(bytes.max(AHEAD)) {
            return Err(Full);
        }
        let all = room.saturating_add(given.written);
        let theirs = given.people.entry(person).or_default();
        if theirs.0 > 0 && theirs.1.saturating_add(bytes) > all / PARTS {
            return Err(Full);
        }
        *theirs = (theirs.0 + 1, theirs.1.saturating_add(bytes));
        given.ahead += AHEAD;
        promise.ahead = AHEAD;
        promise.folder = Some(folder);
        Ok(promise)
    }
}

/// Room for one file, until this is dropped.
#[derive(Debug)]
pub(super) struct Promise {
    disk: Arc<Disk>,
    folder: Option<PathBuf>,
    person: Uuid,
    /// How large the file says it is, or how much of it is here if that is more.
    bytes: u64,
    /// Whether it's larger than it said.
    has_grown: bool,
    /// What it may write now.
    ahead: u64,
    written: u64,
    /// What has arrived since the disk was asked.
    unseen: u64,
}

impl Promise {
    /// So many bytes more are here, and are about to be written.
    pub fn arrived(&mut self, bytes: u64) -> Result<(), Full> {
        if self.folder.is_none() {
            return Ok(());
        }
        self.write(bytes);
        self.grow();
        self.unseen += bytes;
        if self.unseen < BETWEEN {
            return Ok(());
        }
        self.unseen = 0;
        self.ask_for(AHEAD)?;
        if self.has_grown {
            self.fits_with_theirs()
        } else {
            Ok(())
        }
    }

    /// One that didn't say how large it is counts with what is here.
    fn grow(&mut self) {
        let more = self.written.saturating_sub(self.bytes);
        if more == 0 {
            return;
        }
        self.has_grown = true;
        self.bytes += more;
        if let Some(theirs) = self.disk.given().people.get_mut(&self.person) {
            theirs.1 += more;
        }
    }

    /// Whether everything of this person is still within their part. One file alone always is.
    fn fits_with_theirs(&self) -> Result<(), Full> {
        let Some(folder) = &self.folder else { return Ok(()) };
        let given = self.disk.given();
        let all = self.disk.room(folder).saturating_add(given.written);
        match given.people.get(&self.person) {
            Some((files, bytes)) if *files > 1 && *bytes > all / PARTS => Err(Full),
            _ => Ok(()),
        }
    }

    /// It's this picture's turn, and its copies take about as much as the file.
    pub fn copies(&mut self) -> Result<(), Full> {
        self.ask_for(self.written.max(AHEAD))
    }

    /// So many bytes are about to be written.
    pub fn write(&mut self, bytes: u64) {
        let had = bytes.min(self.ahead);
        self.ahead -= had;
        self.written += bytes;
        let mut given = self.disk.given();
        given.ahead -= had;
        given.written += bytes;
    }

    /// Have so many bytes to write, if they are there.
    fn ask_for(&mut self, bytes: u64) -> Result<(), Full> {
        let Some(folder) = &self.folder else { return Ok(()) };
        let mut given = self.disk.given();
        let more = bytes.saturating_sub(self.ahead);
        if self.disk.room(folder) < given.ahead.saturating_add(more) {
            return Err(Full);
        }
        given.ahead += more;
        self.ahead += more;
        Ok(())
    }
}

impl Drop for Promise {
    fn drop(&mut self) {
        if self.folder.is_none() {
            return;
        }
        let mut given = self.disk.given();
        given.ahead -= self.ahead;
        given.written -= self.written;
        if let Some(theirs) = given.people.get_mut(&self.person) {
            *theirs = (theirs.0 - 1, theirs.1 - self.bytes);
            if theirs.0 == 0 {
                given.people.remove(&self.person);
            }
        }
    }
}

fn space(folder: &Path) -> Option<Space> {
    place::space(folder).map(|(free, whole)| Space { free, whole })
}

/// Whether something couldn't be written because the disk is full.
pub(super) fn is_full(error: &laravel::Error) -> bool {
    use std::io::ErrorKind::{QuotaExceeded, StorageFull};
    let is = |error: &std::io::Error| matches!(error.kind(), StorageFull | QuotaExceeded);
    error.chain().any(|cause| cause.downcast_ref().is_some_and(is))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};

    use laravel::str::Uuid;

    use super::{AHEAD, BETWEEN, Disk, Full, Given, Promise, Space, space};

    const MB: u64 = 1_000_000;

    fn here() -> Option<PathBuf> {
        Some(PathBuf::from("here"))
    }

    fn person(number: u8) -> Uuid {
        Uuid::from_bytes([number; 16])
    }

    /// At least 100 MB are left for the rest of the site.
    fn disk_with(ask: super::Ask) -> Arc<Disk> {
        Arc::new(Disk::that_has(ask))
    }

    /// Three people opened ten connections each, announced 25 MB on each and sent next to nothing. With 888 MB free,
    /// nobody else could upload for hours.
    #[test]
    fn saying_that_a_file_is_large_keeps_nobody_out() {
        let disk = disk_with(|_| {
            Some(Space {
                free: 888 * MB,
                whole: 1_000 * MB,
            })
        });
        let mut slow = Vec::new();
        for who in 1..=20 {
            for _ in 0..10 {
                slow.extend(disk.promise(here(), person(who), 25 * MB));
            }
        }
        assert!(slow.len() > 100, "{}", slow.len());
        for file in &mut slow {
            file.arrived(3_000).unwrap();
        }
        let mut honest = disk.promise(here(), person(100), 25 * MB).unwrap();
        for _ in 0..25 {
            honest.arrived(MB).unwrap();
        }
        honest.copies().unwrap();
        drop((slow, honest));
        assert_eq!(*disk.given(), Given::default());
    }

    #[test]
    fn a_file_has_what_is_here_and_a_little_more() {
        static FREE: AtomicU64 = AtomicU64::new(200 * MB);
        let disk = disk_with(|_| {
            Some(Space {
                free: FREE.load(Ordering::Relaxed),
                whole: 900 * MB,
            })
        });
        let write = |file: &mut Promise, bytes: u64| {
            FREE.fetch_sub(bytes, Ordering::Relaxed);
            file.arrived(bytes)
        };
        let mut files: Vec<_> = (0..4)
            .map(|who| disk.promise(here(), person(who), 40 * MB).unwrap())
            .collect();
        assert_eq!(disk.given().ahead, 4 * AHEAD);
        // 100 MB are free for them. It ends when these are full, and what is left for the site isn't touched.
        let mut sent = 0;
        while files.iter_mut().all(|file| write(file, MB) == Ok(())) {
            sent += 4 * MB;
            assert!(disk.given().ahead <= 4 * AHEAD);
        }
        assert!((80 * MB..100 * MB).contains(&sent), "{sent}");
        assert!(FREE.load(Ordering::Relaxed) >= 100 * MB);
        assert_eq!(disk.promise(here(), person(9), MB).unwrap_err(), Full);
        assert!(
            disk.promise(None, person(9), 5_000 * MB).is_ok(),
            "that one isn't on this disk"
        );
        // One of them ends, and its file is deleted.
        drop(files.pop());
        FREE.fetch_add(sent / 4, Ordering::Relaxed);
        assert!(disk.promise(here(), person(9), 5 * MB).is_ok());
        assert_eq!(write(&mut files[0], BETWEEN), Ok(()));
        // The others have written so much that there is no room for the copies of this one.
        FREE.store(110 * MB, Ordering::Relaxed);
        assert_eq!(files[0].copies(), Err(Full));
        drop(files);
        assert_eq!(*disk.given(), Given::default());
    }

    #[test]
    fn one_person_can_have_a_quarter_and_always_one_file() {
        let disk = disk_with(|_| {
            Some(Space {
                free: 180 * MB,
                whole: 900 * MB,
            })
        });
        // 80 MB are free, so 20 MB are a quarter.
        let first = disk.promise(here(), person(1), 25 * MB).unwrap();
        assert_eq!(disk.promise(here(), person(1), MB).unwrap_err(), Full);
        let others: Vec<_> = (0..4)
            .map(|_| disk.promise(here(), person(2), 5 * MB).unwrap())
            .collect();
        assert_eq!(disk.promise(here(), person(2), 5 * MB).unwrap_err(), Full);
        drop((first, others));
        assert!(disk.promise(here(), person(1), 20 * MB).is_ok());
        // More than was said takes nothing from the others.
        let mut long = disk.promise(here(), person(1), MB).unwrap();
        let _ = long.arrived(500 * MB);
        drop(long);
        assert_eq!(*disk.given(), Given::default());
    }

    /// A form with ten photos says only how large all of it is. Each file counted as large as that, so on a small disk only
    /// the first was taken.
    #[test]
    fn a_file_that_says_no_size_counts_with_what_is_here() {
        // 200 MB are free, so one person can have 50.
        let disk = disk_with(|_| {
            Some(Space {
                free: 300 * MB,
                whole: 900 * MB,
            })
        });
        let mut files = Vec::new();
        for _ in 0..10 {
            let mut file = disk.promise(here(), person(1), 0).unwrap();
            for _ in 0..3 {
                file.arrived(MB).unwrap();
                file.unseen = BETWEEN;
            }
            files.push(file);
        }
        // The next one is too large with these, and it's found out while it arrives.
        let mut large = disk.promise(here(), person(1), 0).unwrap();
        let arrived = (0..100).take_while(|_| large.arrived(2 * MB) == Ok(())).count();
        assert!((10..=30).contains(&arrived), "{arrived}");
        drop((files, large));
        assert_eq!(*disk.given(), Given::default());
    }

    #[test]
    fn the_system_says_how_much_there_is() {
        let folder = std::env::temp_dir().join("not/there/yet");
        assert!(!cfg!(unix) || space(&folder).is_some_and(|space| 0 < space.free && space.free <= space.whole));
    }
}
