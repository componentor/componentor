//! Where the database file of a SQLite site is, and the files beside it.
//!
//! | Name | What |
//! |---|---|
//! | `database.sqlite.in-use` | [locked](super::in_use) by every program that uses the database |
//! | `database.sqlite.backing-up` | locked while pictures are copied, so that none is deleted |
//! | `database.sqlite.restoring` | a restored database that isn't in place yet |
//! | `database.sqlite.replaced-<time>` | the database that a restored one replaced, with the files that SQLite had beside it |
//! | `database.sqlite.replaced-<time>.files` | damaged files of pictures that were replaced |
//! | `database.sqlite.id` | tells this site from another one that uses the same [storage](super::owner), and their backups |
//! | `database.sqlite.ages` | how long each old copy has been [here](super::aging) |
//! | `database.sqlite.counting` | locked by the one server that counts that time |
//! | `backups/` | backups that got no other place, and copies from before an upgrade |

use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

use laravel::ErrorContext as _;
use laravel::config::config;
use laravel::config::database::{ConnectionConfig, Source, SqliteOptions};
use laravel::db::{Connection, DatabaseManager};
use laravel::time::Timestamp;
use percent_encoding::percent_decode_str;

/// The file of a SQLite database, or nothing for another kind of database and for one in memory.
///
/// It comes from the settings, not from the database, because a damaged one can't be asked.
pub fn sqlite_file(db: &Connection) -> Option<PathBuf> {
    let file = match &db.configuration().source {
        Source::Sqlite(options) if !options.in_memory => options.filename.clone(),
        Source::Url(url) => {
            let (path, options) = match url.strip_prefix("sqlite:")?.split_once('?') {
                Some((path, options)) => (path, options),
                None => (url.strip_prefix("sqlite:")?, ""),
            };
            if options.split('&').any(|option| option == "mode=memory") {
                return None;
            }
            let path = path.strip_prefix("//").unwrap_or(path);
            PathBuf::from(percent_decode_str(path).decode_utf8_lossy().into_owned())
        }
        _ => return None,
    };
    if file.as_os_str().is_empty() || file == Path::new(":memory:") {
        return None;
    }
    Some(real(&config().app.base_path.join(file)))
}

/// The same file by its only name, so that everybody locks the same one beside it, and a link to it stays.
fn real(file: &Path) -> PathBuf {
    if let Ok(real) = file.canonicalize() {
        return real;
    }
    let folder = file.parent().and_then(|folder| folder.canonicalize().ok());
    match (folder, file.file_name()) {
        (Some(folder), Some(name)) => folder.join(name),
        _ => file.to_owned(),
    }
}

/// The file whose name is that of `file` with `end` after it.
pub fn beside(file: &Path, end: &str) -> PathBuf {
    let mut name = OsString::from(file);
    name.push(end);
    PathBuf::from(name)
}

pub fn folder(file: &Path) -> &Path {
    match file.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => folder,
        _ => Path::new("."),
    }
}

/// The time now, for names of files: `20261223-141530`, in UTC.
pub fn stamp() -> String {
    stamp_of(laravel::now().timestamp())
}

/// The same before there is an app, which has the time.
pub fn stamp_of(time: Timestamp) -> String {
    let digits: String = time.to_string().chars().filter(char::is_ascii_digit).take(14).collect();
    format!("{}-{}", &digits[..8], &digits[8..])
}

/// The time now, as people and programs read it: `2026-12-23T14:15:30Z`.
pub fn time() -> String {
    let now = laravel::now().timestamp().to_string();
    let second: String = now.chars().take(19).collect();
    format!("{second}Z")
}

/// Make sure that new and changed names in a folder are still there after a power cut.
pub fn sync_folder(folder: &Path) -> io::Result<()> {
    #[cfg(unix)]
    File::open(folder)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = folder;
    Ok(())
}

/// Open a file for writing that only its owner can read, and make it if it isn't there. A link with that name is
/// refused, because in a folder that others share it could lead anywhere.
pub fn private_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.create(true).truncate(false).read(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
        options
            .mode(0o600)
            .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits().cast_signed());
        let file = options.open(path)?;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        Ok(file)
    }
    #[cfg(not(unix))]
    options.open(path)
}

/// Make a folder that only its owner can look into, unless it's there.
pub fn private_folder(path: &Path) -> io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)
}

/// Remove a file that may not be there.
pub fn remove(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        done => done,
    }
}

/// What SQLite has beside a database. It can hold what isn't in the database yet, and spoils any other one.
pub const OF_SQLITE: [&str; 3] = ["-journal", "-wal", "-shm"];
pub(crate) const MIGRATING: &str = ".migrating";
/// Files of our own beside the database, by the end of their names. The last two have more after that.
const OURS: [&str; 8] = [
    MIGRATING,
    super::in_use::IN_USE,
    super::in_use::BACKING_UP,
    super::owner::ID,
    super::aging::AGES,
    super::aging::COUNTING,
    super::restore::RESTORING,
    super::replaced::REPLACED,
];

/// Remove a database that nobody uses, with what is beside it.
pub fn remove_database(path: &Path) -> io::Result<()> {
    for end in OF_SQLITE.into_iter().chain([MIGRATING]) {
        remove(&beside(path, end))?;
    }
    remove(path)
}

