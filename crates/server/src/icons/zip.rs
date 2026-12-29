//! The files in a ZIP file, read from the list at its end.
//!
//! It never writes anything, so a path in it leads nowhere: only the last part counts, as a name. Whatever a file says about
//! its own size, it's unpacked until the most that it may have, and no further. A ZIP file inside a ZIP file is a file like
//! any other, and isn't opened.

use std::io::Read as _;

use flate2::read::DeflateDecoder;

/// How many files the list can name, with folders.
const MOST_NAMED: usize = 5_000;
/// The most bytes that everything together is, unpacked.
pub const MOST_UNPACKED: usize = 32 << 20;

const END: &[u8] = b"PK\x05\x06";
const IN_LIST: &[u8] = b"PK\x01\x02";
const HERE: &[u8] = b"PK\x03\x04";
/// How long the end is, without what somebody can write after it.
const END_LENGTH: usize = 22;

/// Whether a file is one, by how it begins.
pub fn is_zip(file: &[u8]) -> bool {
    file.starts_with(HERE) || file.starts_with(END)
}

/// Why nothing of it can be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Broken {
    /// It isn't one, or it's cut off.
    Damaged,
    /// It has too many files, or they are too much together.
    TooMuch,
}

/// A file in it: its name with its path, and what it has. `None` when that can't be read: it's packed in a way that we
/// don't know, has a password, is damaged, or is larger than `largest`.
pub type Unpacked = (String, Option<Vec<u8>>);

