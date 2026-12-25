//! What a restored site replaced (record 0010, decision 10). It stays until somebody says that it can go, or until
//! nobody can need it any more ([`aging`](super::aging)).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use componentor_core::files::{FileKey, FilePath};
use componentor_core::ports::Files as _;
use componentor_migrations::Migrator;
use futures_util::StreamExt as _;
use laravel::ErrorContext as _;
use laravel::config::config;
use laravel::db::{Connection, DatabaseManager};

use super::content::Content;
use super::earlier::{self, Fate, Newer, Why};
use super::likeness::Likeness;
use super::place::{self, OF_SQLITE, Open};
use super::restore::is_sqlite;
use super::stored::{self, Pictures, Verdict};
use crate::files::FilesOn;
use crate::migrations::SITE;

pub(super) const REPLACED: &str = ".replaced-";
/// Files of pictures that had something else in them than the backup.
const FILES: &str = ".files";

/// What the names of kept files begin with: the site's database, or for other databases a name in the site's storage.
pub fn base(db: &Connection) -> PathBuf {
    place::sqlite_file(db).unwrap_or_else(|| config().app.base_path.join("storage/app/pictures"))
}

/// Everything that can be there under the name of one replaced site.
fn parts(name: &Path) -> impl Iterator<Item = PathBuf> {
    [""].into_iter()
        .chain(OF_SQLITE)
        .chain([FILES])
        .map(|end| place::beside(name, end))
}

fn is_there(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// What to show people of a name: the database, or else the first thing there is.
pub fn shown(name: &Path) -> PathBuf {
    let there = parts(name).find(|part| is_there(part));
    there.unwrap_or_else(|| name.to_owned())
}

/// A name that nothing has yet.
pub fn new_name(base: &Path) -> PathBuf {
    let first = place::beside(base, &format!("{REPLACED}{}", place::stamp()));
    let mut name = first.clone();
    let mut number = 2;
    while parts(&name).any(|part| is_there(&part)) {
        name = place::beside(&first, &format!("-{number:02}"));
        number += 1;
    }
    name
}

/// The old database under its second name, while the first is given to another one.
#[derive(Debug)]
pub struct Moved<'a> {
    place: &'a Path,
    kept: &'a Path,
    has_database: bool,
    /// What SQLite had beside it. Only the new names are left of these.
    beside: Vec<&'static str>,
    /// Whether the new database has the place.
    is_replaced: bool,
}

impl<'a> Moved<'a> {
    /// Give the database at `place` a second name, and move away what is beside it. A new database would be spoiled by
    /// that, and it may be all that is left of the old one. When this fails, everything is as it was.
    pub fn begin(place: &'a Path, kept: &'a Path) -> laravel::Result<Self> {
        let mut moved = Self {
            place,
            kept,
            has_database: false,
            beside: Vec::new(),
            is_replaced: false,
        };
        match moved.go() {
            Ok(()) => Ok(moved),
            Err(error) => Err(moved.back_after(error.into())),
        }
    }

