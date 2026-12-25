//! The file that a backup is: an ordinary tar file (record 0010, decision 2).
//!
//! | Name | What |
//! |---|---|
//! | `backup.json` | what it is, always first |
//! | `database.sqlite` | the database, unless it holds only pictures |
//! | `media/<key>/<name>` | the pictures, with the same names as in the storage |
//! | `checksums.sha256` | the SHA-256 of everything before it, always last, as `shasum -c` reads it |
//!
//! A backup is read as if a stranger had made it. Anything else than the above is refused: other names, links,
//! folders, the additions that tar has for long names, a size that isn't true, something twice, and something after
//! the end. No name in it ever becomes a path: a picture is found by its key, which is made of 43 letters.

use std::collections::HashSet;
use std::fmt;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::sync::{Arc, Mutex, PoisonError};

use componentor_accounts::session::hex;
use componentor_core::files::{FileKey, FilePath};
use futures_util::{Stream, stream};
use laravel::axum::body::Bytes;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use tar::{EntryType, Header};

use super::stored::Content;

const FORMAT: &str = "componentor-backup";
/// Goes up when an older program can't read what a newer one writes.
const FORMAT_VERSION: u32 = 1;

const ABOUT: &str = "backup.json";
const DATABASE: &str = "database.sqlite";
const CHECKSUMS: &str = "checksums.sha256";
/// `backup.json` has a few short lines.
const LONGEST_ABOUT: u64 = 64 * 1024;
const BLOCK: u64 = 512;
/// How much is read or written at once.
const PIECE: usize = 256 * 1024;

/// What a backup holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Holds {
    /// The database and all pictures.
    Site,
    /// The database alone, such as before an upgrade.
    Database,
    /// The pictures alone, for a site whose database has tools of its own.
    Pictures,
}

/// What a backup says about itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct About {
    pub format: String,
    pub format_version: u32,
    pub holds: Holds,
    /// The version of Componentor that the content is from. An older one can't restore it.
    pub version: String,
    /// The version that wrote the file. Another one than `version` when it's from before an upgrade.
    pub made_by: String,
    /// In UTC, such as `2026-12-23T14:15:30Z`.
    pub made_at: String,
    /// A fingerprint of the site's `APP_KEY`, to know it again. Nobody can work out the key from it.
    pub key: Option<String>,
    /// The number of the site that it's from (see `owner`). None from an older version, or for a database that several
    /// servers can share.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<String>,
}

impl About {
    pub fn new(holds: Holds, version: String, made_by: String, made_at: String, key: Option<String>) -> Self {
        Self {
            format: FORMAT.to_owned(),
            format_version: FORMAT_VERSION,
            holds,
            version,
            made_by,
            made_at,
            key,
            site: None,
        }
    }

    pub fn from_site(self, site: Option<String>) -> Self {
        Self { site, ..self }
    }
}

/// Why a file can't be restored.
#[derive(Debug)]
pub enum Refused {
    /// It's something else.
    NotOne,
    /// It's laid out in a way that this version doesn't know.
    Newer,
    /// It isn't as it was written, with what is wrong.
    Damaged(String),
    Io(io::Error),
}

impl From<io::Error> for Refused {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotOne => f.write_str("This file isn't a backup of a Componentor site."),
            Self::Newer => f.write_str(
                "This backup was made by a newer version of Componentor. Restore it with that one or later.",
            ),
            Self::Damaged(what) => write!(f, "The backup is damaged, so it can't be restored: {what}."),
            Self::Io(error) => write!(f, "The backup can't be read: {error}."),
        }
    }
}

impl std::error::Error for Refused {}

fn damaged(what: impl Into<String>) -> Refused {
    Refused::Damaged(what.into())
}

// ---------------------------------------------------------------------------------------------------------------------
// Writing

/// Writes a backup, one file after the other, without holding any of them.
pub struct Writer<W> {
    to: W,
    made_at: u64,
    checksums: String,
}

impl<W: Write> Writer<W> {
    /// `made_at` is in seconds since 1970, for tools that list the files.
    pub fn new(to: W, about: &About, made_at: u64) -> laravel::Result<Self> {
        let mut writer = Self {
            to,
            made_at,
            checksums: String::new(),
        };
        let mut text = serde_json::to_string_pretty(about)?;
        text.push('\n');
        let mut file = writer.file(ABOUT, text.len() as u64)?;
        file.write(text.as_bytes())?;
        file.end()?;
        Ok(writer)
    }

