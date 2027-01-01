//! Putting a backup in the place of a site (record 0010, decisions 7 to 12).
//!
//! | | What | If it stops there |
//! |---|---|---|
//! | 1 | [`Staged::prepare`]: the whole backup is checked, and its database is made ready beside the site's | nothing has changed |
//! | 2 | [`Staged::put`]: the pictures that aren't in the storage are put there | the old site, with files that its clean-up deletes in a day |
//! | 3 | the database gets the site's name, in one step | the new site |
//!
//! That one step is enough, because the files of a picture are under a long random key and never change. So those of
//! the old site and of the new one don't stand in each other's way.

use std::collections::{BTreeSet, HashMap};
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};

use componentor_accounts::audit::Action;
use componentor_core::Error;
use componentor_core::files::{FileKey, FilePath};
use componentor_core::ports::Files as _;
use componentor_migrations::Migrator;
use futures_util::{StreamExt as _, TryStreamExt as _};
use laravel::ErrorContext as _;
use laravel::db::{Connection, DatabaseError, DatabaseManager};
use sha2::{Digest as _, Sha256};

use super::archive::{Archive, Entry, Holds, PictureEntry};
use super::in_use::{Others, others};
use super::place::{self, Open};
use super::reading::Reading;
use super::replaced::{self, Moved};
use super::stored::{self, Content, Known, Pictures, Verdict};
use super::{Say, Step};
use crate::contact::{self, Here};
use crate::files::FilesOn;
use crate::migrations::SITE;
use crate::updates;

const UNUSABLE: &str = "The database in the backup can't be used. Nothing was changed. What is wrong with it";
pub(super) const RESTORING: &str = ".restoring";
/// So that the disk isn't filled to the last byte.
const SPARE: u64 = 10_000_000;

/// The database that is in the site's place now.
#[derive(Debug)]
pub enum Old {
    /// There is none.
    Missing,
    /// It's new, and nobody would miss it.
    Empty,
    /// It belongs to a site.
    Site {
        db: Connection,
        /// Those of its pictures.
        keys: BTreeSet<FileKey>,
    },
    /// It can't be read any more, or only in part.
    Damaged,
}

/// A backup that is ready to take the site's place. Dropping it leaves the site as it was.
#[derive(Debug)]
pub struct Staged<'a> {
    archive: &'a Archive,
    files: &'a FilesOn,
    manager: &'a DatabaseManager,
    /// The site's database file.
    place: PathBuf,
    /// The one from the backup, beside it.
    ready: PathBuf,
    /// The name that what was here gets.
    kept: PathBuf,
    old: Old,
    /// The pictures that the storage doesn't have, or has damaged.
    needed: Vec<Needed<'a>>,
    put_back: usize,
    stuck: Vec<FilePath>,
    /// Files that the restored site knows, and that are neither in the backup nor in the storage.
    pub missing: Vec<FilePath>,
    /// Files that are damaged in the storage, and that the backup has no good one of either.
    pub damaged: Vec<FilePath>,
    /// The site's database is damaged, and nobody but a person can know whether another program has it open.
    pub is_unsure: bool,
}

#[derive(Debug)]
struct Needed<'a> {
    picture: &'a PictureEntry,
    now: Stored,
}

/// What came of it.
#[derive(Debug)]
pub struct Restored {
    /// The name of what was here, if there was something that somebody could miss.
    pub kept: Option<PathBuf>,
    /// How many files of pictures were put into the storage.
    pub pictures: usize,
    /// Files that can't be read in the storage, and couldn't be replaced either.
    pub stuck: Vec<FilePath>,
}

/// Every SQLite database begins with these.
pub(super) fn is_sqlite(file: &Path) -> io::Result<bool> {
    const START: &[u8] = b"SQLite format 3\0";
    let mut start = Vec::new();
    let file = std::fs::File::open(file)?;
    file.take(START.len() as u64).read_to_end(&mut start)?;
    Ok(start == START)
}

/// What an error about the site's own database says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trouble {
    /// Another program uses it.
    InUse,
    /// It has a change that was never finished, which only somebody who may write can take back.
    Unfinished,
    /// The disk is full, or this program may not read it. The database can be fine.
    Outside,
    /// Something in it can't be read, or isn't what a site has.
    Damage,
}

