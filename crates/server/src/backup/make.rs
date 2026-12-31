//! Making a backup (record 0010, decisions 1 to 5).
//!
//! It's written under a hidden name that no other run has, read back, and only then gets its own. So a file with the
//! name of a backup is a whole one, whatever happened, and however many write it at once.

use std::fs::File;
use std::io::{self, Seek as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use componentor_core::Error;
use componentor_core::files::FilePath;
use futures_util::StreamExt as _;
use laravel::ErrorContext as _;
use laravel::db::{Connection, DatabaseManager};
use laravel::str::uuid7;
use sha2::{Digest as _, Sha256};
use tokio::io::AsyncReadExt as _;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use super::archive::{About, Archive, Holds, Writer};
use super::content;
use super::earlier::{self, Instead, Newer, Older, Place, Seen};
use super::in_use::Lock;
use super::likeness::Likeness;
use super::place::{self, Open};
use super::reading::Reading;
use super::stored::{self, Content, Pictures, Verdict};
use super::{Say, Step, in_use};
use crate::files::FilesOn;

const PARTIAL: &str = ".partial";
const SQLITE: &str = ".sqlite";
/// For the names and the checksums, and so that the disk isn't filled to the last byte.
const SPARE: u64 = 10_000_000;
/// What a file takes in the backup besides its content, at most.
const FOR_EACH_FILE: u64 = 2_048;

/// What to make.
#[derive(Debug)]
pub struct Wanted<'a> {
    pub db: &'a Connection,
    pub manager: &'a DatabaseManager,
    /// The storage for pictures, when they're wanted.
    pub files: Option<&'a FilesOn>,
    pub about: About,
    /// The site's database file, when it's wanted.
    pub database: Option<&'a Path>,
    pub to: &'a Path,
    pub overwrite: bool,
}

/// What came of it.
#[derive(Debug)]
pub struct Made {
    pub size: u64,
    pub pictures: usize,
    /// Files that the database knows and the storage doesn't have.
    pub missing: Vec<FilePath>,
    /// Files that aren't what the database says. They're in the backup as they are, because there is nothing better.
    pub damaged: Vec<FilePath>,
    /// Files that can't be read, though the storage has them. They aren't in the backup.
    pub unreadable: Vec<FilePath>,
    /// The earlier backup got another name.
    pub older: Option<Older>,
    /// The SHA-256 of the database in it.
    pub database: Option<[u8; 32]>,
    /// What it has, to compare others with it.
    pub new: Newer,
    /// The earlier backup still has its name, and this one another.
    pub instead: Option<Instead>,
}

/// A whole backup that has no name yet. Dropping it removes it.
struct Written {
    new: NewFile,
    size: u64,
    archive: Archive,
    content: Option<content::Content>,
    pictures: Pictures,
    missing: Vec<FilePath>,
    damaged: Vec<FilePath>,
    unreadable: Vec<FilePath>,
}

/// Whose turn it is to have a backup sent. Each takes room on the disk for as long as it's made and fetched, so there's one
/// at a time.
#[derive(Debug)]
pub struct Sending(Arc<Semaphore>);

impl Default for Sending {
    fn default() -> Self {
        Self(Arc::new(Semaphore::new(1)))
    }
}

impl Sending {
    /// Until what this gives is dropped. Nothing when somebody else has it.
    #[must_use]
    pub fn take(&self) -> Option<OwnedSemaphorePermit> {
        self.0.clone().try_acquire_owned().ok()
    }
}

/// Make a backup for whoever reads it from the file that this gives, together with its size. It has no name, so it's gone
/// when the file is closed, also when the program is killed.
pub async fn make_to_send(wanted: Wanted<'_>) -> laravel::Result<(File, u64)> {
    let written = write(&wanted, &mut |_| {}).await?;
    let file = File::open(&written.new.partial.path)?;
    Ok((file, written.size))
}

/// About how much room making a backup takes, in the folder that it goes to.
pub async fn takes(db: &Connection) -> laravel::Result<u64> {
    Ok(needs(stored::size(db).await?, &Pictures::of(db).await?))
}

/// The copy of the database is on the disk twice for a while.
fn needs(database: u64, pictures: &Pictures) -> u64 {
    let around = (pictures.count() as u64)
        .saturating_mul(FOR_EACH_FILE)
        .saturating_add(SPARE);
    database
        .saturating_mul(2)
        .saturating_add(pictures.bytes)
        .saturating_add(around)
}