    pub fn database(&mut self, size: u64) -> io::Result<OneFile<'_, W>> {
        self.file(DATABASE, size)
    }

    pub fn picture(&mut self, path: &FilePath, size: u64) -> io::Result<OneFile<'_, W>> {
        self.file(path.as_str(), size)
    }

    fn file(&mut self, name: &str, size: u64) -> io::Result<OneFile<'_, W>> {
        self.header(name, size)?;
        Ok(OneFile {
            writer: self,
            name: name.to_owned(),
            size,
            written: 0,
            hash: Sha256::new(),
        })
    }

    fn header(&mut self, name: &str, size: u64) -> io::Result<()> {
        let mut header = Header::new_ustar();
        header.set_path(name)?;
        header.set_entry_type(EntryType::Regular);
        header.set_mode(0o600);
        header.set_mtime(self.made_at);
        header.set_size(size);
        header.set_cksum();
        self.to.write_all(header.as_bytes())
    }

    /// Write the checksums and the end. Without them it isn't a backup.
    pub fn finish(mut self) -> io::Result<W> {
        let checksums = std::mem::take(&mut self.checksums);
        let mut file = self.file(CHECKSUMS, checksums.len() as u64)?;
        file.write(checksums.as_bytes())?;
        file.end()?;
        // A tar file ends with two empty blocks.
        self.to.write_all(&[0; 2 * BLOCK as usize])?;
        self.to.flush()?;
        Ok(self.to)
    }
}

impl<W> fmt::Debug for Writer<W> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Writer").finish_non_exhaustive()
    }
}

/// One file on its way into a backup. Its size was written first, so it must be right.
pub struct OneFile<'w, W> {
    writer: &'w mut Writer<W>,
    name: String,
    size: u64,
    written: u64,
    hash: Sha256,
}

impl<W: Write> OneFile<'_, W> {
    pub fn write(&mut self, piece: &[u8]) -> io::Result<()> {
        self.written += piece.len() as u64;
        if self.written > self.size {
            return Err(self.changed());
        }
        self.hash.update(piece);
        self.writer.to.write_all(piece)
    }

    pub fn end(self) -> io::Result<()> {
        if self.written != self.size {
            return Err(self.changed());
        }
        self.writer
            .to
            .write_all(&[0; BLOCK as usize][..padding(self.size) as usize])?;
        // Two spaces, as `shasum` and `sha256sum` write it.
        let line = format!("{}  {}\n", hex(&self.hash.finalize()), self.name);
        self.writer.checksums.push_str(&line);
        Ok(())
    }

    /// Leave the file out after all. What comes next is written in its place, and whoever has the backup must cut off
    /// what is left of this one after the end.
    pub fn leave_out(self) -> io::Result<()>
    where
        W: Seek,
    {
        let back = i64::try_from(BLOCK + self.written).map_err(io::Error::other)?;
        self.writer.to.seek(SeekFrom::Current(-back))?;
        Ok(())
    }

    fn changed(&self) -> io::Error {
        io::Error::other(format!("`{}` changed while it was read", self.name))
    }
}

impl<W> fmt::Debug for OneFile<'_, W> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OneFile")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// The empty bytes after a file: everything in a tar file begins at a block.
const fn padding(size: u64) -> u64 {
    size.next_multiple_of(BLOCK) - size
}

// ---------------------------------------------------------------------------------------------------------------------
// Reading

/// Where a file is in a backup, and what it must be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub size: u64,
    at: u64,
    pub hash: [u8; 32],
}

impl Entry {
    pub const fn content(&self) -> Content {
        Content {
            bytes: self.size,
            hash: self.hash,
        }
    }
}

/// A picture's file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PictureEntry {
    pub key: FileKey,
    pub path: FilePath,
    pub entry: Entry,
}

/// A backup in which everything is as it was written.
#[derive(Debug)]
pub struct Archive {
    pub about: About,
    pub database: Option<Entry>,
    pub pictures: Vec<PictureEntry>,
    file: Arc<Mutex<std::fs::File>>,
}

/// What a name in a backup stands for.
enum Name {
    About,
    Database,
    Picture(FileKey, FilePath),
    Checksums,
}

impl Name {
    fn parse(name: &str) -> Option<Self> {
        match name {
            ABOUT => Some(Self::About),
            DATABASE => Some(Self::Database),
            CHECKSUMS => Some(Self::Checksums),
            _ => {
                let (key, file) = name.strip_prefix("media/")?.split_once('/')?;
                let key = FileKey::parse(key)?;
                let path = key.file(file).ok()?;
                Some(Self::Picture(key, path))
            }
        }
    }
}