impl Trouble {
    fn of(error: &laravel::Error) -> Self {
        let server = error
            .downcast_ref::<DatabaseError>()
            .and_then(DatabaseError::as_server_error);
        let code = server.and_then(|server| server.code.as_deref()?.parse::<i32>().ok());
        // The lowest byte is the kind of error. The rest says more about it.
        match code.map(|code| code & 0xff) {
            Some(5 | 6) => Self::InUse,
            Some(8) => Self::Unfinished,
            // No permission, no memory, a full disk, and a file that can't be opened.
            Some(3 | 7 | 13 | 14 | 23) => Self::Outside,
            // Also rows that make no sense, and errors of our own about them.
            _ => Self::Damage,
        }
    }
}

impl Old {
    /// Look at what is there now, as nobody else can have it open. A whole database becomes one file, without anything
    /// beside it. One that isn't whole stays exactly as it is.
    async fn find(manager: &DatabaseManager, place: &Path) -> laravel::Result<Self> {
        // SQLite can't say it about a database that it can't read.
        if others(place) == Others::Yes {
            return Err(laravel::Error::msg(super::RUNNING));
        }
        match std::fs::metadata(place) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::Missing),
            Err(error) => return Err(error.into()),
            Ok(file) if file.len() == 0 => return Ok(Self::Empty),
            // SQLite would delete what is beside something else, and that may be all that's left of the site.
            Ok(_) if !is_sqlite(place)? => return Ok(Self::Damaged),
            Ok(_) => {}
        }
        let found = match Self::look(manager, place, Open::ToRead).await {
            // SQLite does this by itself whenever a site starts after a power cut.
            Err(error) if Trouble::of(&error) == Trouble::Unfinished => {
                Self::look(manager, place, Open::AsOneFile).await
            }
            Ok((db, _)) => {
                db.close().await;
                Self::look(manager, place, Open::AsOneFile).await
            }
            Err(error) => Err(error),
        };
        match found {
            Ok((db, Some(keys))) => Ok(Self::Site { db, keys }),
            Ok((db, None)) => {
                db.close().await;
                Ok(Self::Empty)
            }
            Err(error) => match Trouble::of(&error) {
                Trouble::InUse => Err(laravel::Error::msg(super::RUNNING)),
                Trouble::Damage => {
                    tracing::debug!(%error, "the site's database is damaged");
                    Ok(Self::Damaged)
                }
                _ => Err(error.context("the site's database can't be opened. Nothing was changed")),
            },
        }
    }

    /// Read everything that restoring needs to know, so that damage shows now and not halfway. The keys of its
    /// pictures, or nothing when nobody would miss it.
    async fn look(
        manager: &DatabaseManager,
        place: &Path,
        how: Open,
    ) -> laravel::Result<(Connection, Option<BTreeSet<FileKey>>)> {
        let db = place::open(manager, place, how).await?;
        let looking = async {
            stored::be_whole(&db).await?;
            // An empty database that isn't ours could still be somebody's.
            let is_ours = Migrator::new(db.clone(), &SITE).release().await?.is_some();
            let is_new = db.schema().tables().await?.is_empty();
            if is_new || (is_ours && !stored::has_content(&db).await?) {
                return Ok(None);
            }
            Ok(Some(Pictures::of(&db).await?.files.into_keys().collect()))
        };
        match looking.await {
            Ok(keys) => Ok((db, keys)),
            Err(error) => {
                db.close().await;
                Err(error)
            }
        }
    }
}