async fn write(wanted: &Wanted<'_>, say: Say<'_>) -> laravel::Result<Written> {
    let (mut missing, mut damaged, mut unreadable) = (Vec::new(), Vec::new(), Vec::new());
    let new = NewFile::begin(wanted.to, wanted.overwrite)?;
    say(Step::Begun);

    // From before the database is read until all of its pictures are.
    let kept = match (wanted.database, wanted.files) {
        (Some(database), Some(_)) => in_use::keep_pictures(database).await?,
        _ => None,
    };
    let size = match wanted.database {
        Some(_) => stored::size(wanted.db).await?,
        None => 0,
    };
    let mut pictures = Pictures::default();
    if wanted.database.is_none() {
        pictures = Pictures::of(wanted.db).await?;
    }
    place::need_room(place::folder(wanted.to), needs(size, &pictures))?;

    let mut copy = None;
    let mut content = None;
    if wanted.database.is_some() {
        let file = new.partial.database();
        copy_database(wanted.db, &file).await?;
        say(Step::DatabaseCopied);
        let snapshot = place::open(wanted.manager, &file, Open::ToRead).await?;
        let found = async {
            stored::look_through(&snapshot).await?;
            content = Some(content::Content::of(&snapshot).await?);
            match wanted.files {
                Some(_) => Pictures::of(&snapshot).await,
                None => Ok(Pictures::default()),
            }
        };
        let found = found.await;
        snapshot.close().await;
        pictures = found?;
        place::need_room(place::folder(wanted.to), needs(size, &pictures) - size)?;
        copy = Some(file);
    }

    let out = io::BufWriter::with_capacity(1 << 20, new.partial.file.try_clone()?);
    let made_at = u64::try_from(laravel::now().timestamp().as_second()).unwrap_or(0);
    let mut writer = Writer::new(out, &wanted.about, made_at)?;
    if let Some(copy) = copy {
        let mut from = tokio::fs::File::open(&copy).await?;
        let mut file = writer.database(from.metadata().await?.len())?;
        let mut piece = vec![0; 1 << 20];
        loop {
            match from.read(&mut piece).await? {
                0 => break,
                read => file.write(&piece[..read])?,
            }
        }
        file.end()?;
        place::remove_database(&copy)?;
        say(Step::DatabasePacked);
    }
    if let Some(files) = wanted.files {
        let (mut done, all) = (0, pictures.count());
        let mut reading = Reading::new(files);
        for (key, known) in &pictures.files {
            for known in known {
                let path = &known.path;
                let stored = match files.open(path).await {
                    Ok(stored) => stored,
                    // Without a lock, somebody may just have deleted the picture for good.
                    Err(Error::NotFound) if kept.is_none() && !stored::is_used(wanted.db, key).await? => {
                        continue;
                    }
                    Err(Error::NotFound) => {
                        missing.push(path.clone());
                        continue;
                    }
                    Err(error) => {
                        reading.failed(path, error.into()).await?;
                        unreadable.push(path.clone());
                        continue;
                    }
                };
                let size = stored.metadata.size;
                let mut file = writer.picture(path, size)?;
                let mut stream = stored.stream;
                let (mut hash, mut bytes) = (Sha256::new(), 0);
                let mut trouble = None;
                while let Some(piece) = stream.next().await {
                    let piece = match piece {
                        Ok(piece) if bytes + piece.len() as u64 <= size => piece,
                        Ok(_) => break,
                        Err(error) => {
                            trouble = Some(error);
                            break;
                        }
                    };
                    hash.update(&piece);
                    bytes += piece.len() as u64;
                    file.write(&piece)?;
                }
                if trouble.is_some() || bytes != size {
                    // Half of it would look like a whole one of the wrong kind.
                    file.leave_out()?;
                    let trouble = trouble.unwrap_or_else(|| laravel::Error::msg("it's longer or shorter than it says"));
                    reading.failed(path, trouble).await?;
                    unreadable.push(path.clone());
                    continue;
                }
                file.end()?;
                reading.worked();
                let hash = hash.finalize().into();
                if known.judge(Content { bytes, hash }) == Verdict::Damaged {
                    damaged.push(path.clone());
                }
                done += 1;
                say(Step::Picture { done, all });
            }
        }
    }
    drop(kept);
    let mut out = writer.finish()?;
    out.flush()?;
    // More can be there when the last picture was left out.
    let end = out.stream_position()?;
    drop(out);
    new.partial.file.set_len(end)?;
    new.partial.file.sync_all()?;
    say(Step::Written);

    // What the disk really has, not what was sent to it.
    let written = File::open(&new.partial.path)?;
    let size = written.metadata()?.len();
    let archive = tokio::task::spawn_blocking(move || Archive::check(written)).await??;
    say(Step::Checked);
    Ok(Written {
        new,
        size,
        archive,
        content,
        pictures,
        missing,
        damaged,
        unreadable,
    })
}

