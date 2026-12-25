//! The files that nobody uses, and what all pictures take (record 0009, decisions 19, 20 and 26).
//!
//! A key is in `unused_files` until a changeset takes it, in the same transaction that writes the picture's row. The
//! clean-up marks a key before it deletes its files, and a marked key can't be taken. Both are one statement on one
//! row, so the database decides who was first.

use componentor_core::files::FileKey;
use componentor_core::ports::Unused;
use componentor_core::{ChangeSet, Error, Kind, Result, Timestamp};
use laravel::db::{Builder, Connection, Values, col};

use crate::Refused;
use crate::convert::timestamp;

/// The kinds of rows whose files take space.
const WITH_FILES: [Kind; 2] = [Kind::Media, Kind::MediaFile];
const TABLE: &str = "unused_files";

fn row(connection: &Connection, key: &FileKey) -> Builder {
    connection
        .table(TABLE)
        .filter(col("file_key").eq(key.as_str().to_owned()))
}

pub(crate) async fn set_aside(connection: &Connection, key: &FileKey, until: Timestamp) -> laravel::Result<()> {
    let values = Values::new()
        .set("file_key", key.as_str().to_owned())
        .set("unused_at", timestamp(until)?)
        .set("deleting", false);
    connection.table(TABLE).insert(values).await?;
    Ok(())
}

/// Do what a changeset says about files, in its transaction.
pub(crate) async fn write(connection: &Connection, changes: &ChangeSet) -> laravel::Result<()> {
    for key in &changes.takes {
        let taken = row(connection, key).filter(col("deleting").eq(false)).delete().await?;
        if taken == 0 {
            return Err(Refused::Guard(Error::NotFound).into());
        }
    }
    if let Some(event) = changes.events.first() {
        for key in &changes.leaves {
            set_aside(connection, key, event.created_at).await?;
        }
    }
    if let Some(most) = changes.room {
        let needed = space_used(connection).await?;
        if needed > most {
            return Err(Refused::Guard(Error::NoRoom { needed, most }).into());
        }
    }
    Ok(())
}

pub(crate) async fn unused(connection: &Connection, which: Unused<'_>, limit: u32) -> laravel::Result<Vec<String>> {
    let keys: Vec<String> = match which {
        Unused::Key(key) => vec![key.as_str().to_owned()],
        Unused::Before(now) => {
            // Read first, so that each is marked by its key. A database then locks one row at a time, and never the
            // place where someone else is about to add one.
            let old = connection
                .table(TABLE)
                .filter(col("unused_at").le(timestamp(now)?))
                .order_by("unused_at")
                .limit(u64::from(limit))
                .pluck("file_key");
            old.await?
        }
    };
    let mut marked = Vec::new();
    for key in keys {
        let row = || connection.table(TABLE).filter(col("file_key").eq(key.clone()));
        row().update(Values::new().set("deleting", true)).await?;
        // Someone can have taken it since it was read.
        if row().filter(col("deleting").eq(true)).exists().await? {
            marked.push(key);
        }
    }
    Ok(marked)
}

pub(crate) async fn forget(connection: &Connection, key: &FileKey) -> laravel::Result<()> {
    row(connection, key).filter(col("deleting").eq(true)).delete().await?;
    Ok(())
}

pub(crate) async fn space_used(connection: &Connection) -> laravel::Result<u64> {
    let mut used = 0;
    for kind in WITH_FILES {
        let sum: Option<i64> = connection.table(kind.table()).sum("stored_bytes").await?;
        used += u64::try_from(sum.unwrap_or(0))?;
    }
    Ok(used)
}

pub(crate) fn key(text: &str) -> Result<FileKey> {
    FileKey::parse(text).ok_or_else(|| Error::Invalid("`unused_files` has a key that isn't one".into()))
}