/// Whether a path is one of the site's own files, or in one of its own folders. Nothing else may be written there.
///
/// Files are compared as the disk knows them. So a link, a detour such as `x/../`, and another spelling on a disk
/// that ignores small and large letters are found too.
pub fn is_the_sites(path: &Path, database: Option<&Path>, folders: &[PathBuf], except: &[PathBuf]) -> bool {
    let is_in = |name: &Path, folders: &[PathBuf]| {
        name.ancestors().any(|part| {
            folders
                .iter()
                .any(|folder| part == folder || is_same_file(part, folder))
        })
    };
    // What is there now, and what would be there.
    let written = path.file_name().map(|name| real(folder(path)).join(name));
    written.into_iter().chain(path.canonicalize().ok()).any(|name| {
        if is_in(&name, except) {
            return false;
        }
        is_in(&name, folders) || database.is_some_and(|database| is_of(&name, database))
    })
}

/// Whether this is the database, or something that belongs to it.
fn is_of(path: &Path, database: &Path) -> bool {
    let text = |path: &Path| path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let own = text(database);
    let is_own_name = |path: &Path| {
        text(path).strip_prefix(&own).is_some_and(|end| {
            end.is_empty() || OF_SQLITE.contains(&end) || OURS.iter().any(|ours| end.starts_with(ours))
        })
    };
    let home = folder(database);
    let is_there = |part: &Path| {
        let parent = folder(part);
        is_own_name(part) && (parent == home || is_same_file(parent, home))
    };
    // A second name of one of them, somewhere else.
    let is_linked = || {
        let entries = std::fs::read_dir(home).into_iter().flatten().flatten();
        entries
            .map(|entry| entry.path())
            .any(|there| is_own_name(&there) && is_same_file(&there, path))
    };
    path.ancestors().any(is_there) || is_linked()
}

/// Whether two names are of one and the same file on the disk.
pub fn is_same_file(one: &Path, other: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        let file = |path: &Path| std::fs::metadata(path).map(|file| (file.dev(), file.ino())).ok();
        file(one).is_some_and(|one| file(other) == Some(one))
    }
    #[cfg(not(unix))]
    {
        let _ = (one, other);
        false
    }
}

/// Whether one of the `others` is a link that leads to this file, so that it would lead nowhere without it. Another name
/// that the disk has for the same file needs nothing.
pub fn is_led_to<'a>(file: &Path, others: impl IntoIterator<Item = &'a Path>) -> bool {
    let mut others = others.into_iter().filter(|other| *other != file);
    others.any(|other| other.is_symlink() && is_same_file(other, file))
}

/// How many bytes can still be written in a folder, or in the one it will be made in. Nothing when nobody knows.
pub fn free(folder: &Path) -> Option<u64> {
    space(folder).map(|(free, _)| free)
}

/// The same, and how many bytes the whole disk has.
pub fn space(folder: &Path) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        let there = folder
            .ancestors()
            .find(|folder| folder.is_dir())
            .unwrap_or(Path::new("."));
        let disk = rustix::fs::statvfs(there).ok()?;
        let bytes = |blocks: u64| blocks.saturating_mul(disk.f_frsize);
        Some((bytes(disk.f_bavail), bytes(disk.f_blocks)))
    }
    #[cfg(not(unix))]
    {
        let _ = folder;
        None
    }
}

/// Fail before anything is written when `needed` bytes don't fit in `folder`.
pub fn need_room(folder: &Path, needed: u64) -> laravel::Result<()> {
    match free(folder) {
        Some(free) if free < needed => Err(laravel::Error::msg(format!(
            "There isn't enough room on the disk. This needs about {} in `{}`, and only {} are free. Nothing was changed.",
            size(needed),
            folder.display(),
            size(free),
        ))),
        _ => Ok(()),
    }
}

/// A size for people, such as `12 MB`.
pub fn size(bytes: u64) -> String {
    match bytes {
        0..1_000 => format!("{bytes} bytes"),
        1_000..1_000_000 => format!("{} KB", bytes.div_ceil(1_000)),
        1_000_000..1_000_000_000 => format!("{} MB", bytes.div_ceil(1_000_000)),
        _ => format!("{:.1} GB", bytes as f64 / 1e9),
    }
}

/// Refuse to make files that the site itself can't read: whoever runs a command as `root` or as somebody else for the
/// site would lock it out.
pub fn same_owner(database: &Path) -> laravel::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        let me = rustix::process::geteuid();
        // Without a database, the folder says who runs the site, and many may be allowed to write there.
        let (there, matters) = if database.exists() {
            (database, true)
        } else {
            (folder(database), me.is_root())
        };
        if matters && std::fs::metadata(there)?.uid() != me.as_raw() {
            return Err(laravel::Error::msg(format!(
                "`{}` belongs to another user than the one who runs this command. Run it as the user that runs the \
                 site, or the site can't read what is restored. Nothing was changed.",
                there.display()
            )));
        }
    }
    #[cfg(not(unix))]
    let _ = database;
    Ok(())
}

/// How to open a database file that isn't the site's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Open {
    ToRead,
    /// It stays one file: nothing is kept beside it while it's written.
    AsOneFile,
}

/// Connect to a database file that is there.
pub async fn open(manager: &DatabaseManager, file: &Path, how: Open) -> laravel::Result<Connection> {
    let mut options = SqliteOptions::new().filename(file);
    options = match how {
        Open::ToRead => options.read_only(true),
        Open::AsOneFile => options.journal_mode("delete".parse()?).synchronous("full".parse()?),
    };
    let mut config = ConnectionConfig::sqlite(options);
    config.max_connections = 1;
    let db = manager
        .connect(config)
        .with_context(|| format!("couldn't open `{}`", file.display()))?;
    // A database can bring code of its own along, such as in a view. It never runs with more rights than that.
    db.query("PRAGMA trusted_schema = OFF").statement().await?;
    Ok(db)
}
