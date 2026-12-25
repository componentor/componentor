//! Which site a storage for pictures belongs to (record 0010, decision 21).
//!
//! Somebody who tries a backup on another computer, with the same settings, has two sites with one S3 bucket. Each
//! would delete what the other still needs. So the storage says which site it belongs to, and only that one deletes.
//!
//! A site is known by a random number in a file beside its database. It can't be in the database, because the backup
//! would bring it along. A backup only says which number it's from, so that another site's never takes its place. Only SQLite sites have one: the others can't be copied with `backup`, and several servers
//! can share their database.

use std::io;
use std::path::Path;

use laravel::db;

use super::place;
use crate::files::FilesOn;

pub(super) const ID: &str = ".id";
/// 128 random bits, in letters.
const LENGTH: usize = 32;

/// Why nothing is deleted, and what to do about it.
pub const ANOTHERS: &str = "The storage for pictures belongs to another site, which may still need them. When that site \
                            is gone for good, run `pictures:take-over`.";

/// Whether this site may delete files in its storage. The first one that asks gets a storage that nobody has.
pub async fn may_delete(files: &FilesOn) -> laravel::Result<bool> {
    let Some(database) = place::sqlite_file(&db::default_connection()?) else {
        return Ok(true);
    };
    claim(files, &database).await
}

/// [`may_delete`], for the site with this database.
pub async fn claim(files: &FilesOn, database: &Path) -> laravel::Result<bool> {
    if files.folder()?.is_some() {
        // The server's own disk, in the site's own folder.
        return Ok(true);
    }
    let id = id(database)?;
    if files.owner().await?.is_none() {
        files.set_owner(&id).await?;
    }
    // Another one may have done the same at this moment. The last one has it.
    Ok(files.owner().await?.is_some_and(|owner| owner == id))
}

/// Whether the storage belongs to another site than the one with this database. Changes nothing.
pub async fn is_anothers(files: &FilesOn, database: &Path) -> laravel::Result<bool> {
    if files.folder()?.is_some() {
        return Ok(false);
    }
    let Some(owner) = files.owner().await? else {
        return Ok(false);
    };
    Ok(read(database)?.is_none_or(|id| id != owner))
}

/// Whether nobody has said yet whose storage this is, though somebody could share it. Changes nothing.
pub async fn is_nobodys(files: &FilesOn) -> laravel::Result<bool> {
    Ok(files.folder()?.is_none() && files.owner().await?.is_none())
}

/// Give the storage to the site with this database. The one that had it deletes nothing any more.
pub async fn take_over(files: &FilesOn, database: &Path) -> laravel::Result<()> {
    files.set_owner(&id(database)?).await
}

fn read(database: &Path) -> laravel::Result<Option<String>> {
    let file = place::beside(database, ID);
    match std::fs::read_to_string(&file) {
        Ok(id) if id.len() == LENGTH && id.bytes().all(|byte| byte.is_ascii_hexdigit()) => Ok(Some(id)),
        Ok(_) => Err(laravel::Error::msg(format!(
            "`{}` was changed, so nobody knows whether the pictures belong to this site. Delete it, and run \
             `pictures:take-over` if they do.",
            file.display()
        ))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// The number of this site. It's made when it's first needed.
pub fn id(database: &Path) -> laravel::Result<String> {
    if let Some(id) = read(database)? {
        return Ok(id);
    }
    let mut random = [0; LENGTH / 2];
    getrandom::fill(&mut random).map_err(io::Error::from)?;
    let id: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
    // Written under another name first, so that nobody ever reads half of it.
    let file = place::beside(database, ID);
    let new = place::beside(&file, &format!("-{id}"));
    let written = (|| {
        io::Write::write_all(&mut place::private_file(&new)?, id.as_bytes())?;
        if std::fs::hard_link(&new, &file).is_err() && !file.exists() {
            // This disk has only one name for a file.
            return std::fs::rename(&new, &file);
        }
        Ok(())
    })();
    place::remove(&new)?;
    written?;
    // Another program may have been first.
    read(database)?.ok_or_else(|| laravel::Error::msg("the number of this site couldn't be written down"))
}
