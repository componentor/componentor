//! What becomes of something earlier when something newer could take its place (record 0010, decision 19).
//!
//! [`rule`] decides it for every kind: an earlier backup whose name a new one wants, a copy from before an upgrade that
//! there is no more room for, and a site that `restore` replaced.
//!
//! | The earlier one | [`Fate`] | `backup --overwrite` | a copy before an upgrade | `restore:clean-up --force` |
//! |---|---|---|---|---|
//! | isn't a backup, is from another site, or from this one before it was emptied | `Stays` | the new one goes beside it | it stays, and isn't counted | nothing is deleted |
//! | can't be read or compared, or is empty | `IsKept` | it gets another name | it stays | nothing is deleted |
//! | has anything that people made and the new one lacks, or has a newer or another version of it, or a good file | `IsKept` | the same | it stays | nothing is deleted |
//! | has nothing that the new one lacks | `MayGo` | it's replaced | it goes when there are too many | it goes |
//!
//! What it's compared with has been read back from the disk by then, or is the site's own database after a check, so
//! that is known to be whole. Only a person can say that something else goes.

use std::fmt;
use std::fs::File;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use laravel::db::DatabaseManager;

use super::archive::{Archive, Entry, Refused};
use super::content::Content;
use super::likeness::{Lack, Likeness, Missing};
use super::place::{self, Open};
use super::restore;
use super::stored::{self, Pictures};

/// What stays for certain: a new backup that is whole, or the site itself.
#[derive(Debug, Default)]
pub struct Newer {
    pub has: Likeness,
    /// What the site's database knows about its pictures.
    pub known: Pictures,
}

/// What becomes of the earlier one.
#[derive(Debug, PartialEq, Eq)]
pub enum Fate {
    /// Nothing is there, or nothing that the newer one lacks.
    MayGo,
    IsKept(Why),
    /// It isn't even an earlier one of the same.
    Stays(Foreign),
}

/// The rule. Nothing earlier goes away without it, or without a person who says so.
pub fn rule(newer: &Newer, earlier: Result<&Likeness, Why>) -> Fate {
    let earlier = match earlier {
        Ok(earlier) => earlier,
        Err(why) => return Fate::IsKept(why),
    };
    if let Some(lack) = newer.has.lacks_altogether(earlier) {
        return Fate::Stays(Foreign::Lack(lack));
    }
    let missing = newer.has.lacks(earlier, &newer.known);
    if missing.is_nothing() {
        Fate::MayGo
    } else {
        Fate::IsKept(Why::HasMore(Box::new(missing)))
    }
}

/// Why it's kept. After "it".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    Empty,
    /// Something is wrong with it, and nobody knows what it has.
    Unreadable(String),
    HasMore(Box<Missing>),
}

impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.beside("the new one"))
    }
}

impl Why {
    /// The same, where the newer one is called something else.
    pub fn beside(&self, newer: &str) -> String {
        match self {
            Self::Empty => "is empty".to_owned(),
            Self::Unreadable(error) => {
                format!("can't be compared with {newer}: {}", error.trim_end_matches('.'))
            }
            Self::HasMore(missing) => format!("has {}", missing.beside(newer)),
        }
    }

    /// When a person may delete it.
    pub const fn may_go(&self) -> &'static str {
        match self {
            Self::Empty => "There is nothing in it, so you may delete it.",
            Self::Unreadable(_) => {
                "It may still have good parts. Delete it when you're sure that you need nothing in it."
            }
            Self::HasMore(_) => {
                "If all of that was deleted on purpose, or you don't need it, you may delete that file. If not, it may \
                 be the only one that has it."
            }
        }
    }
}

/// Why it isn't ours to touch. After "it".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Foreign {
    NoBackup,
    Lack(Lack),
}

impl fmt::Display for Foreign {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoBackup => f.write_str("isn't a backup, so it's never overwritten"),
            Self::Lack(lack) => lack.fmt(f),
        }
    }
}

/// Where a new backup goes.
#[derive(Debug)]
pub struct Place {
    pub at: PathBuf,
    pub older: Option<Older>,
    pub instead: Option<Instead>,
    /// What had the name when it was decided that it may go. Nothing else may go in its place.
    pub seen: Option<Seen>,
}

impl Place {
    /// A name that nothing has.
    pub fn free(at: &Path) -> Self {
        Self {
            at: at.to_owned(),
            older: None,
            instead: None,
            seen: None,
        }
    }
}

/// An earlier file that got another name, so that the new backup could have its own.
#[derive(Debug)]
pub struct Older {
    pub at: PathBuf,
    pub why: Why,
}

/// Why a backup didn't get its name.
#[derive(Debug)]
pub struct Instead {
    /// Where the new one is.
    pub at: PathBuf,
    /// About the earlier one.
    pub why: Foreign,
}

/// Which file has a name, and how it was at that moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    #[cfg(unix)]
    file: (u64, u64),
    size: u64,
    changed: Option<SystemTime>,
}

impl Seen {
    pub fn at(path: &Path) -> io::Result<Option<Self>> {
        let about = match path.symlink_metadata() {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            about => about?,
        };
        Ok(Some(Self {
            #[cfg(unix)]
            file: {
                use std::os::unix::fs::MetadataExt as _;
                (about.dev(), about.ino())
            },
            size: about.len(),
            changed: about.modified().ok(),
        }))
    }
}