    fn go(&mut self) -> io::Result<()> {
        // The name was free when it was chosen, but a person can have thought for a while since then.
        if parts(self.kept).any(|part| is_there(&part) && part != files_of(self.kept)) {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        if is_there(self.place) {
            self.has_database = true;
            if std::fs::hard_link(self.place, self.kept).is_err() {
                // This disk has only one name for a file.
                copy(self.place, self.kept)?;
            }
        }
        for end in OF_SQLITE {
            let from = place::beside(self.place, end);
            if is_there(&from) {
                std::fs::rename(from, place::beside(self.kept, end))?;
                self.beside.push(end);
            }
        }
        place::sync_folder(place::folder(self.place))
    }

    /// Give the place to the database `new`.
    pub fn replace_by(&mut self, new: &Path) -> io::Result<()> {
        std::fs::rename(new, self.place)?;
        self.is_replaced = true;
        place::sync_folder(place::folder(self.place))
    }

    /// Whether SQLite had something beside the old database.
    pub fn has_more(&self) -> bool {
        !self.beside.is_empty()
    }

    /// Put everything back where it was, and say so with the error.
    pub fn back_after(self, error: laravel::Error) -> laravel::Error {
        match self.back() {
            Ok(()) => error.context("The site is as it was"),
            Err(second) => error.context(format!(
                "The site that was here couldn't be put back either ({second}). It's in `{}`",
                self.kept.display()
            )),
        }
    }

    fn back(&self) -> io::Result<()> {
        if self.is_replaced {
            // Everything of the old one was moved before, so this is of the new one.
            for end in OF_SQLITE {
                place::remove(&place::beside(self.place, end))?;
            }
            if self.has_database {
                std::fs::rename(self.kept, self.place)?;
            } else {
                place::remove(self.place)?;
            }
        } else if self.has_database {
            // Only the second name, or a copy.
            place::remove(self.kept)?;
        }
        for end in &self.beside {
            std::fs::rename(place::beside(self.kept, end), place::beside(self.place, end))?;
        }
        place::sync_folder(place::folder(self.place))
    }

    /// Remove the second name of a database that nobody would miss.
    pub fn forget(self) -> io::Result<()> {
        place::remove(self.kept)
    }
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    let mut to = place::private_file(to)?;
    io::copy(&mut std::fs::File::open(from)?, &mut to)?;
    to.sync_all()
}

/// Keep a file of a picture that is about to get other content.
pub async fn keep_file(files: &FilesOn, path: &FilePath, kept: &Path) -> laravel::Result<()> {
    let keeping = async {
        let to = place::beside(kept, FILES).join(path.as_str());
        place::private_folder(place::folder(&to))?;
        // Its other name needs no room, and works for one that can't be read too.
        if let Some(folder) = files.folder()?
            && std::fs::hard_link(place::folder(&folder).join(path.as_str()), &to).is_ok()
        {
            return Ok(());
        }
        let mut options = OpenOptions::new();
        let mut file = options.create_new(true).write(true).open(&to)?;
        let mut stored = files.open(path).await?.stream;
        while let Some(piece) = stored.next().await {
            file.write_all(&piece?)?;
        }
        file.sync_all()?;
        Ok::<_, laravel::Error>(())
    };
    keeping
        .await
        .with_context(|| format!("`{path}` is damaged and couldn't be kept, so it wasn't replaced"))
}

/// Whether files of pictures were kept under this name.
pub fn has_files(kept: &Path) -> bool {
    is_there(&place::beside(kept, FILES))
}

/// One that is kept. It can also be only a part, such as what was beside a database that was gone.
#[derive(Debug)]
pub struct Kept {
    pub name: PathBuf,
    pub bytes: u64,
}

impl Kept {
    pub fn shown(&self) -> PathBuf {
        shown(&self.name)
    }

    pub(super) fn has_database(&self) -> bool {
        is_there(&self.name)
    }

    /// Look into its database. Not when that isn't one: SQLite would take an empty file for a new database, and what was
    /// left beside it can be all of a site.
    async fn open(&self, manager: &DatabaseManager) -> laravel::Result<Connection> {
        if !is_there(&self.name) || !is_sqlite(&self.name)? {
            return Err(laravel::Error::msg("its database is gone or damaged"));
        }
        place::open(manager, &self.name, Open::ToRead).await
    }

