//! Telling a picture that can't be read from a storage that can't.

use std::collections::BTreeSet;

use componentor_core::files::FilePath;
use laravel::ErrorContext as _;

use crate::files::FilesOn;

const FAILS: &str = "the storage for pictures can't be read";

/// How it goes with reading the pictures of one site. Wrong permissions or a bad place on the disk cost one of them. When
/// the storage itself fails, everything must stop, or all of them would seem to be damaged.
#[derive(Debug)]
pub struct Reading<'a> {
    files: &'a FilesOn,
    has_worked: bool,
    unreadable: BTreeSet<String>,
}

impl<'a> Reading<'a> {
    pub fn new(files: &'a FilesOn) -> Self {
        Self {
            files,
            has_worked: false,
            unreadable: BTreeSet::new(),
        }
    }

    pub fn worked(&mut self) {
        self.has_worked = true;
    }

    /// `path` can't be read. Fails when it isn't only that one.
    pub async fn failed(&mut self, path: &FilePath, error: laravel::Error) -> laravel::Result<()> {
        // Something else in the same storage, which is mostly not there. Hearing that is enough.
        self.files.owner().await.context(FAILS)?;
        let (folder, _) = path.as_str().rsplit_once('/').unwrap_or_default();
        self.unreadable.insert(folder.to_owned());
        if !self.has_worked && self.unreadable.len() > 1 {
            return Err(error.context(FAILS));
        }
        tracing::debug!(error = format!("{error:#}"), "`{path}` can't be read");
        Ok(())
    }
}
