//! Copies of whole sites that can leave this computer (record 0011, Decision 12).
//!
//! Each is one file with the backup of a site and everything else that it needs somewhere else: its card and its own key.
//! It's encrypted, so whoever keeps the copies can't read them. Without [`BackupKey`] nobody can, so that key must be kept
//! somewhere else than the copies and this computer.
//!
//! A file begins with a mark and 32 random bytes. HKDF-SHA256 makes the key of the file from those and the backup key. The
//! rest is in pieces, each encrypted with AES-256-GCM. A piece has its number in its nonce, and whether it's the last one,
//! so nobody can leave out, swap or cut off anything without it being seen. A key of 256 bits also holds against quantum
//! computers (record 0001).

use std::fs::{self, File};
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};

use aws_lc_rs::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use aws_lc_rs::hkdf;
use serde::{Deserialize, Serialize};

use crate::folder::{Card, Folder, make, private_file};
use crate::{Result, Trouble, Uuid, While as _};

/// How many copies of each site stay on this computer. Older ones are only where they were brought.
const KEPT: usize = 2;

const MARK: &[u8] = b"componentor site 1\n";
const SALT: usize = 32;
/// What is encrypted at a time.
const PIECE: usize = 1 << 20;
/// What the encryption adds to a piece.
const TAG: usize = 16;
/// The longest beginning, with the card and the key.
const LONGEST_ABOUT: u32 = 64 * 1024;

const END: &str = ".sealed";

/// What encrypts the copies. It's never written down here or in a log.
#[derive(Clone)]
pub struct BackupKey([u8; 32]);

impl std::fmt::Debug for BackupKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BackupKey(…)")
    }
}

impl std::str::FromStr for BackupKey {
    type Err = &'static str;

    fn from_str(text: &str) -> std::result::Result<Self, Self::Err> {
        const WRONG: &str = "it must be 64 characters of 0 to 9 and a to f, as `openssl rand -hex 32` makes them";
        let text = text.trim().as_bytes();
        let mut key = [0; 32];
        if text.len() != 64 {
            return Err(WRONG);
        }
        for (byte, two) in key.iter_mut().zip(text.chunks(2)) {
            let digit = |letter: u8| {
                char::from(letter)
                    .to_digit(16)
                    .and_then(|digit| u8::try_from(digit).ok())
            };
            *byte = digit(two[0])
                .zip(digit(two[1]))
                .map(|(high, low)| high << 4 | low)
                .ok_or(WRONG)?;
        }
        Ok(Self(key))
    }
}

impl BackupKey {
    /// The key of one file.
    fn of_file(&self, salt: &[u8]) -> Result<LessSafeKey> {
        let doing = "the key of a copy";
        let made = hkdf::Salt::new(hkdf::HKDF_SHA256, salt).extract(&self.0);
        let mut key = [0; 32];
        made.expand(&[MARK], hkdf::HKDF_SHA256)
            .and_then(|key_of_file| key_of_file.fill(&mut key))
            .when(doing)?;
        Ok(LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &key).when(doing)?))
    }
}

/// No two pieces of a file have the same, and every file has its own key.
fn nonce(number: u64, is_last: bool) -> Nonce {
    let mut bytes = [0; 12];
    bytes[..8].copy_from_slice(&number.to_be_bytes());
    bytes[11] = u8::from(is_last);
    Nonce::assume_unique_for_key(bytes)
}

/// Fill as much as there is.
fn read_piece(from: &mut impl Read, most: usize) -> io::Result<Vec<u8>> {
    let mut piece = Vec::new();
    from.by_ref().take(most as u64).read_to_end(&mut piece)?;
    Ok(piece)
}