impl<'a> Staged<'a> {
    /// Make everything ready that can be made ready without touching the site. `archive` was checked already.
    ///
    /// `knows_key` is whether this site has the `APP_KEY` that the backup is from.
    pub async fn prepare(
        archive: &'a Archive,
        database: &Entry,
        files: &'a FilesOn,
        manager: &'a DatabaseManager,
        place: &Path,
        knows_key: bool,
        say: Say<'_>,
    ) -> laravel::Result<Self> {
        let ready = place::beside(place, RESTORING);
        // Left by one that was stopped.
        place::remove_database(&ready)?;
        let old = Old::find(manager, place).await?;
        let is_unsure = matches!(old, Old::Damaged) && others(place) == Others::NobodyKnows;
        let mut staged = Self {
            archive,
            files,
            manager,
            place: place.to_owned(),
            ready,
            kept: replaced::new_name(place),
            old,
            needed: Vec::new(),
            put_back: 0,
            missing: Vec::new(),
            damaged: Vec::new(),
            stuck: Vec::new(),
            is_unsure,
        };
        place::need_room(place::folder(place), database.size.saturating_add(SPARE))?;
        say(Step::Begun);

        unpack(archive, database, &staged.ready)
            .await
            .context("The backup couldn't be unpacked. Nothing was changed")?;
        say(Step::DatabaseCopied);
        let db = place::open(manager, &staged.ready, Open::AsOneFile)
            .await
            .context(UNUSABLE)?;
        let pictures = staged.make_ready(&db, knows_key, say).await;
        // Also when it failed, or its file couldn't be removed everywhere.
        db.close().await;
        let pictures = pictures?;
        std::fs::File::open(&staged.ready)?.sync_all()?;
        say(Step::DatabaseReady);

        staged.compare(&pictures).await?;
        if let Some(folder) = files.folder()? {
            let sizes = staged.needed.iter().map(|needed| needed.picture.entry.size);
            // The database is there already.
            place::need_room(&folder, sizes.fold(SPARE, u64::saturating_add))?;
        }
        say(Step::PicturesCompared);
        Ok(staged)
    }

    /// Whether a site would be replaced that somebody could miss.
    pub fn replaces(&self) -> bool {
        matches!(self.old, Old::Site { .. } | Old::Damaged)
    }

    /// Look through the restored database, bring it up to date, and take out what must not come back.
    async fn make_ready(&self, db: &Connection, knows_key: bool, say: Say<'_>) -> laravel::Result<Pictures> {
        stored::look_through(db).await.context(UNUSABLE)?;
        let migrator = Migrator::new(db.clone(), &SITE);
        if migrator.release().await.context(UNUSABLE)?.is_none() {
            return Err(laravel::Error::msg(
                "The database in the backup isn't that of a Componentor site. Nothing was changed.",
            ));
        }
        if let Some(problem) = migrator.too_old().await? {
            return Err(laravel::Error::msg(problem));
        }
        // That can make a table anew, and so need room for all of it once more. Without anything to do, a site can be put
        // back on a disk that it nearly fills.
        if !migrator.plan_forward(None).await?.migrations.is_empty() {
            let size = std::fs::metadata(&self.ready)?.len();
            place::need_room(place::folder(&self.ready), size.saturating_add(SPARE))?;
        }
        migrator
            .forward(None, &mut |line| say(Step::Migrating(line)))
            .await
            .context("The backup is from an older version, and couldn't be brought up to date. Nothing was changed")?;

        stored::end_logins(db).await?;
        if !knows_key {
            stored::delete_recovery_codes(db).await?;
        }
        stored::write_down(db, Action::SiteRestored).await?;
        stored::wait_again(db).await?;
        let here = match &self.old {
            Old::Missing | Old::Empty => Here::Nothing,
            Old::Site { db, .. } => Here::Site(db),
            Old::Damaged => Here::Unreadable,
        };
        contact::keep_to_place(db, here).await?;
        updates::site::keep_to_place(db, here).await?;
        let pictures = Pictures::of(db).await.context(UNUSABLE)?;
        if let Old::Site { keys, .. } = &self.old {
            // An upload that was under way in the backup may be a picture of the old site by now.
            stored::keep(db, keys).await?;
        }
        Ok(pictures)
    }

