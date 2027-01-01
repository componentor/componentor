//! What a backup needs to know about the content of a site's database. It also reads databases from before some of
//! the tables were there.

use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io;

use componentor_accounts::audit::Action;
use componentor_core::Error;
use componentor_core::content::design::DESIGN;
use componentor_core::content::media::{ORIGINAL, film_of};
use componentor_core::design::Design;
use componentor_core::files::{FileKey, FilePath};
use laravel::ErrorContext as _;
use laravel::db::{Connection, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::{Timestamp, ToSpan as _};
use serde_json::Value as Json;
use sha2::{Digest as _, Sha256};

/// The tables whose rows have files. The files of fonts are in the design, which is a setting.
const WITH_FILES: [&str; 2] = ["media", "media_files"];
const UNUSED: &str = "unused_files";
/// What lets somebody or something in. The codes that prove who somebody is, such as passkeys and passwords, aren't among them.
const LOGINS: [&str; 4] = ["sessions", "links", "connection_tokens", "connections"];

pub(super) async fn has(db: &Connection, table: &str) -> laravel::Result<bool> {
    db.schema().has_table(table).await
}

/// A file of a picture, and what the database knows about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub path: FilePath,
    pub bytes: Option<u64>,
    /// Its SHA-256, or the beginning of it. An original and a font have one.
    pub hash: Option<Vec<u8>>,
}

/// What a file really is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Content {
    pub bytes: u64,
    pub hash: [u8; 32],
}

impl Content {
    /// Read a whole file.
    pub fn read(mut file: File) -> io::Result<Self> {
        let (mut hash, mut bytes) = (Sha256::new(), 0);
        let mut piece = vec![0; 1 << 16];
        loop {
            match io::Read::read(&mut file, &mut piece)? {
                0 => break,
                read => {
                    hash.update(&piece[..read]);
                    bytes += read as u64;
                }
            }
        }
        Ok(Self {
            bytes,
            hash: hash.finalize().into(),
        })
    }
}

/// Whether a file is what the database says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Good,
    Damaged,
    /// It has the right size, and the database knows no more about it.
    Unknown,
}

impl Known {
    pub fn judge(&self, content: Content) -> Verdict {
        match &self.hash {
            Some(hash) if content.hash.starts_with(hash) => Verdict::Good,
            Some(_) => Verdict::Damaged,
            None if self.bytes.is_some_and(|bytes| bytes != content.bytes) => Verdict::Damaged,
            None => Verdict::Unknown,
        }
    }
}

/// The files of all pictures and fonts, by their key.
#[derive(Debug, Default)]
pub struct Pictures {
    pub files: BTreeMap<FileKey, Vec<Known>>,
    /// What they take together, as the database says.
    pub bytes: u64,
}

impl Pictures {
    pub async fn of(db: &Connection) -> laravel::Result<Self> {
        #[derive(laravel::db::FromRow)]
        struct Row {
            file_key: String,
            bytes: i64,
            stored_bytes: i64,
            hash: String,
            copies: Json,
        }
        /// Only pictures have it, and the files that they had before don't.
        #[derive(laravel::db::FromRow)]
        struct Films {
            file_key: String,
            fields: Json,
        }
        let mut pictures = Self::default();
        for table in WITH_FILES {
            if !has(db, table).await? {
                continue;
            }
            let rows: Vec<Row> = db
                .table(table)
                .select(["file_key", "bytes", "stored_bytes", "hash", "copies"])
                .get()
                .await?;
            let mut films = BTreeMap::new();
            if table == "media" {
                let with_fields: Vec<Films> = db.table(table).select(["file_key", "fields"]).get().await?;
                films.extend(with_fields.into_iter().filter_map(|one| {
                    let film = film_of(&one.fields, &one.file_key)?;
                    Some((one.file_key, film))
                }));
            }
            for row in rows {
                let (key, mut files) = files_of(&row.file_key, &row.copies)
                    .with_context(|| format!("`{table}` has a row whose files have no proper names"))?;
                files[0].bytes = u64::try_from(row.bytes).ok();
                files[0].hash = hash(&row.hash);
                if let Some(film) = films.remove(&row.file_key) {
                    files.push(Known {
                        path: key.file(&film.name)?,
                        bytes: Some(film.bytes),
                        hash: None,
                    });
                }
                // After damage, or in a backup from a stranger, a size can be anything.
                let bytes = u64::try_from(row.stored_bytes).unwrap_or(0);
                pictures.bytes = pictures.bytes.saturating_add(bytes);
                pictures.files.insert(key, files);
            }
        }
        for file in design(db).await?.fonts().iter().flat_map(|(_, family)| &family.files) {
            pictures.bytes = pictures.bytes.saturating_add(file.bytes);
            let known = Known {
                path: file.path()?,
                bytes: Some(file.bytes),
                hash: digits(&file.hash),
            };
            pictures.files.insert(file.key.clone(), vec![known]);
        }
        Ok(pictures)
    }