    /// The keys of all files that its database knows.
    pub(super) async fn keys(&self, manager: &DatabaseManager) -> laravel::Result<HashSet<FileKey>> {
        let old = self.open(manager).await?;
        let keys = stored::all_keys(&old).await;
        old.close().await;
        keys
    }
}

/// Everything that was replaced, the oldest first.
pub fn list(base: &Path) -> io::Result<Vec<Kept>> {
    let mut start = base.file_name().unwrap_or_default().to_owned();
    start.push(REPLACED);
    let start = start.to_string_lossy().into_owned();
    let mut found = BTreeMap::new();
    let entries = match std::fs::read_dir(place::folder(base)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(rest) = name.strip_prefix(&start) else {
            continue;
        };
        let ends = OF_SQLITE.into_iter().chain([FILES]);
        let end = ends.into_iter().find(|end| rest.ends_with(end)).unwrap_or_default();
        let time = &rest[..rest.len() - end.len()];
        // The time and a number. Anything else isn't ours.
        if time.is_empty() || !time.bytes().all(|byte| byte.is_ascii_digit() || byte == b'-') {
            continue;
        }
        let name = place::folder(base).join(format!("{start}{time}"));
        *found.entry(name).or_insert(0) += size(&entry.path())?;
    }
    Ok(found.into_iter().map(|(name, bytes)| Kept { name, bytes }).collect())
}

fn size(path: &Path) -> io::Result<u64> {
    let there = path.symlink_metadata()?;
    if !there.is_dir() {
        return Ok(there.len());
    }
    std::fs::read_dir(path)?.try_fold(0, |all, entry| Ok(all + size(&entry?.path())?))
}

/// The site that stays when the replaced ones go.
#[derive(Debug)]
pub struct Current {
    db: Connection,
    pub people: u64,
    pub entries: u64,
    pub pictures: u64,
}

impl Current {
    /// Look at the site's own database, and make certain that it's a whole one with a site in it. Without that, every
    /// picture would seem to belong only to a replaced site. The other result says what is wrong.
    ///
    /// It's never made by this, and nothing in it changes.
    pub async fn look(database: &Path, manager: &DatabaseManager) -> laravel::Result<Result<Self, String>> {
        match std::fs::metadata(database) {
            Ok(file) if file.len() > 0 => {}
            Ok(_) => return Ok(Err("The site's own database is empty.".into())),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(Err("The site's own database is missing.".into()));
            }
            Err(error) => return Err(error.into()),
        }
        let looked = async {
            let db = place::open(manager, database, Open::ToRead).await?;
            stored::be_whole(&db).await?;
            // An older or a newer version may have its pictures in other tables.
            let waiting = Migrator::new(db.clone(), &SITE).plan_forward(None).await?.migrations;
            if !waiting.is_empty() {
                return Ok(Err(
                    "The site's own database isn't up to date. Run `migrate` first.".into()
                ));
            }
            Pictures::of(&db).await?;
            if !stored::has_content(&db).await? {
                return Ok(Err("The site here is new, and has nothing in it.".into()));
            }
            Ok::<_, laravel::Error>(Ok(Self {
                people: stored::count(&db, "users").await?,
                entries: stored::count(&db, "posts").await?,
                pictures: stored::count(&db, "media").await?,
                db,
            }))
        };
        Ok(looked
            .await
            .unwrap_or_else(|error| Err(format!("The site's own database can't be used: {error:#}."))))
    }

    pub(super) const fn db(&self) -> &Connection {
        &self.db
    }

    /// What it has at this moment, to compare something older with. `site` is its number.
    pub(super) async fn newer(&self, site: Option<String>) -> laravel::Result<Newer> {
        Ok(Newer {
            has: Likeness {
                site,
                ..Likeness::of(Content::of(&self.db).await?, &self.db).await?
            },
            known: Pictures::of(&self.db).await?,
        })
    }

    /// What the [rule](earlier::rule) says about a replaced site.
    pub async fn look_at(&self, kept: &Kept, manager: &DatabaseManager) -> laravel::Result<Fate> {
        let newer = self.newer(None).await?;
        // What SQLite had beside a database that was gone counts too. It could be all that is left of a site.
        let of_database = [""].into_iter().chain(OF_SQLITE);
        if !of_database
            .map(|end| place::beside(&kept.name, end))
            .any(|part| is_there(&part))
        {
            return look_at_files(kept, &newer.known);
        }
        let theirs = async {
            let old = kept.open(manager).await?;
            let theirs = async {
                stored::be_whole(&old).await?;
                Likeness::of(Content::of_earlier(&old).await?, &old).await
            };
            let theirs = theirs.await;
            old.close().await;
            theirs
        };
        let theirs = theirs.await.map_err(|error| Why::Unreadable(format!("{error:#}")));
        match earlier::rule(&newer, theirs.as_ref().map_err(Clone::clone)) {
            Fate::MayGo => look_at_files(kept, &newer.known),
            fate => Ok(fate),
        }
    }