    /// Find out what the storage lacks.
    async fn compare(&mut self, pictures: &Pictures) -> laravel::Result<()> {
        // Files that no picture of the site has would never be deleted.
        let mut known: HashMap<&FilePath, &Known> = HashMap::new();
        known.extend(pictures.files.values().flatten().map(|known| (&known.path, known)));
        let mut reading = Reading::new(self.files);
        for picture in &self.archive.pictures {
            let Some(known) = known.remove(&picture.path) else {
                continue;
            };
            let todo = Todo::find(self.files, &mut reading, known, picture).await?;
            if todo.stays_damaged {
                self.damaged.push(known.path.clone());
            }
            if todo.takes {
                self.needed.push(Needed { picture, now: todo.now });
            }
        }
        // The rest isn't in the backup.
        for known in pictures
            .files
            .values()
            .flatten()
            .filter(|file| known.contains_key(&file.path))
        {
            match self.files.size(&known.path).await {
                Ok(size) if known.bytes.is_some_and(|bytes| bytes != size) => self.damaged.push(known.path.clone()),
                Ok(_) => {}
                Err(Error::NotFound) => self.missing.push(known.path.clone()),
                Err(error) => {
                    reading.failed(&known.path, error.into()).await?;
                    self.damaged.push(known.path.clone());
                }
            }
        }
        Ok(())
    }

    /// Put it in the site's place.
    pub async fn put(mut self, say: Say<'_>) -> laravel::Result<Restored> {
        self.put_pictures(say).await?;
        self.change_places(say).await
    }

    /// Put the pictures into the storage. The site is as it was, also when this is stopped anywhere.
    pub async fn put_pictures(&mut self, say: Say<'_>) -> laravel::Result<()> {
        if let Old::Site { db, keys } = &self.old {
            // Should this stop halfway, the old site's own clean-up deletes the files that it doesn't know.
            let new: BTreeSet<_> = self.needed.iter().map(|needed| &needed.picture.key).collect();
            let new: Vec<_> = new.into_iter().filter(|key| !keys.contains(*key)).cloned().collect();
            let done = stored::set_aside(db, &new).await;
            db.close().await;
            match done {
                Ok(()) => {}
                // Then those files stay, which is better than no site.
                Err(error) if Trouble::of(&error) == Trouble::Damage => self.old = Old::Damaged,
                Err(error) => return Err(error.context("the site's database can't be written. Nothing was changed")),
            }
        }
        say(Step::Putting);

        let all = self.needed.len();
        for needed in std::mem::take(&mut self.needed) {
            let path = &needed.picture.path;
            match put_one(self.files, self.archive, needed.picture, needed.now, &self.kept).await {
                Ok(()) => self.put_back += 1,
                // It's no worse than it was.
                Err(error) if needed.now == Stored::Unreadable => {
                    tracing::debug!(error = format!("{error:#}"), "`{path}` can't be replaced");
                    self.stuck.push(path.clone());
                }
                Err(error) => return Err(error.context("The site is as it was")),
            }
            let done = self.put_back + self.stuck.len();
            say(Step::Picture { done, all });
        }
        // The pictures must be on the disk for certain before a database that needs them is.
        #[cfg(unix)]
        tokio::task::spawn_blocking(rustix::fs::sync).await?;
        Ok(())
    }

    /// Give the restored database the name of the site's. This must not be stopped, and takes only a moment.
    pub async fn change_places(mut self, say: Say<'_>) -> laravel::Result<Restored> {
        // Somebody may have opened it while the person was thinking.
        if others(&self.place) == Others::Yes {
            return Err(laravel::Error::msg(super::RUNNING));
        }
        let mut moved = Moved::begin(&self.place, &self.kept)
            .with_context(|| format!("`{}` couldn't be kept", self.place.display()))?;
        say(Step::OldKept);
        if let Err(error) = moved.replace_by(&self.ready) {
            return Err(moved.back_after(error.into()));
        }
        say(Step::InPlace);
        // Whoever starts the site opens it in just this way. Until that has worked, the old one can come back.
        if let Err(error) = self.look_at_it().await {
            return Err(moved
                .back_after(error)
                .context("The restored database can't be read at its place"));
        }

        let is_kept = self.replaces() || moved.has_more();
        if !is_kept {
            moved.forget()?;
        }
        let kept = (is_kept || replaced::has_files(&self.kept)).then(|| self.kept.clone());
        say(Step::Done);
        Ok(Restored {
            kept,
            pictures: self.put_back,
            stuck: std::mem::take(&mut self.stuck),
        })
    }