    pub fn count(&self) -> usize {
        self.files.values().map(Vec::len).sum()
    }

    pub fn paths(&self) -> impl Iterator<Item = &FilePath> {
        self.files.values().flatten().map(|file| &file.path)
    }
}

/// The design of the site, with its own fonts.
async fn design(db: &Connection) -> laravel::Result<Design> {
    #[derive(laravel::db::FromRow)]
    struct Row {
        value: Option<Json>,
    }
    if !has(db, "options").await? {
        return Ok(Design::default());
    }
    let row = db.table("options").filter(col("name").eq(DESIGN));
    let row: Vec<Row> = row.use_write_connection().select(["value"]).get().await?;
    let stored = row.into_iter().next().and_then(|row| row.value);
    Ok(stored.map(|stored| Design::from_stored(&stored)).unwrap_or_default())
}

/// The original first, and then its copies.
fn files_of(key: &str, copies: &Json) -> laravel::Result<(FileKey, Vec<Known>)> {
    let key = FileKey::parse(key).ok_or_else(|| laravel::Error::msg("a key isn't one"))?;
    let copies = copies
        .as_array()
        .ok_or_else(|| laravel::Error::msg("its list of copies isn't one"))?;
    let copies = copies
        .iter()
        .map(|copy| (copy["name"].as_str().unwrap_or_default(), copy["bytes"].as_u64()));
    let files = [(ORIGINAL, None)]
        .into_iter()
        .chain(copies)
        .map(|(name, bytes)| {
            let path = key.file(name)?;
            Ok(Known {
                path,
                bytes,
                hash: None,
            })
        })
        .collect::<Result<_, Error>>()?;
    Ok((key, files))
}

/// The SHA-256 that 64 hexadecimal digits are.
fn hash(text: &str) -> Option<Vec<u8>> {
    digits(text).filter(|bytes| bytes.len() == 32)
}

/// The bytes that hexadecimal digits are.
fn digits(text: &str) -> Option<Vec<u8>> {
    let digits: Vec<_> = text.chars().map(|digit| digit.to_digit(16)).collect::<Option<_>>()?;
    let (pairs, []) = digits.as_chunks::<2>() else {
        return None;
    };
    let bytes = pairs.iter().map(|pair| u8::try_from(pair[0] * 16 + pair[1]).ok());
    bytes.collect()
}

/// Whether some picture or font has this key now.
pub async fn is_used(db: &Connection, key: &FileKey) -> laravel::Result<bool> {
    for table in WITH_FILES {
        let row = db.table(table).filter(col("file_key").eq(key.as_str().to_owned()));
        if row.use_write_connection().exists().await? {
            return Ok(true);
        }
    }
    Ok(design(db).await?.fonts().keys().any(|one| one == key))
}

/// Every key that has files, or may have some: those of pictures and fonts, and those that wait to be deleted.
pub async fn all_keys(db: &Connection) -> laravel::Result<HashSet<FileKey>> {
    let mut keys = HashSet::new();
    for table in WITH_FILES.into_iter().chain([UNUSED]) {
        if has(db, table).await? {
            let found: Vec<String> = db.table(table).pluck("file_key").await?;
            keys.extend(found.iter().filter_map(|key| FileKey::parse(key)));
        }
    }
    keys.extend(design(db).await?.fonts().keys().cloned());
    Ok(keys)
}

/// Let the site's clean-up delete these files in a day. A picture that has them by then keeps them.
pub async fn set_aside(db: &Connection, keys: &[FileKey]) -> laravel::Result<()> {
    if keys.is_empty() || !has(db, UNUSED).await? {
        return Ok(());
    }
    let until: Timestamp = laravel::now().timestamp() + 24.hours();
    db.transaction(async |_| {
        keep(db, keys).await?;
        for key in keys {
            db.table(UNUSED)
                .insert(values! { file_key: key.as_str().to_owned(), unused_at: until, deleting: false })
                .await?;
        }
        Ok(())
    })
    .await
}