fn u16_at(bytes: &[u8], at: usize) -> Option<usize> {
    let two = bytes.get(at..at.checked_add(2)?)?;
    Some(usize::from(u16::from_le_bytes(two.try_into().ok()?)))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<usize> {
    let four = bytes.get(at..at.checked_add(4)?)?;
    usize::try_from(u32::from_le_bytes(four.try_into().ok()?)).ok()
}

/// Every file in `zip` that `wanted` says yes to, by its path. The others have `None`.
pub fn unpack(zip: &[u8], largest: usize, wanted: impl Fn(&str) -> bool) -> Result<Vec<Unpacked>, Broken> {
    let last = zip.len().checked_sub(END_LENGTH).ok_or(Broken::Damaged)?;
    let first = last.saturating_sub(usize::from(u16::MAX));
    let end = (first..=last)
        .rev()
        .find(|at| zip[*at..].starts_with(END))
        .ok_or(Broken::Damaged)?;
    let count = u16_at(zip, end + 10).ok_or(Broken::Damaged)?;
    let mut at = u32_at(zip, end + 16).ok_or(Broken::Damaged)?;
    if count > MOST_NAMED {
        return Err(Broken::TooMuch);
    }
    let mut files = Vec::new();
    let mut room = MOST_UNPACKED;
    for _ in 0..count {
        let entry = zip
            .get(at..)
            .filter(|rest| rest.starts_with(IN_LIST))
            .ok_or(Broken::Damaged)?;
        let read = |at| u16_at(entry, at).ok_or(Broken::Damaged);
        let (flags, way) = (read(8)?, read(10)?);
        let (name, more, comment) = (read(28)?, read(30)?, read(32)?);
        let packed = u32_at(entry, 20).ok_or(Broken::Damaged)?;
        let begins = u32_at(entry, 42).ok_or(Broken::Damaged)?;
        let path = entry.get(46..46 + name).ok_or(Broken::Damaged)?;
        let path = String::from_utf8_lossy(path).into_owned();
        at += 46 + name + more + comment;
        if path.ends_with(['/', '\\']) {
            continue;
        }
        let is_locked = flags & 1 != 0;
        let file = if is_locked || !wanted(&path) {
            None
        } else {
            contents(zip, begins, packed).and_then(|packed| take(packed, way, largest.min(room)))
        };
        if let Some(file) = &file {
            room -= file.len();
        } else if room < largest && wanted(&path) {
            return Err(Broken::TooMuch);
        }
        files.push((path, file));
    }
    Ok(files)
}

/// What is between the head of a file and its end. The head can have other lengths than the list says.
fn contents(zip: &[u8], begins: usize, packed: usize) -> Option<&[u8]> {
    let head = zip.get(begins..).filter(|rest| rest.starts_with(HERE))?;
    let start = 30 + u16_at(head, 26)? + u16_at(head, 28)?;
    head.get(start..start.checked_add(packed)?)
}

/// Unpack at most `most` bytes. More is none.
fn take(packed: &[u8], way: usize, most: usize) -> Option<Vec<u8>> {
    let mut file = Vec::new();
    match way {
        0 => file.extend_from_slice(packed.get(..packed.len().min(most + 1))?),
        8 => {
            let limit = u64::try_from(most).ok()? + 1;
            DeflateDecoder::new(packed).take(limit).read_to_end(&mut file).ok()?;
        }
        _ => return None,
    }
    (file.len() <= most).then_some(file)
}

#[cfg(test)]
pub mod tests {
    use std::io::Write as _;

    use flate2::Compression;
    use flate2::write::DeflateEncoder;

    use super::*;

    /// A ZIP file with these files, packed.
    pub fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut zip, mut list) = (Vec::new(), Vec::new());
        for (name, file) in files {
            let mut packed = DeflateEncoder::new(Vec::new(), Compression::best());
            packed.write_all(file).unwrap();
            let packed = packed.finish().unwrap();
            let begins = u32::try_from(zip.len()).unwrap();
            let sizes = [packed.len(), file.len()].map(|size| u32::try_from(size).unwrap().to_le_bytes());
            let name_length = u16::try_from(name.len()).unwrap().to_le_bytes();
            for (part, into) in [(HERE, &mut zip), (IN_LIST, &mut list)] {
                into.extend_from_slice(part);
                if part == IN_LIST {
                    into.extend_from_slice(&[20, 0]);
                }
                into.extend_from_slice(&[20, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
                into.extend_from_slice(&sizes.concat());
                into.extend_from_slice(&name_length);
                into.extend_from_slice(&[0, 0]);
            }
            list.extend_from_slice(&[0; 10]);
            list.extend_from_slice(&begins.to_le_bytes());
            list.extend_from_slice(name.as_bytes());
            zip.extend_from_slice(name.as_bytes());
            zip.extend_from_slice(&packed);
        }
        let begins = u32::try_from(zip.len()).unwrap();
        let count = u16::try_from(files.len()).unwrap().to_le_bytes();
        zip.extend_from_slice(&list);
        zip.extend_from_slice(END);
        zip.extend_from_slice(&[0; 4]);
        zip.extend_from_slice(&[count, count].concat());
        zip.extend_from_slice(&u32::try_from(list.len()).unwrap().to_le_bytes());
        zip.extend_from_slice(&begins.to_le_bytes());
        zip.extend_from_slice(&[0; 2]);
        zip
    }

    #[test]
    fn files_come_out_as_they_went_in() {
        let packed = zip(&[
            ("a.svg", b"one"),
            ("deep/", b""),
            ("../../etc/b.svg", b"two"),
            ("c.txt", b"three"),
        ]);
        assert!(is_zip(&packed));
        let files = unpack(&packed, 100, |path| path.ends_with(".svg")).unwrap();
        assert_eq!(
            files,
            [
                ("a.svg".to_owned(), Some(b"one".to_vec())),
                ("../../etc/b.svg".to_owned(), Some(b"two".to_vec())),
                ("c.txt".to_owned(), None),
            ]
        );
    }

    #[test]
    fn a_small_file_that_unpacks_to_a_huge_one_is_stopped() {
        let bomb = vec![0; 40 << 20];
        let packed = zip(&[("a.svg", &bomb), ("b.svg", b"two")]);
        assert!(packed.len() < 100_000);
        let files = unpack(&packed, 1_000, |_| true).unwrap();
        assert_eq!(files[0].1, None);
        assert_eq!(files[1].1.as_deref(), Some(&b"two"[..]));
        // And so are many that are each small enough.
        let one = vec![0; 1 << 20];
        let names: Vec<_> = (0..40).map(|index| format!("{index}.svg")).collect();
        let many: Vec<_> = names.iter().map(|name| (name.as_str(), &one[..])).collect();
        assert_eq!(unpack(&zip(&many), 1 << 20, |_| true), Err(Broken::TooMuch));
    }

    #[test]
    fn a_broken_file_says_so_wherever_it_is_broken() {
        let whole = zip(&[("a.svg", b"one one one one"), ("b.svg", b"two")]);
        for length in 0..whole.len() {
            assert!(unpack(&whole[..length], 100, |_| true).is_err(), "{length}");
        }
        for at in 0..whole.len() {
            for byte in [0, 1, 0xff] {
                let mut broken = whole.clone();
                broken[at] = byte;
                let _ = unpack(&broken, 100, |_| true);
            }
        }
    }
}