/// Find a place for the new backup, and make room there. Nothing is lost if everything stops after this: an earlier
/// file that may not go has another name by then. `scratch` is a file that may be written for a moment.
pub async fn make_way(to: &Path, new: &Newer, manager: &DatabaseManager, scratch: &Path) -> laravel::Result<Place> {
    let mut place = Place::free(to);
    let mut why_not = None;
    let mut number = 1;
    loop {
        place.seen = Seen::at(&place.at)?;
        match look(&place.at, new, manager, scratch).await? {
            // The new one takes the place of a link, and what it leads to is still there.
            Fate::MayGo | Fate::IsKept(_) if place.at.is_symlink() => {}
            Fate::MayGo => {}
            Fate::IsKept(why) => {
                let at = rename_older(&place.at)?;
                // The old name is still there, unless this disk has only one for a file.
                place.seen = Seen::at(&place.at)?.and(Seen::at(&at)?);
                place.older = Some(Older { at, why });
            }
            Fate::Stays(why) => {
                why_not.get_or_insert(why);
                let end = if number == 1 {
                    ".new".to_owned()
                } else {
                    format!(".new-{number:02}")
                };
                place.at = place::beside(to, &end);
                number += 1;
                continue;
            }
        }
        place.instead = why_not.map(|why| Instead {
            at: place.at.clone(),
            why,
        });
        return Ok(place);
    }
}

/// What the [`rule`] says about a file.
pub async fn look(path: &Path, new: &Newer, manager: &DatabaseManager, scratch: &Path) -> laravel::Result<Fate> {
    if path
        .symlink_metadata()
        .is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
    {
        return Ok(Fate::MayGo);
    }
    if is_foreign(path) {
        return Ok(Fate::Stays(Foreign::NoBackup));
    }
    let earlier = read(path, manager, scratch).await?;
    Ok(rule(new, earlier.as_ref().map_err(Clone::clone)))
}

/// Read all of an earlier backup, or say why that can't be done.
async fn read(path: &Path, manager: &DatabaseManager, scratch: &Path) -> laravel::Result<Result<Likeness, Why>> {
    let unreadable = |why: String| Ok(Err(Why::Unreadable(why)));
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) => return unreadable(error.to_string()),
    };
    if file.metadata().is_ok_and(|about| about.len() == 0) {
        return Ok(Err(Why::Empty));
    }
    let archive = match tokio::task::spawn_blocking(move || Archive::check(file)).await? {
        Ok(archive) => archive,
        Err(Refused::NotOne) => return unreadable("its beginning is damaged".into()),
        Err(refused) => return unreadable(refused.to_string()),
    };
    let mut found = None;
    if let Some(database) = &archive.database {
        let content = content_of(&archive, database, manager, scratch).await;
        place::remove_database(scratch)?;
        match content {
            Ok(content) => found = Some(content),
            Err(error) => return unreadable(format!("{error:#}")),
        }
    }
    Ok(Ok(Likeness::of_archive(&archive, found)))
}

/// What is in the database of a backup.
async fn content_of(
    archive: &Archive,
    database: &Entry,
    manager: &DatabaseManager,
    scratch: &Path,
) -> laravel::Result<Content> {
    place::remove_database(scratch)?;
    place::need_room(place::folder(scratch), database.size)?;
    restore::unpack(archive, database, scratch).await?;
    let db = place::open(manager, scratch, Open::ToRead).await?;
    let looked = async {
        stored::look_through(&db).await?;
        Content::of_earlier(&db).await
    };
    let looked = looked.await;
    db.close().await;
    looked
}

/// Whether a file is none of ours, so that `--overwrite` leaves it alone. A damaged backup is still ours, and so is
/// what a full disk or a power cut leaves of one: nothing at all, or only zeros.
fn is_foreign(path: &Path) -> bool {
    // Opening something else than a file could wait forever.
    if !path.is_file() {
        return true;
    }
    let Ok(mut file) = File::open(path) else {
        // Nobody can tell, and it isn't lost: it gets another name.
        return false;
    };
    match Archive::about(&mut file) {
        Err(Refused::NotOne) => {}
        _ => return false,
    }
    let mut start = Vec::new();
    let read = File::open(path).and_then(|file| file.take(512).read_to_end(&mut start));
    let is_ours = read.is_err() || start.starts_with(b"backup.json\0") || start.iter().all(|byte| *byte == 0);
    !is_ours
}

const OLDER: &str = ".older-";

/// Give an earlier backup another name.
fn rename_older(to: &Path) -> io::Result<PathBuf> {
    let first = place::beside(to, &format!("{OLDER}{}", place::stamp()));
    let mut older = first.clone();
    let mut number = 2;
    loop {
        match std::fs::hard_link(to, &older) {
            Ok(()) => break,
            // This disk has only one name for a file.
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists && older.symlink_metadata().is_err() => {
                std::fs::rename(to, &older)?;
                break;
            }
            Err(_) => {
                older = place::beside(&first, &format!("-{number:02}"));
                number += 1;
            }
        }
    }
    place::sync_folder(place::folder(to))?;
    Ok(older)
}

/// The earlier backups that were kept beside one with this name, as far as their names say, and how large they are.
pub fn kept_beside(to: &Path) -> io::Result<Vec<(PathBuf, u64)>> {
    let own = to.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut found = Vec::new();
    for entry in std::fs::read_dir(place::folder(to))? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some((beside, time)) = name.strip_prefix(&own).and_then(|end| end.split_once(OLDER)) else {
            continue;
        };
        let is_number = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit() || byte == b'-');
        if (beside.is_empty() || beside.strip_prefix(".new").is_some_and(is_number)) && is_number(time) {
            found.push((entry.path(), entry.metadata()?.len()));
        }
    }
    found.sort();
    Ok(found)
}