fn seal(key: &BackupKey, mut from: impl Read, to: &mut impl Write) -> Result<()> {
    let doing = "encrypting a copy";
    let mut salt = [0; SALT];
    getrandom::fill(&mut salt).when(doing)?;
    let key = key.of_file(&salt)?;
    to.write_all(MARK).when(doing)?;
    to.write_all(&salt).when(doing)?;
    let mut piece = read_piece(&mut from, PIECE).when(doing)?;
    for number in 0.. {
        let next = read_piece(&mut from, PIECE).when(doing)?;
        key.seal_in_place_append_tag(nonce(number, next.is_empty()), Aad::from(MARK), &mut piece)
            .when(doing)?;
        to.write_all(&piece).when(doing)?;
        if next.is_empty() {
            break;
        }
        piece = next;
    }
    Ok(())
}

/// Reads what was encrypted. It fails as soon as something isn't as it was written.
struct Unsealed<R> {
    from: R,
    key: LessSafeKey,
    number: u64,
    /// Read, and not opened yet.
    next: Vec<u8>,
    piece: Vec<u8>,
    at: usize,
}

impl<R: Read> Unsealed<R> {
    /// With the first of the keys that opens it.
    fn open(keys: &[BackupKey], mut from: R) -> Result<Self> {
        let doing = "opening a copy";
        let mut start = vec![0; MARK.len() + SALT];
        from.read_exact(&mut start).when(doing)?;
        let Some(salt) = start.strip_prefix(MARK) else {
            return Err(Trouble(
                "this isn't a copy of a site, or it's from a newer version".into(),
            ));
        };
        let first = read_piece(&mut from, PIECE + TAG).when(doing)?;
        let next = read_piece(&mut from, PIECE + TAG).when(doing)?;
        for key in keys {
            let key = key.of_file(salt)?;
            let mut piece = first.clone();
            let opened = key.open_in_place(nonce(0, next.is_empty()), Aad::from(MARK), &mut piece);
            if let Ok(length) = opened.map(|opened| opened.len()) {
                piece.truncate(length);
                return Ok(Self {
                    from,
                    key,
                    number: 1,
                    next,
                    piece,
                    at: 0,
                });
            }
        }
        Err(Trouble(
            "this copy can't be opened: it was made with another HOSTING_BACKUP_KEY, or it's damaged".into(),
        ))
    }
}

impl<R: Read> Read for Unsealed<R> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if self.at == self.piece.len() && !self.next.is_empty() {
            let after = read_piece(&mut self.from, PIECE + TAG)?;
            let mut piece = std::mem::replace(&mut self.next, after);
            let nonce = nonce(self.number, self.next.is_empty());
            let length = (self.key.open_in_place(nonce, Aad::from(MARK), &mut piece))
                .map_err(|_| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        "the copy is damaged, or not all of it is there",
                    )
                })?
                .len();
            piece.truncate(length);
            (self.piece, self.at, self.number) = (piece, 0, self.number + 1);
        }
        let read = (&self.piece[self.at..]).read(into)?;
        self.at += read;
        Ok(read)
    }
}

/// What a copy has besides the backup.
#[derive(Serialize, Deserialize)]
struct About {
    id: Uuid,
    made_at: i64,
    card: Card,
    key: String,
}

/// Where the copies go, and what encrypts them.
#[derive(Debug, Clone)]
pub struct Copies {
    folder: PathBuf,
    key: BackupKey,
}

impl Copies {
    #[must_use]
    pub const fn new(folder: PathBuf, key: BackupKey) -> Self {
        Self { folder, key }
    }

    /// Make a copy from the backup that is in the program's own folder now.
    pub fn make(&self, own: &Folder, id: Uuid, now: i64) -> Result<PathBuf> {
        let doing = format!("the copy of {id}");
        make(&self.folder)?;
        let about = About {
            id,
            made_at: now,
            card: own.open(id)?,
            key: own.key(id)?,
        };
        let about = serde_json::to_vec(&about).when(&doing)?;
        let length = u32::try_from(about.len()).when(&doing)?.to_be_bytes();
        let backup = File::open(own.backup(id)).when(&doing)?;
        let all = (&length[..]).chain(&about[..]).chain(backup);
        let path = self.folder.join(format!("{id}-{now}{END}"));
        let half = path.with_extension("half");
        let made = (|| {
            let mut file = private_file(&half).when(&doing)?;
            seal(&self.key, all, &mut file)?;
            file.sync_all().when(&doing)?;
            fs::rename(&half, &path).when(&doing)
        })();
        if made.is_err() {
            // On a full disk, half a copy would keep the next one from fitting.
            let _ = fs::remove_file(&half);
            return made.map(|()| path);
        }
        for (_, old) in of_site(&self.folder, id)?.into_iter().rev().skip(KEPT) {
            fs::remove_file(old).when(&doing)?;
        }
        Ok(path)
    }