/// Make a backup. When this fails, there is none, and an earlier one with that name is as it was.
pub async fn make(wanted: Wanted<'_>, say: Say<'_>) -> laravel::Result<Made> {
    let Written {
        new,
        size,
        archive,
        content,
        pictures,
        missing,
        damaged,
        unreadable,
    } = write(&wanted, say).await?;
    let newer = Newer {
        has: Likeness::of_archive(&archive, content),
        known: pictures,
    };
    let place = if wanted.overwrite {
        // Two that finish at the same moment look at the earlier one in turn.
        let _turn = turn(place::folder(wanted.to)).await?;
        let mut older = None;
        loop {
            let mut place = earlier::make_way(wanted.to, &newer, wanted.manager, &new.partial.database()).await?;
            older = place.older.take().or(older);
            if new.replace(&place)? {
                place.older = older;
                break place;
            }
            // Something else has the name now, which nobody has looked at.
        }
    } else {
        new.take_free_name()?;
        Place::free(wanted.to)
    };
    let made = Made {
        size,
        pictures: archive.pictures.len(),
        missing,
        damaged,
        unreadable,
        older: place.older,
        database: archive.database.map(|database| database.hash),
        new: newer,
        instead: place.instead,
    };
    say(Step::Done);
    Ok(made)
}

/// Copy the database as it is at one moment, while others go on writing. SQLite does this itself, because a copy of
/// its files can be half of one moment and half of another.
async fn copy_database(db: &Connection, to: &Path) -> laravel::Result<()> {
    place::remove_database(to)?;
    // SQLite writes into it, and would let everybody read a file that it makes itself.
    drop(place::private_file(to)?);
    let path = to
        .to_str()
        .ok_or_else(|| laravel::Error::msg("the name of the folder isn't readable text"))?;
    db.query("VACUUM INTO ?")
        .bind(path.to_owned())
        .statement()
        .await
        .context("The database can't be copied, so there is no backup")?;
    Ok(())
}

/// The right to give a backup in a folder its name, until it's dropped.
struct Turn {
    /// It's locked. Nothing on a disk without locks.
    _file: Option<File>,
    path: PathBuf,
}

impl Drop for Turn {
    fn drop(&mut self) {
        // It's still locked, so whoever waits for it sees that it's gone, and makes a new one.
        if let Err(error) = place::remove(&self.path) {
            tracing::warn!(%error, "`{}` couldn't be removed. It's empty and can be deleted", self.path.display());
        }
    }
}

/// Wait until no other run is giving a backup in this folder its name. On a disk without locks nobody waits. Then only
/// [`Seen`] tells that another one was faster.
///
/// The lock is on a hidden file, and not on the folder: SQLite's connections lock the folder of their database while
/// they close, and whoever has the turn opens and closes databases in this one.
async fn turn(folder: &Path) -> laravel::Result<Turn> {
    let path = hidden(&folder.join("turn"), "");
    Ok(tokio::task::spawn_blocking(move || -> io::Result<Turn> {
        loop {
            let file = place::private_file(&path)?;
            if let Err(error) = file.lock() {
                tracing::debug!(%error, "this disk can't lock files");
                return Ok(Turn { _file: None, path });
            }
            // Whoever had it before has removed it.
            if is_still_there(&file, &path)? {
                return Ok(Turn {
                    _file: Some(file),
                    path,
                });
            }
        }
    })
    .await??)
}

/// A hidden file of this run alone, and a database beside it. Both go away with it.
#[derive(Debug)]
pub struct Partial {
    /// Locked for as long as it's open, so that nobody takes it for one that was left behind.
    file: File,
    path: PathBuf,
}

impl Partial {
    /// For a file with this name.
    pub fn begin(name: &Path) -> io::Result<Self> {
        loop {
            let path = hidden(name, &format!(".{}", uuid7().simple()));
            // Somebody who cleans up can have it first.
            if let Taken::Certainly(file) | Taken::Perhaps(file) = take(&path)? {
                return Ok(Self { file, path });
            }
        }
    }

    /// Where a database can be for a while.
    pub fn database(&self) -> PathBuf {
        place::beside(&self.path, SQLITE)
    }
}

