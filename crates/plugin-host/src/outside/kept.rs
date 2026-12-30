//! Finished code is kept, because compiling takes a while. The server only stores it, and never loads it (record 0018,
//! Decision 2).

use std::fmt::Write as _;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sha2::{Digest as _, Sha256};

use crate::wire::LONGEST_CODE;

/// The version of the engine, as in `Cargo.toml`. A test compares them.
const ENGINE: &str = "48.0.12";
/// Changed whenever something changes in `inside::engine::new`.
const SETTINGS: u32 = 2;
/// So many are kept of each plugin: the one that is used, the one before it, and one that is being tried.
const KEPT: usize = 3;

pub type Sum = [u8; 32];

pub fn sum(bytes: &[u8]) -> Sum {
    Sha256::digest(bytes).into()
}

/// Whether this can be the name of a plugin, and so of a folder.
pub fn is_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name.starts_with(|first: char| first.is_ascii_lowercase())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// Where the finished code of this plugin is.
pub fn place(folder: &Path, name: &str, plugin: &Sum) -> PathBuf {
    let mut all = Sha256::new();
    all.update(plugin);
    let (system, processor) = (std::env::consts::OS, std::env::consts::ARCH);
    all.update(format!("wasmtime {ENGINE}, settings {SETTINGS}, {system} {processor}"));
    let mut file = String::new();
    for byte in all.finalize() {
        let _ = write!(file, "{byte:02x}");
    }
    folder.join(name).join(file + ".code")
}

/// The finished code, if it's there and whole.
pub fn read(place: &Path) -> Option<Vec<u8>> {
    if fs::metadata(place).ok()?.len() > (LONGEST_CODE + 32) as u64 {
        return None;
    }
    let mut all = fs::read(place).ok()?;
    let code = all.split_off(all.len().min(32));
    if all != sum(&code) {
        tracing::warn!(place = %place.display(), "finished code was damaged, and is made again");
        return None;
    }
    // Those that are used are kept.
    let _ = fs::File::options()
        .append(true)
        .open(place)
        .and_then(|file| file.set_modified(SystemTime::now()));
    Some(code)
}

/// Keep this, and forget the oldest ones of the same plugin.
pub fn write(place: &Path, code: &[u8]) -> io::Result<()> {
    let folder = place.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(folder)?;
    // In another file first, so that nobody ever sees half of it.
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(&sum(code))?;
    file.write_all(code)?;
    file.persist(place).map_err(|error| error.error)?;
    let mut all: Vec<_> = fs::read_dir(folder)?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "code"))
        .filter_map(|path| Some((fs::metadata(&path).ok()?.modified().ok()?, path)))
        .collect();
    all.sort_unstable();
    for (_, old) in all.iter().rev().skip(KEPT) {
        let _ = fs::remove_file(old);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_is_that_of_the_engine() {
        let own = include_str!("../../Cargo.toml");
        assert!(own.contains(&format!("version = \"={ENGINE}\"")));
    }

    #[test]
    fn a_name_never_leads_to_another_folder() {
        for name in ["email", "a", "shop-2"] {
            assert!(is_name(name), "{name}");
        }
        let long = "a".repeat(65);
        for name in ["", "..", "a/b", "A", "å", "2a", "-a", "a b", "a\0", "a.b", &long] {
            assert!(!is_name(name), "{name}");
        }
    }

    #[test]
    fn only_whole_code_is_read() {
        let folder = tempfile::tempdir().unwrap();
        let place = place(folder.path(), "email", &sum(b"plugin"));
        assert_eq!(read(&place), None);
        write(&place, b"finished").unwrap();
        assert_eq!(read(&place).as_deref(), Some(&b"finished"[..]));
        let whole = fs::read(&place).unwrap();
        for damaged in [
            &whole[..0],
            &whole[..20],
            &whole[..whole.len() - 1],
            b"more than 32 bytes of nothing at all",
        ] {
            fs::write(&place, damaged).unwrap();
            assert_eq!(read(&place), None);
        }
    }

    #[test]
    fn the_oldest_are_forgotten() {
        let folder = tempfile::tempdir().unwrap();
        let places: Vec<_> = (0..5_u8)
            .map(|number| place(folder.path(), "email", &sum(&[number])))
            .collect();
        for (place, age) in places.iter().zip([50, 40, 30, 20, 10]) {
            write(place, b"code").unwrap();
            let then = SystemTime::now() - std::time::Duration::from_secs(age);
            fs::File::options()
                .append(true)
                .open(place)
                .unwrap()
                .set_modified(then)
                .unwrap();
            // The first one is used all the time.
            assert!(read(&places[0]).is_some());
        }
        let left: Vec<_> = places.iter().map(|place| place.exists()).collect();
        assert_eq!(left, [true, false, false, true, true]);
    }
}