impl Archive {
    /// What a file says about itself, without looking at the rest of it.
    pub fn about(file: &mut std::fs::File) -> Result<About, Refused> {
        let length = file.seek(SeekFrom::End(0))?;
        file.rewind()?;
        let mut reader = Reader {
            from: file,
            at: 0,
            length,
        };
        Ok(reader.about()?.0)
    }

    /// Read all of a backup and compare it with its checksums. Nothing is kept in memory but the list of files.
    pub fn check(mut file: std::fs::File) -> Result<Self, Refused> {
        let length = file.seek(SeekFrom::End(0))?;
        file.rewind()?;
        let mut reader = Reader {
            from: io::BufReader::with_capacity(PIECE, &file),
            at: 0,
            length,
        };
        let about = reader.about()?;
        let mut checksums = format!("{}  {ABOUT}\n", hex(&about.1));
        let about = about.0;
        let mut database = None;
        let mut pictures = Vec::new();
        let mut seen = HashSet::new();
        loop {
            let Some((name, size)) = reader.header()? else {
                return Err(damaged("its end is missing"));
            };
            let at = reader.at;
            match Name::parse(&name) {
                Some(Name::Database) if database.is_none() && pictures.is_empty() => {
                    let hash = reader.skip(size)?;
                    database = Some(Entry { size, at, hash });
                    checksums.push_str(&format!("{}  {name}\n", hex(&hash)));
                }
                Some(Name::Picture(key, path)) => {
                    if !seen.insert(path.clone()) {
                        return Err(damaged(format!("`{name}` is in it twice")));
                    }
                    let hash = reader.skip(size)?;
                    checksums.push_str(&format!("{}  {name}\n", hex(&hash)));
                    let entry = Entry { size, at, hash };
                    pictures.push(PictureEntry { key, path, entry });
                }
                Some(Name::Checksums) => {
                    reader.compare(size, &checksums)?;
                    reader.end()?;
                    break;
                }
                _ => {
                    return Err(damaged(format!(
                        "`{}` doesn't belong in it, or not at this place",
                        name.escape_debug()
                    )));
                }
            }
        }
        let fits = match about.holds {
            Holds::Site => database.is_some(),
            Holds::Database => database.is_some() && pictures.is_empty(),
            Holds::Pictures => database.is_none(),
        };
        if !fits {
            return Err(damaged("it doesn't hold what it says"));
        }
        Ok(Self {
            about,
            database,
            pictures,
            file: Arc::new(Mutex::new(file)),
        })
    }

    /// What is in a file, piece by piece. It ends with an error if the backup was changed since it was checked, so
    /// whoever writes it keeps nothing of it then.
    pub fn read(&self, entry: &Entry) -> impl Stream<Item = io::Result<Bytes>> + Send + 'static + use<> {
        let file = Arc::clone(&self.file);
        let (at, size, expected) = (entry.at, entry.size, entry.hash);
        stream::try_unfold((0_u64, Sha256::new()), move |(done, mut hash)| {
            let file = Arc::clone(&file);
            async move {
                if done == size {
                    // The last piece was given together with the comparison below.
                    return Ok(None);
                }
                let most = usize::try_from(size - done).unwrap_or(usize::MAX).min(PIECE);
                let mut piece = vec![0; most];
                {
                    let mut file = file.lock().unwrap_or_else(PoisonError::into_inner);
                    file.seek(SeekFrom::Start(at + done))?;
                    file.read_exact(&mut piece)?;
                }
                hash.update(&piece);
                let done = done + most as u64;
                if done == size && hash.clone().finalize()[..] != expected {
                    return Err(io::Error::other("the backup was changed while it was read"));
                }
                Ok(Some((Bytes::from(piece), (done, hash))))
            }
        })
    }
}

struct Reader<R> {
    from: R,
    at: u64,
    length: u64,
}

impl<R: Read> Reader<R> {
    /// The name and the size of the next file, or nothing at an empty block.
    fn header(&mut self) -> Result<Option<(String, u64)>, Refused> {
        let mut header = Header::new_old();
        self.fill(header.as_mut_bytes())?;
        if header.as_bytes().iter().all(|byte| *byte == 0) {
            return Ok(None);
        }
        let place = self.at - BLOCK;
        let wrong = || damaged(format!("what it says at byte {place} can't be read"));
        let written = header.cksum().map_err(|_| wrong())?;
        let mut same = header.clone();
        same.set_cksum();
        if same.cksum().ok() != Some(written) || header.as_ustar().is_none() {
            return Err(wrong());
        }
        if header.entry_type() != EntryType::Regular {
            return Err(damaged(format!("something at byte {place} isn't a file")));
        }
        let size = header.entry_size().map_err(|_| wrong())?;
        let name = String::from_utf8(header.path_bytes().into_owned()).map_err(|_| wrong())?;
        // With what comes after it. Without room for that, somebody lies or the rest is missing.
        let needed = size
            .checked_next_multiple_of(BLOCK)
            .and_then(|size| size.checked_add(self.at));
        if needed.is_none_or(|needed| needed > self.length) {
            return Err(damaged(format!("it ends in the middle of `{}`", name.escape_debug())));
        }
        Ok(Some((name, size)))
    }