    /// Delete the copies here of a site that is gone for good.
    pub fn forget(&self, id: Uuid) -> Result<()> {
        for (_, path) in of_site(&self.folder, id)? {
            fs::remove_file(path).when(format_args!("deleting the copies of {id}"))?;
        }
        Ok(())
    }
}

/// All copies in a folder, as an ID and a moment.
fn all_in(folder: &Path) -> Result<Vec<(Uuid, i64, PathBuf)>> {
    let mut all = Vec::new();
    let doing = format!("looking for copies in {}", folder.display());
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(all),
        entries => entries.when(&doing)?,
    };
    for entry in entries {
        let path = entry.when(&doing)?.path();
        let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        let parts = name.strip_suffix(END).and_then(|name| name.rsplit_once('-'));
        if let Some((id, at)) = parts
            && let (Ok(id), Ok(at)) = (id.parse(), at.parse())
        {
            all.push((id, at, path));
        }
    }
    all.sort();
    Ok(all)
}

/// The oldest first.
fn of_site(folder: &Path, id: Uuid) -> Result<Vec<(i64, PathBuf)>> {
    let all = all_in(folder)?.into_iter();
    Ok(all
        .filter(|(of, ..)| *of == id)
        .map(|(_, at, path)| (at, path))
        .collect())
}

/// Which site to bring back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    One(Uuid),
    All,
}

/// Put the newest copy of a site, or of each, into the program's own folder. The program does the rest: a site that should run
/// is made from it. A site that is here already is only replaced when that was said. Returns what to tell for each.
pub fn restore(
    own: &Folder,
    keys: &[BackupKey],
    from: &Path,
    which: Which,
    replaces: bool,
    now: i64,
) -> Result<Vec<String>> {
    let mut newest = std::collections::BTreeMap::new();
    for (id, at, path) in all_in(from)? {
        if which == Which::All || which == Which::One(id) {
            newest.insert(id, (at, path));
        }
    }
    if newest.is_empty() {
        return Err(Trouble(format!("there's no such copy in {}", from.display())));
    }
    let mut said = Vec::new();
    for (id, (_, path)) in newest {
        // One that is damaged holds none of the others up.
        said.push(match restore_one(own, keys, &path, id, replaces, now) {
            Ok(text) => text,
            Err(trouble) => format!("{id}: NOT BROUGHT BACK. {trouble}"),
        });
    }
    Ok(said)
}

fn restore_one(own: &Folder, keys: &[BackupKey], path: &Path, id: Uuid, replaces: bool, now: i64) -> Result<String> {
    let doing = format!("reading {}", path.display());
    let is_here = own.has(id)?;
    if is_here && !replaces {
        return Ok(format!(
            "{id}: is here already, and was left as it is. With --replace, the copy takes its place"
        ));
    }
    let mut from = Unsealed::open(keys, BufReader::new(File::open(path).when(&doing)?))?;
    let mut length = [0; 4];
    from.read_exact(&mut length).when(&doing)?;
    let length = u32::from_be_bytes(length);
    if length > LONGEST_ABOUT {
        return Err(Trouble(format!("{doing}: it's from a newer version")));
    }
    let mut about = vec![0; length as usize];
    from.read_exact(&mut about).when(&doing)?;
    let About {
        id: whose,
        made_at,
        mut card,
        key,
    } = serde_json::from_slice(&about).when(&doing)?;
    if whose != id {
        return Err(Trouble(format!("{doing}: it's of another site, {whose}")));
    }
    // Until the program has made the site from it, only the backup is there.
    card.kept_since = Some(card.kept_since.unwrap_or(now));
    card.backed_up_at = Some(made_at);
    card.change = None;
    own.put_there(id, &card, &key, |backup| {
        io::copy(&mut from, backup).when(&doing).map(drop)
    })?;
    let age = (now - made_at).max(0) / 3600;
    Ok(format!(
        "{} ({id}): will be made from its copy, which is {age} hours old",
        card.name
    ))
}