    /// The files that only a replaced site has. Nothing when its database can't be read, because then nobody knows.
    pub async fn lacks(&self, kept: &Kept, manager: &DatabaseManager) -> laravel::Result<Option<Vec<FileKey>>> {
        let theirs = match kept.keys(manager).await {
            Ok(theirs) => theirs,
            Err(error) => {
                tracing::debug!(%error, "a replaced database can't be read");
                return Ok(None);
            }
        };
        let ours = stored::all_keys(&self.db).await?;
        Ok(Some(theirs.difference(&ours).cloned().collect()))
    }

    pub async fn close(self) {
        self.db.close().await;
    }
}

fn files_of(name: &Path) -> PathBuf {
    place::beside(name, FILES)
}

/// What the [rule](earlier::rule) says about the files that were kept because they aren't what they should be. They may
/// go when that's certain. For a copy of a picture, which has no checksum, it isn't.
pub fn look_at_files(kept: &Kept, known: &Pictures) -> laravel::Result<Fate> {
    let folder = files_of(&kept.name);
    let known: HashMap<_, _> = known
        .files
        .values()
        .flatten()
        .map(|known| (folder.join(known.path.as_str()), known))
        .collect();
    let mut unsure = 0;
    for file in files_in(&folder)? {
        let is_damaged = match std::fs::File::open(&file).and_then(stored::Content::read) {
            Ok(content) => known
                .get(&file)
                .is_some_and(|known| known.judge(content) == Verdict::Damaged),
            Err(_) => false,
        };
        unsure += usize::from(!is_damaged);
    }
    Ok(match unsure {
        0 => Fate::MayGo,
        1 => Fate::IsKept(Why::Unreadable(
            "nobody can tell whether 1 file of a picture is damaged".into(),
        )),
        _ => Fate::IsKept(Why::Unreadable(format!(
            "nobody can tell whether {unsure} files of pictures are damaged"
        ))),
    })
}

/// Every file in a folder and the folders in it. None without the folder.
fn files_in(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(folder) = folders.pop() {
        let entries = match std::fs::read_dir(&folder) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            entries => entries?,
        };
        for entry in entries {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                folders.push(entry.path());
            } else {
                found.push(entry.path());
            }
        }
    }
    Ok(found)
}

/// What came of removing one.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Removed {
    /// How many pictures were deleted that only the replaced site had.
    pub pictures: usize,
    /// The replaced database couldn't be read, so nobody knows which pictures only it had.
    pub is_unreadable: bool,
}

/// Remove a replaced site, with the files of pictures that the site doesn't have. Whoever calls this has asked the
/// [rule](earlier::rule) or a person. Without a `current` site, only
/// damaged files were kept, and no picture is deleted.
pub async fn remove(
    kept: &Kept,
    current: Option<&Current>,
    files: &FilesOn,
    manager: &DatabaseManager,
) -> laravel::Result<Removed> {
    let mut removed = Removed::default();
    if let Some(current) = current
        && is_there(&kept.name)
    {
        // Looked up again, because the site can run meanwhile.
        match current.lacks(kept, manager).await? {
            Some(theirs) => {
                for key in theirs {
                    files.delete_all(&key).await?;
                    removed.pictures += 1;
                }
            }
            None => removed.is_unreadable = true,
        }
    }
    // The database last: without it, nobody would know the pictures if this stops.
    match std::fs::remove_dir_all(place::beside(&kept.name, FILES)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    place::remove_database(&kept.name)?;
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::Moved;

    /// Where the disk has no locks, two restores can choose the same name.
    #[test]
    fn what_is_kept_already_is_never_written_over() {
        let folder = tempfile::tempdir().unwrap();
        let [place, kept] = ["database.sqlite", "database.sqlite.replaced-1"].map(|name| folder.path().join(name));
        for taken in ["", "-wal"] {
            let taken = super::place::beside(&kept, taken);
            std::fs::write(&place, "the site").unwrap();
            std::fs::write(super::place::beside(&place, "-wal"), "its log").unwrap();
            std::fs::write(&taken, "kept already").unwrap();
            assert!(Moved::begin(&place, &kept).is_err());
            assert_eq!(std::fs::read(&taken).unwrap(), b"kept already");
            assert_eq!(std::fs::read(&place).unwrap(), b"the site");
            assert!(super::place::beside(&place, "-wal").exists());
            std::fs::remove_file(taken).unwrap();
        }
    }
}