    async fn look_at_it(&self) -> laravel::Result<()> {
        let db = place::open(self.manager, &self.place, Open::AsOneFile).await?;
        let looked = async {
            stored::look_through(&db).await?;
            match Migrator::new(db.clone(), &SITE).release().await? {
                Some(_) => Ok(()),
                None => Err(laravel::Error::msg("there is no site in it")),
            }
        };
        let looked = looked.await;
        db.close().await;
        looked
    }
}

impl Drop for Staged<'_> {
    fn drop(&mut self) {
        // After it got the site's name, only what was beside it is left.
        if let Err(error) = place::remove_database(&self.ready) {
            tracing::warn!(%error, "`{}` couldn't be removed", self.ready.display());
        }
    }
}

/// Put one file from the backup into the storage, and keep the one that is there now.
async fn put_one(
    files: &FilesOn,
    archive: &Archive,
    picture: &PictureEntry,
    now: Stored,
    kept: &Path,
) -> laravel::Result<()> {
    if now != Stored::Missing {
        replaced::keep_file(files, &picture.path, kept).await?;
    }
    files
        .receive(&picture.path, archive.read(&picture.entry))
        .await
        .with_context(|| format!("`{}` couldn't be put into the storage", picture.path))
}

/// Write the database from the backup to a file.
pub(super) async fn unpack(archive: &Archive, database: &Entry, to: &Path) -> laravel::Result<()> {
    let mut file = place::private_file(to)?;
    let mut pieces = Box::pin(archive.read(database));
    while let Some(piece) = pieces.next().await {
        file.write_all(&piece?)?;
    }
    file.sync_all()?;
    Ok(())
}

/// What the storage has of a file now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stored {
    Missing,
    /// The storage works, but not this one file.
    Unreadable,
    Is(Content),
}

/// What to do about one file of a backup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Todo {
    /// Whether the one from the backup goes into the storage.
    takes: bool,
    /// What is there now. It must be kept.
    now: Stored,
    /// Neither of them is what the database says.
    stays_damaged: bool,
}

impl Todo {
    async fn find(
        files: &FilesOn,
        reading: &mut Reading<'_>,
        known: &Known,
        picture: &PictureEntry,
    ) -> laravel::Result<Self> {
        let backup = Content {
            bytes: picture.entry.size,
            hash: picture.entry.hash,
        };
        let now = match look(files, &picture.path).await {
            Ok(now) => {
                if now != Stored::Missing {
                    reading.worked();
                }
                now
            }
            Err(error) => {
                reading.failed(&picture.path, error).await?;
                Stored::Unreadable
            }
        };
        Ok(Self::decide(known, now, backup))
    }

    /// A good file is never replaced, and a damaged one only by one that isn't known to be damaged too.
    fn decide(known: &Known, now: Stored, backup: Content) -> Self {
        let is_good_backup = known.judge(backup) != Verdict::Damaged;
        let verdict = match now {
            Stored::Missing => {
                // Better than nothing.
                return Self {
                    takes: true,
                    now,
                    stays_damaged: !is_good_backup,
                };
            }
            Stored::Unreadable => Verdict::Damaged,
            Stored::Is(content) => known.judge(content),
        };
        let takes = match verdict {
            Verdict::Good => false,
            Verdict::Damaged => is_good_backup,
            // Copies have no checksum in the database. That of the backup was right when it was made.
            Verdict::Unknown => is_good_backup && now != Stored::Is(backup),
        };
        Self {
            takes,
            now,
            stays_damaged: !takes && verdict == Verdict::Damaged,
        }
    }
}

/// What is in the storage.
async fn look(files: &FilesOn, path: &FilePath) -> laravel::Result<Stored> {
    let stored = match files.open(path).await {
        Ok(stored) => stored,
        Err(Error::NotFound) => return Ok(Stored::Missing),
        Err(error) => return Err(error.into()),
    };
    let start = (Sha256::new(), 0);
    let read = stored.stream.try_fold(start, async |(mut hash, bytes), piece| {
        hash.update(&piece);
        Ok((hash, bytes + piece.len() as u64))
    });
    let (hash, bytes) = read.await?;
    Ok(Stored::Is(Content {
        bytes,
        hash: hash.finalize().into(),
    }))
}