impl Drop for Partial {
    fn drop(&mut self) {
        // It's gone already when it got its real name. No other run ever has the hidden one.
        if let Err(error) = place::remove_database(&self.database()).and(place::remove(&self.path)) {
            tracing::warn!(
                %error,
                "`{}` couldn't be removed. Delete it, because it can have everything on the site in it",
                self.path.display()
            );
        }
    }
}

/// `.<name><id>.partial`, beside it.
fn hidden(name: &Path, id: &str) -> PathBuf {
    let mut hidden = std::ffi::OsString::from(".");
    hidden.push(name.file_name().unwrap_or_default());
    hidden.push(id);
    hidden.push(PARTIAL);
    place::folder(name).join(hidden)
}

/// A backup that hasn't got its name yet.
struct NewFile {
    partial: Partial,
    to: PathBuf,
}

impl NewFile {
    fn begin(to: &Path, overwrite: bool) -> laravel::Result<Self> {
        if to.is_dir() {
            return Err(laravel::Error::msg(format!(
                "`{}` is a folder. Add a name for the file, such as `{}`.",
                to.display(),
                to.join("site.tar").display()
            )));
        }
        // Before anything else, because a backup can take a while.
        if to.symlink_metadata().is_ok() {
            if !overwrite {
                return Err(laravel::Error::msg(format!(
                    "`{}` is there already. Choose another name, or add `--overwrite` to replace it.",
                    to.display()
                )));
            }
            if !to.is_file() {
                return Err(laravel::Error::msg(format!(
                    "`{}` isn't a backup, and not even a file. Choose another name. No backup was made.",
                    to.display()
                )));
            }
        }
        if to.file_name().is_none() {
            return Err(laravel::Error::msg("a backup needs a name"));
        }
        let begin = || {
            clear_abandoned(to)?;
            Partial::begin(to)
        };
        let partial = begin().with_context(|| format!("`{}` can't be written", to.display()))?;
        Ok(Self {
            partial,
            to: to.to_owned(),
        })
    }

    /// Take the place that was found, unless something else came there meanwhile.
    fn replace(&self, place: &Place) -> laravel::Result<bool> {
        if Seen::at(&place.at)? != place.seen {
            return Ok(false);
        }
        std::fs::rename(&self.partial.path, &place.at)?;
        place::sync_folder(place::folder(&place.at))?;
        Ok(true)
    }

    /// Take the name that nothing had. Unlike a new name, a second name never replaces a file that somebody made
    /// meanwhile.
    fn take_free_name(&self) -> laravel::Result<()> {
        let partial = &self.partial.path;
        match std::fs::hard_link(partial, &self.to) {
            Ok(()) => std::fs::remove_file(partial)?,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                return Err(laravel::Error::msg(format!(
                    "`{}` is there now. Somebody else made it meanwhile, so it was left alone.",
                    self.to.display()
                )));
            }
            // Some disks have only one name for a file.
            Err(_) if self.to.symlink_metadata().is_err() => std::fs::rename(partial, &self.to)?,
            Err(error) => return Err(error.into()),
        }
        place::sync_folder(place::folder(&self.to))?;
        Ok(())
    }
}

/// Whether a file is this program's alone.
enum Taken {
    Certainly(File),
    /// The disk can't lock files.
    Perhaps(File),
    No,
}

/// Open a file for this program alone.
fn take(path: &Path) -> io::Result<Taken> {
    loop {
        let file = place::private_file(path)?;
        match Lock::of(file.try_lock()) {
            Lock::Taken => {}
            Lock::Refused => return Ok(Taken::No),
            Lock::Impossible => return Ok(Taken::Perhaps(file)),
        }
        // Whoever had it may have given it its real name just before this got it.
        if is_still_there(&file, path)? {
            return Ok(Taken::Certainly(file));
        }
    }
}

fn is_still_there(file: &File, path: &Path) -> io::Result<bool> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        let open = file.metadata()?;
        Ok(match std::fs::symlink_metadata(path) {
            Ok(there) => (there.dev(), there.ino()) == (open.dev(), open.ino()),
            Err(_) => false,
        })
    }
    #[cfg(not(unix))]
    {
        let _ = (file, path);
        Ok(true)
    }
}

