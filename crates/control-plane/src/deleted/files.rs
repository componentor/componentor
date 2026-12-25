//! The list itself: a folder with one small file for each deleted account. The name is the account's ID, and the text
//! is the day and a signature. So copies of the app never write to the same file, and a half-written one is never
//! read.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use laravel::str::{Uuid, uuid7};

/// Its presence says that the folder has been used before.
const NOTE: &str = "README.txt";
const NOTE_TEXT: &str = "\
Componentor keeps one file here for each account that was deleted in the last 13 months: the account's internal ID
and the day. If a backup of the database is restored, the app reads this and deletes those accounts again.

Keep this folder on a disk that stays, outside the database and its backups. Don't change or remove anything: the app
removes what is too old.
";

/// What a file is called until it's complete.
const UNFINISHED: &str = ".new-";

/// The most that is read of one file. Ours are far smaller.
const LONGEST: u64 = 1000;

pub struct Read {
    /// The account and what its file says.
    pub entries: Vec<(Uuid, String)>,
    /// Nobody had used the folder before.
    pub is_new: bool,
}

/// Everything on the list. It makes the folder if it's missing, and proves that it can be written to.
pub fn read(folder: &Path) -> io::Result<Read> {
    fs::create_dir_all(folder)?;
    let is_new = !folder.join(NOTE).try_exists()?;
    write(folder, NOTE, NOTE_TEXT)?;

    let mut entries = Vec::new();
    for file in fs::read_dir(folder)? {
        let path = file?.path();
        let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        if name.starts_with(UNFINISHED) {
            remove_if_abandoned(&path)?;
        } else if let Ok(person) = name.parse::<Uuid>() {
            match text_of(&path) {
                Ok(text) => entries.push((person, text)),
                // Another copy of the app removed it a moment ago.
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
    }
    Ok(Read { entries, is_new })
}

fn text_of(path: &Path) -> io::Result<String> {
    let mut text = Vec::new();
    io::Read::read_to_end(&mut io::Read::take(File::open(path)?, LONGEST), &mut text)?;
    Ok(String::from_utf8_lossy(&text).into_owned())
}

fn remove_if_abandoned(path: &Path) -> io::Result<()> {
    let Ok(changed) = fs::metadata(path).and_then(|file| file.modified()) else {
        return Ok(());
    };
    let age = SystemTime::now().duration_since(changed).unwrap_or_default();
    if age > Duration::from_hours(1) {
        gone(fs::remove_file(path))?;
    }
    Ok(())
}

/// Put an account on the list. When this returns, it's on the disk.
pub fn add(folder: &Path, person: Uuid, text: &str) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    write(folder, &person.to_string(), text)
}

fn write(folder: &Path, name: &str, text: &str) -> io::Result<()> {
    let unfinished: PathBuf = folder.join(format!("{UNFINISHED}{}", uuid7()));
    let written = File::create_new(&unfinished)
        .and_then(|mut file| file.write_all(text.as_bytes()).and_then(|()| file.sync_all()))
        .and_then(|()| fs::rename(&unfinished, folder.join(name)));
    if written.is_err() {
        // The first error is the one that says what is wrong.
        let _ = fs::remove_file(&unfinished);
    }
    written?;
    // The name is in the folder, which has to reach the disk too.
    File::open(folder)?.sync_all()
}

pub fn remove(folder: &Path, person: Uuid) -> io::Result<()> {
    gone(fs::remove_file(folder.join(person.to_string())))
}

/// It's fine if another copy of the app was faster.
fn gone(removed: io::Result<()>) -> io::Result<()> {
    match removed {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
}
