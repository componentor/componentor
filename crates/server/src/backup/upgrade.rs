//! A copy of the database before every upgrade (record 0010, decisions 13 to 16).

use std::path::{Path, PathBuf};

use componentor_migrations::{KeepCopy, Release, Working};
use laravel::config::config;
use laravel::db::{Connection, DatabaseManager, Driver};

use super::archive::{Archive, Holds};
use super::earlier::{self, Fate, Newer, Why};
use super::make::{self, Partial, Wanted, make};
use super::{owner, place, stored};
use crate::config::copies::Copies;
use crate::config::updates::Updates;

const START: &str = "before-migrating-";
const END: &str = ".tar";
/// Has the name of the newest copy when an upgrade was last finished. Later copies are from before upgrades that
/// failed, and the first of those is from before all of them.
const FINISHED: &str = ".finished";
/// How many are kept. One of them is always the oldest since the last upgrade that was finished. More stay when the
/// [rule](earlier::rule) says that they may not go.
pub const KEPT: usize = 3;

/// Makes the copy of a SQLite database, and asks about that of any other.
#[derive(Debug)]
pub struct BeforeMigrating;

impl KeepCopy for BeforeMigrating {
    /// The site has been back from that version, which left the database as it was. A starter from before 0.3.0 doesn't
    /// know that, and asks the version that runs.
    fn newer(&self, database: Release) -> Option<PathBuf> {
        #[cfg(unix)]
        return crate::updates::starter::newer_for(database);
        #[cfg(not(unix))]
        return None;
    }

    fn needs_word<'a>(&'a self, db: &'a Connection) -> Working<'a, Option<String>> {
        Box::pin(async move {
            // Only a real site has something to lose, and a new one doesn't yet.
            let settings = config();
            let asks = db.driver() != Driver::Sqlite
                && settings.app.env.is_production()
                && !settings.section::<Copies>().exist
                && stored::has_content(db).await?;
            Ok(asks.then(|| {
                format!(
                    "This changes the database, and Componentor can't copy a {} database itself. {} makes a copy. \
                     Where nobody can answer, the setting `DATABASE_COPY_EXISTS=true` says that there always is one.",
                    db.driver_name(),
                    own_tool(db.driver()),
                )
            }))
        })
    }

    fn make<'a>(
        &'a self,
        db: &'a Connection,
        from: Option<Release>,
        say: &'a mut (dyn FnMut(&str) + Send),
    ) -> Working<'a, ()> {
        Box::pin(async move {
            let (Some(from), Some(database)) = (from, place::sqlite_file(db)) else {
                return Ok(());
            };
            // The host has a backup of the whole site from before this, and the disk of a hosted site is small.
            if config().section::<Updates>().by_host || !stored::has_content(db).await? {
                return Ok(());
            }
            let manager = laravel::resolve::<DatabaseManager>().await?;
            let copied = copy(db, &manager, &database, from).await?;
            say(&match copied.copy {
                Copy::New(path) => format!("The database as it was is in `{}`.", path.display()),
                Copy::Same(path) => format!(
                    "The database hasn't changed since the last copy, which is in `{}`.",
                    path.display()
                ),
            });
            if !copied.stay.is_empty() {
                say(&format!(
                    "{} older than the {KEPT} that are kept stay there too, {} in all: they are of another site, have \
                     something that is gone now, or can't be read. Delete them yourself when you need nothing in them.",
                    match copied.stay.len() {
                        1 => "1 copy".to_owned(),
                        number => format!("{number} copies"),
                    },
                    place::size(copied.stay.iter().sum())
                ));
            }
            Ok(())
        })
    }

    fn finished<'a>(&'a self, db: &'a Connection) -> Working<'a, ()> {
        Box::pin(async move {
            let Some(database) = place::sqlite_file(db) else {
                return Ok(());
            };
            // Without this, the next failures only keep an older copy than they need.
            if let Err(error) = note_finished(&folder_beside(&database)) {
                tracing::warn!(%error, "couldn't write down that the upgrade is finished");
            }
            Ok(())
        })
    }
}