/// The hidden files in a folder that backups are written to at first.
fn partials(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match std::fs::read_dir(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut found = Vec::new();
    for entry in entries {
        let path = entry?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if name.starts_with('.') && name.ends_with(PARTIAL) {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

/// Remove what programs that were stopped have left in the folder of our own backups.
pub fn sweep(folder: &Path) -> io::Result<()> {
    partials(folder)?.iter().try_for_each(|path| remove_abandoned(path))
}

/// Remove what earlier runs left that were killed while they wrote a backup with this name.
fn clear_abandoned(to: &Path) -> io::Result<()> {
    let first = hidden(to, "");
    let own = first.to_string_lossy();
    let own = own.strip_suffix(PARTIAL).unwrap_or_default();
    for path in partials(place::folder(to))? {
        let name = path.to_string_lossy();
        let id = name.strip_prefix(own).and_then(|end| end.strip_suffix(PARTIAL));
        // Older versions gave all of them the same name.
        let is_own =
            |id: &str| id.is_empty() || (id.len() == 33 && id[1..].bytes().all(|byte| byte.is_ascii_hexdigit()));
        if id.is_some_and(is_own) {
            remove_abandoned(&path)?;
        }
    }
    Ok(())
}

/// Remove a hidden file, unless a run that is still going has it. That one holds a lock. On a disk without locks nobody
/// can tell, so nothing is removed there.
fn remove_abandoned(path: &Path) -> io::Result<()> {
    if let Taken::Certainly(_ours) = take(path)? {
        place::remove_database(&place::beside(path, SQLITE))?;
        place::remove(path)?;
    }
    Ok(())
}

/// What is left in anybody's folder by backups that were killed, as far as their names say. It's only for people to
/// look at: such a file can have everyone's data in it, but nobody knows for certain that it's ours.
#[derive(Debug, Default)]
pub struct Left {
    /// No run has these any more.
    pub behind: Vec<PathBuf>,
    /// This disk has no locks, so another run may still write them.
    pub perhaps: Vec<PathBuf>,
}

pub fn left_in(folder: &Path) -> Left {
    let mut left = Left::default();
    for path in partials(folder).unwrap_or_default() {
        let Ok(file) = File::open(&path) else { continue };
        match Lock::of(file.try_lock_shared()) {
            Lock::Taken => left.behind.push(path),
            Lock::Impossible => left.perhaps.push(path),
            Lock::Refused => {}
        }
    }
    left
}

/// What a backup says about itself.
pub fn about(holds: Holds, version: String) -> laravel::Result<About> {
    let made_by = env!("CARGO_PKG_VERSION").to_owned();
    Ok(About::new(
        holds,
        version,
        made_by,
        place::time(),
        Some(super::key::today()?),
    ))
}

#[cfg(test)]
mod tests {
    use super::{NewFile, Partial, Place, Seen};

    /// Between looking at the earlier file and taking its name, another run can have been faster.
    #[test]
    fn only_the_file_that_was_looked_at_is_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let to = folder.path().join("site.tar");
        std::fs::write(&to, "looked at").unwrap();
        let new = NewFile::begin(&to, true).unwrap();
        let place = Place {
            seen: Seen::at(&to).unwrap(),
            ..Place::free(&to)
        };
        let other = folder.path().join("other");
        std::fs::write(&other, "nobody has looked at this").unwrap();
        std::fs::rename(&other, &to).unwrap();
        assert!(!new.replace(&place).unwrap());
        assert_eq!(std::fs::read(&to).unwrap(), b"nobody has looked at this");
        // Nor what came where nothing was.
        assert!(!new.replace(&Place::free(&to)).unwrap());
        let place = Place {
            seen: Seen::at(&to).unwrap(),
            ..Place::free(&to)
        };
        assert!(new.replace(&place).unwrap());
        assert_eq!(std::fs::read(&to).unwrap(), b"");
    }

    /// Whoever cleans up never takes the file of a run that is still going.
    #[test]
    fn each_run_has_a_file_of_its_own_and_takes_away_only_what_was_left() {
        let folder = tempfile::tempdir().unwrap();
        let to = folder.path().join("site.tar");
        let live = Partial::begin(&to).unwrap();
        // One of an older version, and one that was killed.
        let left = [
            ".site.tar.partial",
            ".site.tar.00000000000000000000000000000000.partial",
        ];
        for name in left {
            std::fs::write(folder.path().join(name), "half").unwrap();
        }
        let others = folder.path().join(".site.tar.mine.partial");
        std::fs::write(&others, "somebody's").unwrap();
        let new = NewFile::begin(&to, false).unwrap();
        assert!(live.path.exists() && others.exists() && new.partial.path != live.path);
        assert!(left.iter().all(|name| !folder.path().join(name).exists()));
    }
}