/// What came of a backup that has only pictures.
#[derive(Debug, Default)]
pub struct Filled {
    pub written: usize,
    pub were_there: usize,
    /// Those of pictures that the site doesn't know.
    pub unknown: usize,
    pub damaged: Vec<FilePath>,
    /// The name of the damaged files that were replaced, if there were any.
    pub kept: Option<PathBuf>,
}

/// Put the pictures of a backup into the storage of a site that has its database already. The site can go on
/// meanwhile: nothing but what is missing or damaged changes.
pub async fn fill(archive: &Archive, db: &Connection, files: &FilesOn, say: Say<'_>) -> laravel::Result<Filled> {
    debug_assert_eq!(archive.about.holds, Holds::Pictures);
    let pictures = Pictures::of(db).await?;
    let known: HashMap<_, _> = pictures
        .files
        .values()
        .flatten()
        .map(|known| (&known.path, known))
        .collect();
    let kept = replaced::new_name(&replaced::base(db));
    let mut filled = Filled::default();
    let mut reading = Reading::new(files);
    let all = archive.pictures.len();
    for (index, picture) in archive.pictures.iter().enumerate() {
        if let Some(known) = known.get(&picture.path) {
            let todo = Todo::find(files, &mut reading, known, picture).await?;
            if todo.stays_damaged {
                filled.damaged.push(picture.path.clone());
            }
            if todo.takes {
                match put_one(files, archive, picture, todo.now, &kept).await {
                    Ok(()) => filled.written += 1,
                    Err(_) if todo.now == Stored::Unreadable => filled.damaged.push(picture.path.clone()),
                    Err(error) => return Err(error),
                }
            } else {
                filled.were_there += 1;
            }
        } else {
            filled.unknown += 1;
        }
        say(Step::Picture { done: index + 1, all });
    }
    filled.kept = replaced::has_files(&kept).then_some(kept);
    Ok(filled)
}

#[cfg(test)]
mod tests {
    use componentor_core::files::FileKey;

    use super::{Content, Known, Stored, Todo};

    /// Every pair of a file in the storage and one in the backup.
    #[test]
    fn a_good_file_is_never_replaced() {
        let path = FileKey::parse(&"k".repeat(43)).unwrap().file("original").unwrap();
        let content = |hash, bytes| Content {
            bytes,
            hash: [hash; 32],
        };
        let (good, bad, worse, short) = (content(1, 9), content(2, 9), content(3, 9), content(4, 1));
        let original = Known {
            path: path.clone(),
            bytes: Some(9),
            hash: Some(vec![1; 32]),
        };
        let copy = Known {
            hash: None,
            ..original.clone()
        };
        let decide = |known: &Known, stored: Option<Content>, backup| {
            let todo = Todo::decide(known, stored.map_or(Stored::Missing, Stored::Is), backup);
            (todo.takes, todo.stays_damaged)
        };
        for (stored, backup, expected) in [
            (None, good, (true, false)),
            (None, bad, (true, true)),
            (Some(good), good, (false, false)),
            (Some(good), bad, (false, false)),
            (Some(bad), good, (true, false)),
            (Some(bad), bad, (false, true)),
            (Some(bad), worse, (false, true)),
        ] {
            assert_eq!(decide(&original, stored, backup), expected, "{stored:?} {backup:?}");
        }
        for (stored, backup, expected) in [
            (Some(good), good, (false, false)),
            (Some(good), short, (false, false)),
            (Some(short), good, (true, false)),
            (Some(short), short, (false, true)),
            // Nobody knows which is right. The replaced one is kept.
            (Some(good), bad, (true, false)),
        ] {
            assert_eq!(decide(&copy, stored, backup), expected, "{stored:?} {backup:?}");
        }
        for (backup, expected) in [(good, (true, false)), (short, (false, true))] {
            let todo = Todo::decide(&original, Stored::Unreadable, backup);
            assert_eq!((todo.takes, todo.stays_damaged), expected, "{backup:?}");
        }
    }
}