    /// The first file. Without it, it's no backup.
    fn about(&mut self) -> Result<(About, [u8; 32]), Refused> {
        let not_one = |refused| match refused {
            Refused::Io(error) => Refused::Io(error),
            _ => Refused::NotOne,
        };
        let (name, size) = self.header().map_err(not_one)?.ok_or(Refused::NotOne)?;
        if name != ABOUT || size > LONGEST_ABOUT {
            return Err(Refused::NotOne);
        }
        let mut text = vec![0; usize::try_from(size).map_err(|_| Refused::NotOne)?];
        self.fill(&mut text).map_err(not_one)?;
        self.pad(size)?;

        /// What every version must be able to read.
        #[derive(Deserialize)]
        struct Kind {
            format: String,
            format_version: u32,
        }
        let kind: Kind = serde_json::from_slice(&text).map_err(|_| Refused::NotOne)?;
        if kind.format != FORMAT {
            return Err(Refused::NotOne);
        }
        if kind.format_version > FORMAT_VERSION {
            return Err(Refused::Newer);
        }
        let about = serde_json::from_slice(&text).map_err(|error| {
            // It repeats what somebody else wrote, which could move the cursor or change colors.
            damaged(format!("`{ABOUT}` can't be read: {}", error.to_string().escape_debug()))
        })?;
        Ok((about, Sha256::digest(&text).into()))
    }

    /// Go past a file, and give its checksum.
    fn skip(&mut self, size: u64) -> Result<[u8; 32], Refused> {
        let mut hash = Sha256::new();
        let mut piece = vec![0; PIECE];
        let mut left = size;
        while left > 0 {
            let most = usize::try_from(left).unwrap_or(usize::MAX).min(PIECE);
            self.fill(&mut piece[..most])?;
            hash.update(&piece[..most]);
            left -= most as u64;
        }
        self.pad(size)?;
        Ok(hash.finalize().into())
    }

    /// Compare the checksums in the file with those that are right.
    fn compare(&mut self, size: u64, right: &str) -> Result<(), Refused> {
        // They have one line for each file in it, so their size is known too. A larger one is never read.
        if size != right.len() as u64 {
            return Err(damaged("its list of checksums is for other files"));
        }
        let mut written = vec![0; right.len()];
        self.fill(&mut written)?;
        self.pad(size)?;
        let mut lines = written.split(|byte| *byte == b'\n').zip(right.split('\n'));
        match lines.find(|(written, right)| *written != right.as_bytes()) {
            None => Ok(()),
            Some((_, right)) => {
                let name = right.split_once("  ").map_or(CHECKSUMS, |(_, name)| name);
                Err(damaged(format!("`{name}` isn't what its checksum says")))
            }
        }
    }

    /// Nothing but empty blocks, two or more.
    fn end(&mut self) -> Result<(), Refused> {
        if self.length - self.at < 2 * BLOCK {
            return Err(damaged("its end is missing"));
        }
        let mut block = [0; BLOCK as usize];
        while self.at < self.length {
            let most = usize::try_from(self.length - self.at)
                .unwrap_or(usize::MAX)
                .min(block.len());
            self.fill(&mut block[..most])?;
            if block[..most].iter().any(|byte| *byte != 0) {
                return Err(damaged("there is something after its end"));
            }
        }
        Ok(())
    }

    fn pad(&mut self, size: u64) -> Result<(), Refused> {
        let mut rest = [0; BLOCK as usize];
        let rest = &mut rest[..padding(size) as usize];
        self.fill(rest)?;
        if rest.iter().any(|byte| *byte != 0) {
            return Err(damaged(format!("something is hidden before byte {}", self.at)));
        }
        Ok(())
    }

    fn fill(&mut self, buffer: &mut [u8]) -> Result<(), Refused> {
        self.from.read_exact(buffer).map_err(|error| match error.kind() {
            io::ErrorKind::UnexpectedEof => damaged("its end is missing"),
            _ => Refused::Io(error),
        })?;
        self.at += buffer.len() as u64;
        Ok(())
    }
}

#[cfg(test)]
#[path = "archive_tests.rs"]
mod tests;