fn note_finished(folder: &Path) -> std::io::Result<()> {
    if !folder.is_dir() {
        return Ok(());
    }
    let Some(last) = copies(folder)?.pop() else {
        return Ok(());
    };
    let last = order(&last);
    if finished(folder)?.as_ref() == Some(&last) {
        return Ok(());
    }
    let new = folder.join(format!("{FINISHED}.new"));
    let mut file = place::private_file(&new)?;
    file.set_len(0)?;
    std::io::Write::write_all(&mut file, last.1.as_bytes())?;
    file.sync_all()?;
    std::fs::rename(new, folder.join(FINISHED))?;
    place::sync_folder(folder)
}

fn finished(folder: &Path) -> std::io::Result<Option<(u64, String)>> {
    match std::fs::read_to_string(folder.join(FINISHED)) {
        Ok(name) => Ok(Some(order_of(&name))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Whether a copy is newer than the last upgrade that was finished. Then the older ones may be needed yet.
pub(super) fn is_unfinished(folder: &Path, copies: &[PathBuf]) -> std::io::Result<bool> {
    let Some(last) = copies.last() else {
        return Ok(false);
    };
    Ok(finished(folder)?.is_none_or(|finished| order(last) > finished))
}

/// The program that comes with a database and copies it.
pub fn own_tool(driver: Driver) -> &'static str {
    match driver {
        Driver::Postgres => "`pg_dump`",
        Driver::MySql => "`mysqldump --single-transaction`",
        Driver::MariaDb => "`mariadb-dump --single-transaction`",
        Driver::Sqlite => "`backup`",
    }
}

struct Copied {
    copy: Copy,
    /// How large each one is that there is no more room for, and that may not go.
    stay: Vec<u64>,
}

enum Copy {
    New(PathBuf),
    /// The last one has the same in it, such as when an upgrade failed and is tried again and again. Another one
    /// would push out the copy from before it.
    Same(PathBuf),
}

async fn copy(db: &Connection, manager: &DatabaseManager, database: &Path, from: Release) -> laravel::Result<Copied> {
    let folder = own_folder(database)?;
    let old = copies(&folder)?;
    let to = next_name(&folder, &old, from)?;
    // Without its number, a copy is still known by its people.
    let site = owner::id(database).ok();
    let made = make(
        Wanted {
            db,
            manager,
            files: None,
            about: make::about(Holds::Database, from.to_string())?.from_site(site),
            database: Some(database),
            to: &to,
            overwrite: false,
        },
        &mut |_| {},
    )
    .await
    .map_err(|error| {
        error.context(
            "No copy of the database could be made, so nothing was changed. If you have one yourself, add \
             `--copy-exists`. What went wrong",
        )
    })?;
    if let Some(last) = old.last()
        && std::fs::metadata(last)?.len() == made.size
        && let Ok(archive) = Archive::check(std::fs::File::open(last)?)
        && archive.database.map(|database| database.hash) == made.database
    {
        place::remove(&to)?;
        return Ok(Copied {
            copy: Copy::Same(last.clone()),
            stay: Vec::new(),
        });
    }
    // The new one is there, so the upgrade can go on whatever happens now.
    let stay = make_room(&folder, old, &made.new, manager)
        .await
        .unwrap_or_else(|error| {
            tracing::warn!(
                error = format!("{error:#}"),
                "couldn't delete old copies of the database"
            );
            Vec::new()
        });
    Ok(Copied {
        copy: Copy::New(to),
        stay,
    })
}

/// Delete the oldest copies when there are too many, and only those that have nothing which the new one lacks. The
/// others stay, and so do those of another site, which aren't counted. Returns how large each of these is.
async fn make_room(
    folder: &Path,
    old: Vec<PathBuf>,
    new: &Newer,
    manager: &DatabaseManager,
) -> laravel::Result<Vec<u64>> {
    if old.len() < KEPT {
        return Ok(Vec::new());
    }
    let scratch = Partial::begin(&folder.join("comparing"))?;
    let mut stay = Vec::new();
    let mut own = Vec::new();
    for path in old {
        match earlier::look(&path, new, manager, &scratch.database()).await? {
            Fate::Stays(_) => stay.push(path),
            fate => own.push((path, fate)),
        }
    }
    let finished = finished(folder)?;
    let is_since = |path: &Path| finished.as_ref().is_none_or(|finished| order(path) > *finished);
    // The first good one. One that was damaged meanwhile is no reason to delete a later one that wasn't.
    let is_good = |fate: &Fate| !matches!(fate, Fate::IsKept(Why::Empty | Why::Unreadable(_)));
    let all: Vec<PathBuf> = own.iter().map(|(path, _)| path).chain(&stay).cloned().collect();
    let is_free = |path: &Path| !place::is_led_to(path, all.iter().map(PathBuf::as_path));
    let first = own.iter().position(|(path, fate)| is_since(path) && is_good(fate));
    if let Some(first) = first {
        own.remove(first);
    }
    // The new one was read back just now, so it's good.
    let others = KEPT - 1 - usize::from(first.is_some());
    let too_many = own.len().saturating_sub(others);
    for (path, fate) in own.drain(..too_many) {
        if fate == Fate::MayGo && is_free(&path) {
            place::remove(&path)?;
        } else {
            stay.push(path);
        }
    }
    stay.iter().map(|path| Ok(std::fs::metadata(path)?.len())).collect()
}

/// What copies are sorted by: a number that only rises, because a clock can be set back. It's in their names, such as
/// `before-migrating-000012-20261223-141530-from-0.1.0.tar`. Older versions wrote only the time, and theirs come first.
fn order(copy: &Path) -> (u64, String) {
    order_of(&copy.file_stem().unwrap_or_default().to_string_lossy())
}

fn order_of(name: &str) -> (u64, String) {
    let mut parts = name.strip_prefix(START).unwrap_or_default().split('-');
    let is_time = |date: &str, time: Option<&str>| date.len() == 8 && time.is_some_and(|time| time.len() == 6);
    let number = match parts.next() {
        Some(first) if !is_time(first, parts.next()) => first.parse().unwrap_or(0),
        _ => 0,
    };
    (number, name.to_owned())
}

/// The name of the next copy. The newest one is never deleted, and the last finished upgrade remembers its number too.
fn next_name(folder: &Path, old: &[PathBuf], from: Release) -> laravel::Result<PathBuf> {
    let last = old.last().map(|path| order(path).0);
    let finished = finished(folder)?.map(|(number, _)| number);
    let number = last.max(finished).unwrap_or(0) + 1;
    Ok(folder.join(format!("{START}{number:06}-{}-from-{from}{END}", place::stamp())))
}

/// The copies in a folder, the oldest first.
pub(super) fn copies(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(START) && name.ends_with(END) {
            found.push(entry.path());
        }
    }
    found.sort_by_key(|path| order(path));
    Ok(found)
}

pub fn folder_beside(database: &Path) -> PathBuf {
    place::folder(database).join("backups")
}

/// The folder for backups that got no other place, without what programs that were stopped left there.
pub fn own_folder(database: &Path) -> laravel::Result<PathBuf> {
    let folder = folder_beside(database);
    place::private_folder(&folder)?;
    make::sweep(&folder)?;
    Ok(folder)
}

/// A name in the folder with the time in it, that nothing has yet.
pub fn free_name(folder: &Path, start: &str, end: &str) -> PathBuf {
    let stamp = place::stamp();
    let mut name = folder.join(format!("{start}{stamp}{end}{END}"));
    let mut number = 2;
    while name.exists() {
        name = folder.join(format!("{start}{stamp}{end}-{number:02}{END}"));
        number += 1;
    }
    name
}
