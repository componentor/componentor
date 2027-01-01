//! Files on this server's own disk or in S3-compatible storage: the core's [`Files`] port on the framework's disks.
//! `FILESYSTEM_DISK` chooses, and nothing else knows the difference.
//!
//! The framework's disks already write a file whole or not at all. On a disk of the server, the file gets another
//! name until it's all there. S3 shows nothing until it has everything.

use componentor_core::files::{FileKey, FilePath};
use componentor_core::ports::Files;
use componentor_core::{Error, Result};
use futures_util::Stream;
use laravel::axum::body::Bytes;
use laravel::storage::{self, Disk, FileResponse, NotFound, ReadFile};

/// No picture can have this name, because it isn't a key.
const OWNER: &str = "media/owner";
const LONGEST_OWNER: u64 = 200;

/// The files on one disk.
#[derive(Debug, Clone)]
pub struct FilesOn(Disk);

impl FilesOn {
    #[must_use]
    pub fn disk(disk: Disk) -> Self {
        Self(disk)
    }

    /// The disk that the settings choose.
    ///
    /// # Errors
    ///
    /// When there is no such disk, or its settings aren't complete.
    pub fn chosen() -> laravel::Result<Self> {
        storage::default_disk().map(Self)
    }
}

/// What only the server needs: files that never are in memory as a whole.
impl FilesOn {
    /// Write what `stream` gives. When it fails, there's no file.
    ///
    /// # Errors
    ///
    /// The stream's own error, or when the storage can't be written to.
    pub async fn receive<S, E>(&self, path: &FilePath, stream: S) -> laravel::Result<()>
    where
        S: Stream<Item = std::result::Result<Bytes, E>> + Send + 'static,
        E: Into<laravel::Error> + 'static,
    {
        self.0.write_stream(path.as_str(), stream).await
    }

    /// The folder on the server's own disk that the files are in. `None` for S3.
    ///
    /// # Errors
    ///
    /// When the storage has no such folder.
    pub fn folder(&self) -> laravel::Result<Option<std::path::PathBuf>> {
        self.0.path("media")
    }

    /// Which site deletes files in this storage, if one has said so. See [`crate::backup::owner`].
    ///
    /// # Errors
    ///
    /// When the storage fails, or has something else there.
    pub async fn owner(&self) -> laravel::Result<Option<String>> {
        match self.0.get_with_limit(OWNER, LONGEST_OWNER).await {
            Ok(found) => Ok(Some(String::from_utf8(found.into())?)),
            Err(error) if error.is::<NotFound>() => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Say which site deletes files in this storage.
    ///
    /// # Errors
    ///
    /// When the storage can't be written to.
    pub async fn set_owner(&self, id: &str) -> laravel::Result<()> {
        self.0.put(OWNER, id.as_bytes().to_vec()).await
    }

    /// Write a whole file. It's the same as [`Files::write`], but says why it failed.
    ///
    /// # Errors
    ///
    /// When the storage can't be written to.
    pub async fn keep(&self, path: &FilePath, contents: Vec<u8>) -> laravel::Result<()> {
        self.0.put(path.as_str(), contents).await
    }

    /// The file as an answer, of which a browser can ask for a part.
    ///
    /// # Errors
    ///
    /// When the path isn't one, which ours always are.
    pub fn show(&self, path: &FilePath) -> laravel::Result<FileResponse> {
        self.0.response(path.as_str())
    }

    /// The file, to read piece by piece.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] when there's no such file, and [`Error::Port`] when the storage fails.
    pub async fn open(&self, path: &FilePath) -> Result<ReadFile> {
        self.0.read_stream(path.as_str()).await.map_err(failed)
    }
}

#[allow(clippy::needless_pass_by_value)] // For `map_err`.
fn failed(error: laravel::Error) -> Error {
    if error.is::<NotFound>() {
        return Error::NotFound;
    }
    Error::Port {
        port: "files",
        message: format!("{error:#}"),
    }
}

impl Files for FilesOn {
    async fn read(&self, path: &FilePath, most: u64) -> Result<Vec<u8>> {
        let bytes = self.0.get_with_limit(path.as_str(), most).await.map_err(failed)?;
        Ok(bytes.into())
    }

    async fn size(&self, path: &FilePath) -> Result<u64> {
        self.0.size(path.as_str()).await.map_err(failed)
    }

    async fn write(&self, path: &FilePath, contents: Vec<u8>) -> Result<()> {
        self.0.put(path.as_str(), contents).await.map_err(failed)
    }

    async fn delete(&self, path: &FilePath) -> Result<()> {
        self.0.delete(path.as_str()).await.map_err(failed)
    }

    async fn delete_all(&self, key: &FileKey) -> Result<()> {
        self.0.delete_directory(&key.folder()).await.map_err(failed)
    }
}
