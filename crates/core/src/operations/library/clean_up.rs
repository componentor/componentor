//! What nobody can bring back any more is removed (record 0009, decision 19).
//!
//! Several copies of the server can do this at once, and while people work. A picture that is restored at the same
//! moment is kept: its row has moved on, so it isn't deleted. A file is only deleted after its key was given out,
//! and after that no changeset can take the key.

use super::{DAY, DAYS_KEPT, Library, Loaded};
use crate::content::media::EarlierFile;
use crate::files::FileKey;
use crate::operations::Host;
use crate::ports::{Files, Storage, Unused};
use crate::query::{Comparison, Filter, Query, Target};
use crate::record::{Kind, Scalar};
use crate::{Actor, Error, Result, Timestamp};

/// How many to take at once.
const AT_ONCE: u32 = 100;

/// What a clean-up removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CleanedUp {
    /// Pictures that were in the trash for 30 days.
    pub pictures: u64,
    /// Earlier files of pictures that were replaced 30 days ago.
    pub earlier: u64,
    /// The folders with files that nobody uses. Those of the two above too.
    pub files: u64,
}

impl<S: Storage, H: Host> Library<'_, S, H> {
    /// Remove everything that has had its time, and the files that broken uploads left behind.
    ///
    /// # Errors
    ///
    /// Returns an error when the database or the storage for files fails. What was done until then stays done, and
    /// the next clean-up goes on from there.
    pub async fn clean_up(&self, files: &impl Files) -> Result<CleanedUp> {
        let since = Timestamp::from_unix_millis(self.now().unix_millis().saturating_sub(DAYS_KEPT * DAY));
        let mut done = CleanedUp::default();
        let mut query = old(Kind::Media, "trashed_at", since);
        loop {
            let page = self.storage.query(&query).await?;
            for record in page.records {
                let loaded = Loaded::from(record)?;
                done.pictures += u64::from(is_done(self.delete_as(Actor::system(), &loaded).await)?);
            }
            let Some(next) = page.next else { break };
            query = query.after(next);
        }
        let mut query = old(Kind::MediaFile, "created_at", since);
        loop {
            let page = self.storage.query(&query).await?;
            for record in page.records {
                let mut builder = self.builder(Actor::system(), [&record])?;
                builder.delete(&record)?;
                builder.leave(EarlierFile::from_record(&record)?.file.key);
                done.earlier += u64::from(is_done(self.storage.apply(&builder.build()).await.map(|_| ()))?);
            }
            let Some(next) = page.next else { break };
            query = query.after(next);
        }
        done.files = self.delete_unused_files(files).await?;
        Ok(done)
    }

    /// Delete the files that nobody uses and nobody can use any more. Returns how many folders are gone.
    ///
    /// # Errors
    ///
    /// Returns an error when the database or the storage for files fails.
    pub async fn delete_unused_files(&self, files: &impl Files) -> Result<u64> {
        let mut deleted = 0;
        loop {
            let keys = self.storage.unused_files(Unused::Before(self.now()), AT_ONCE).await?;
            if keys.is_empty() {
                return Ok(deleted);
            }
            deleted += keys.len() as u64;
            self.delete_files(files, keys).await?;
        }
    }

    /// Delete the files of an upload that came to nothing. If a picture has them after all, they stay: whoever asks
    /// may have lost the database just when it was saved, and can't know.
    ///
    /// # Errors
    ///
    /// Returns an error when the database or the storage for files fails. The clean-up deletes them later.
    pub async fn give_up(&self, files: &impl Files, key: &FileKey) -> Result<()> {
        let keys = self.storage.unused_files(Unused::Key(key), 1).await?;
        self.delete_files(files, keys).await
    }

    async fn delete_files(&self, files: &impl Files, keys: Vec<FileKey>) -> Result<()> {
        for key in keys {
            files.delete_all(&key).await?;
            self.storage.forget_files(&key).await?;
        }
        Ok(())
    }
}

/// Whether it was done here. Someone else can have changed or deleted the row since it was read.
pub(super) fn is_done(result: Result<()>) -> Result<bool> {
    match result {
        Ok(()) => Ok(true),
        Err(Error::Conflict { .. }) => Ok(false),
        Err(error) => Err(error),
    }
}

fn old(kind: Kind, column: &str, since: Timestamp) -> Query {
    let query = Query::new(kind).filter(Filter::Compare {
        target: Target::Column(column.into()),
        comparison: Comparison::Le,
        value: Scalar::Timestamp(since),
    });
    query.limit(AT_ONCE)
}