/// Forget half files of a program that was stopped.
pub(crate) fn sweep(folder: &Path) -> Result<()> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Ok(());
    };
    for path in entries.flatten().map(|entry| entry.path()) {
        if path.extension().is_some_and(|end| end == "half") {
            fs::remove_file(&path).when(format_args!("deleting {}", path.display()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folder::BACKUP;
    use crate::{Site, log};

    fn key(letter: &str) -> BackupKey {
        letter.repeat(64).parse().unwrap()
    }

    fn sealed(bytes: &[u8]) -> Vec<u8> {
        let mut to = Vec::new();
        seal(&key("a"), bytes, &mut to).unwrap();
        to
    }

    fn opened(keys: &[BackupKey], bytes: &[u8]) -> std::result::Result<Vec<u8>, String> {
        let mut to = Vec::new();
        let mut from = Unsealed::open(keys, bytes).map_err(|trouble| trouble.0)?;
        from.read_to_end(&mut to).map_err(|error| error.to_string())?;
        Ok(to)
    }

    #[test]
    fn what_is_sealed_opens_with_its_key_and_only_whole() {
        for length in [0, 1, PIECE - 1, PIECE, PIECE + 1, 3 * PIECE] {
            let bytes: Vec<u8> = (0..length).map(|at| (at % 251) as u8).collect();
            let sealed = sealed(&bytes);
            assert_eq!(opened(&[key("a")], &sealed).unwrap(), bytes);
            // After the key was changed, the one from before still opens the old ones.
            assert_eq!(opened(&[key("b"), key("a")], &sealed).unwrap(), bytes);
            opened(&[key("b")], &sealed).unwrap_err();
            opened(&[key("a")], &sealed[..sealed.len() - 1]).unwrap_err();
            for at in [MARK.len(), MARK.len() + SALT, sealed.len() - 1] {
                let mut other = sealed.clone();
                other[at] ^= 1;
                opened(&[key("a")], &other).unwrap_err();
            }
        }
        // Whole pieces that are left out or swapped.
        let whole = sealed(&vec![7; 3 * PIECE]);
        let start = MARK.len() + SALT;
        let piece = |number: usize| &whole[start + number * (PIECE + TAG)..start + (number + 1) * (PIECE + TAG)];
        for pieces in [vec![0, 1], vec![0, 2], vec![1, 0, 2], vec![0, 1, 2, 2]] {
            let mut other = whole[..start].to_vec();
            pieces.iter().for_each(|number| other.extend_from_slice(piece(*number)));
            opened(&[key("a")], &other).unwrap_err();
        }
        assert_ne!(sealed(b"same"), sealed(b"same"));
    }

    #[test]
    fn a_key_is_read_strictly_and_never_shown() {
        for bad in ["", "a", &"g".repeat(64), &"a".repeat(63), &"é".repeat(32)] {
            assert!(bad.parse::<BackupKey>().is_err(), "{bad}");
        }
        assert!(!format!("{:?}", key("a")).contains("aa"));
        assert!(!format!("{:?}", key("a")).contains("170"));
    }

    fn site(number: u128) -> Site {
        Site {
            id: Uuid::from_u128(number),
            name: format!("s{number}"),
        }
    }

    /// A program's folder with sites that have a backup.
    fn with_sites(home: &Path, numbers: &[u128]) -> (Folder, Copies) {
        let own = Folder::new(home.to_owned());
        own.begin_here().unwrap();
        for number in numbers {
            let site = site(*number);
            let mut card = own.begin(&site).unwrap();
            card.has_started = true;
            card.image = Some("one".into());
            own.save(site.id, &card).unwrap();
            fs::write(
                own.clear_backups(site.id).unwrap().join(BACKUP),
                format!("backup {number}"),
            )
            .unwrap();
        }
        (own, Copies::new(home.join("copies"), key("a")))
    }

    #[test]
    fn a_site_comes_back_on_another_computer_with_its_key() {
        let (home, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (own, copies) = with_sites(home.path(), &[1, 2]);
        for now in [100, 200, 300] {
            copies.make(&own, site(1).id, now).unwrap();
        }
        copies.make(&own, site(2).id, 300).unwrap();
        let from = home.path().join("copies");
        // Only the last ones stay here, and nobody reads what is in them.
        assert_eq!(all_in(&from).unwrap().len(), KEPT + 1);
        for (.., path) in all_in(&from).unwrap() {
            let text = String::from_utf8_lossy(&fs::read(path).unwrap()).into_owned();
            // The card has the word for its name. The name itself is so short that random bytes have it now and then.
            assert!(!text.contains("backup ") && !text.contains("\"name\""));
        }

        let new = Folder::new(other.path().to_owned());
        let bring = |which, replaces| restore(&new, &[key("a")], &from, which, replaces, 7500);
        // Not into a folder that nobody has said is the right one.
        assert!(bring(Which::All, false).unwrap()[0].contains("NOT BROUGHT BACK"));
        new.begin_here().unwrap();
        let said = bring(Which::One(site(1).id), false).unwrap();
        assert_eq!(
            said,
            [format!(
                "s1 ({}): will be made from its copy, which is 2 hours old",
                site(1).id
            )]
        );
        let card = new.open(site(1).id).unwrap();
        assert_eq!((card.kept_since, card.image.as_deref()), (Some(7500), Some("one")));
        assert_eq!(new.key(site(1).id).unwrap(), own.key(site(1).id).unwrap());
        assert_eq!(fs::read(new.backup(site(1).id)).unwrap(), b"backup 1");
        // The rest of them, and the first is left alone.
        let said = bring(Which::All, false).unwrap();
        assert!(
            said[0].contains("is here already") && said[1].starts_with("s2"),
            "{said:?}"
        );
        assert!(!new.is_to_restore(site(1).id).unwrap());
        // It takes its place when that was said, and the program does it when it's ready.
        bring(Which::One(site(1).id), true).unwrap();
        assert!(new.is_to_restore(site(1).id).unwrap());
        bring(Which::One(Uuid::from_u128(9)), true).unwrap_err();
        said.iter().for_each(log);

        copies.forget(site(1).id).unwrap();
        assert_eq!(all_in(&from).unwrap().len(), 1);
    }

    #[test]
    fn one_damaged_copy_holds_none_of_the_others_up() {
        let (home, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (own, copies) = with_sites(home.path(), &[1, 2]);
        let first = copies.make(&own, site(1).id, 100).unwrap();
        copies.make(&own, site(2).id, 100).unwrap();
        let bytes = fs::read(&first).unwrap();
        fs::write(&first, &bytes[..bytes.len() - 1]).unwrap();
        let new = Folder::new(other.path().to_owned());
        new.begin_here().unwrap();
        let said = restore(&new, &[key("a")], &home.path().join("copies"), Which::All, false, 100).unwrap();
        assert!(
            said[0].contains("NOT BROUGHT BACK") && said[1].starts_with("s2"),
            "{said:?}"
        );
        assert!(!new.has(site(1).id).unwrap());
        // A copy that somebody gave the name of another site.
        let copy = copies.make(&own, site(2).id, 200).unwrap();
        fs::rename(copy, home.path().join(format!("copies/{}-200{END}", site(1).id))).unwrap();
        let said = restore(
            &new,
            &[key("a")],
            &home.path().join("copies"),
            Which::One(site(1).id),
            false,
            100,
        )
        .unwrap();
        assert!(said[0].contains("of another site"), "{said:?}");
    }
}