/// Don't let the clean-up delete these.
pub async fn keep(db: &Connection, keys: impl IntoIterator<Item = &FileKey>) -> laravel::Result<()> {
    for key in keys {
        let row = db.table(UNUSED).filter(col("file_key").eq(key.as_str().to_owned()));
        row.delete().await?;
    }
    Ok(())
}

/// Let everything that waits to be deleted wait for its 30 days again. An old backup would otherwise lose its trash to
/// the first clean-up, before anybody can look into it.
pub async fn wait_again(db: &Connection) -> laravel::Result<()> {
    let now: Timestamp = laravel::now().timestamp();
    let trashed = db.table("media").filter(col("trashed_at").is_not_null());
    trashed.update(values! { trashed_at: now }).await?;
    db.table("media_files").update(values! { created_at: now }).await?;
    // An upload that was under way in the backup may be a picture of the replaced site by now.
    let later = now + (30 * 24).hours();
    db.table(UNUSED).update(values! { unused_at: later }).await?;
    Ok(())
}

/// Whether anybody would miss this database. A new one has only tables and settings.
pub async fn has_content(db: &Connection) -> laravel::Result<bool> {
    for table in ["users", "posts", "media"] {
        if has(db, table).await? && db.table(table).exists().await? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Sign everyone out, and end everything else that lets somebody in: links, and what AI tools were given.
pub async fn end_logins(db: &Connection) -> laravel::Result<()> {
    for table in LOGINS {
        db.table(table).delete().await?;
    }
    Ok(())
}

/// Delete the recovery codes. Without the key that they were made with, none of them can ever work.
pub async fn delete_recovery_codes(db: &Connection) -> laravel::Result<u64> {
    db.table("recovery_codes").delete().await
}

/// Write down in the Event log what the server did, which no person did.
pub async fn write_down(db: &Connection, action: Action) -> laravel::Result<()> {
    let entry = values! {
        id: uuid7(),
        person_id: Uuid::nil(),
        action: action.as_str(),
        happened_at: laravel::now().timestamp(),
    };
    db.table("audit_log").insert(entry).await?;
    Ok(())
}

/// How large the database is, in bytes, with what isn't in its file yet.
pub async fn size(db: &Connection) -> laravel::Result<u64> {
    let size = db
        .query("SELECT page_count * page_size FROM pragma_page_count, pragma_page_size")
        .scalar::<i64>()
        .await?;
    Ok(u64::try_from(size.unwrap_or(0))?)
}

/// How many rows a table has. None without the table.
pub async fn count(db: &Connection, table: &str) -> laravel::Result<u64> {
    if !has(db, table).await? {
        return Ok(0);
    }
    db.table(table).count().await
}

/// Fail when a database file isn't whole.
pub async fn be_whole(db: &Connection) -> laravel::Result<()> {
    let problem = db.query("PRAGMA integrity_check(1)").scalar::<String>().await?;
    if problem.as_deref() == Some("ok") {
        return Ok(());
    }
    Err(laravel::Error::msg(format!(
        "the database is damaged: {}",
        problem.unwrap_or_default().escape_debug()
    )))
}

/// Fail when a database file isn't whole, or has something in it that a site's never has.
///
/// A trigger or a view would run with the site's own rights, whenever the site writes or reads.
pub async fn look_through(db: &Connection) -> laravel::Result<()> {
    // SQLite writes the beginning of each line of its schema itself, always in the same way, and goes by it when it
    // reads the schema. The kind and the page beside it can say something else. So only a line that begins like that
    // of a table or an index is fine, whatever anybody else wrote there.
    let strange = db
        .query(
            "SELECT type || ' ' || name FROM sqlite_schema WHERE NOT ifnull(rootpage > 0 AND CASE type \
             WHEN 'table' THEN substr(sql, 1, 13) = 'CREATE TABLE ' \
             WHEN 'index' THEN sql IS NULL OR substr(sql, 1, 13) = 'CREATE INDEX ' \
             OR substr(sql, 1, 20) = 'CREATE UNIQUE INDEX ' END, false) \
             UNION ALL SELECT type || ' ' || name FROM pragma_table_list WHERE schema = 'main' AND type <> 'table' \
             LIMIT 1",
        )
        .scalar::<String>()
        .await?;
    match strange {
        Some(strange) => Err(laravel::Error::msg(format!(
            "the database has something that Componentor never puts there: {}",
            strange.escape_debug()
        ))),
        // Only now, because it would run a part of what such a line names.
        None => be_whole(db).await,
    }
}
