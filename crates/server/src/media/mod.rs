//! The library of pictures on this server: receiving files, making their copies and giving them out (record 0009, build
//! step 2). Who may do what, and what is stored, is up to the core's [`Library`].
//!
//! | Module | What it does |
//! |---|---|
//! | `line` | how many files a person can have on their way, and whose is next |
//! | `disk` | room on the disk for all files that are on their way together |
//! | `pace` | how fast a file must arrive |
//! | `memory` | how much memory a picture may take on this server |
//! | `upload` | one file, from the first byte to a picture in the library |
//! | `worker` | a program of its own that makes the copies |
//! | `refused` | why a file didn't become a picture, for programs and in the reader's language |
//! | `web` | a picture at an address on the web, for an AI tool |
//! | `json` | a picture as JSON, with the addresses of its copies |
//! | `serve` | copies for visitors, and originals for those who may edit them |

mod disk;
mod json;
mod line;
mod memory;
mod pace;
mod refused;
mod sent;
mod serve;
mod upload;
mod web;
pub mod worker;

use componentor_core::operations::Library;
use componentor_core::operations::library::CleanedUp;
use componentor_store_laravel::LaravelStore;
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::http::middleware::Timeout;
use laravel::time::ToSpan;

pub use disk::Space;
pub use json::{Copies, details, earlier, found, picture, uses};
pub use line::{MOST_FOR_A_PERSON, Place, Uploads, Whose};
pub use memory::MOST as MOST_MEMORY_FOR_A_PICTURE;
pub use pace::{TooSlow, fast_enough};
pub use refused::{Rejected, Said, Wrong, left_out};
pub use sent::Sent;
pub use serve::{copy, original, visit};
pub use upload::{Done, Received, Step, Upload};
pub use web::{PICTURES, fetch};

use crate::api::ServerHost;
use crate::backup::in_use::{Deleting, deleting};
use crate::backup::owner;
use crate::files::FilesOn;
use crate::limits::Room;
use crate::outside::{Allowed, Outside};

/// The uploads of this copy of the server, and the job that removes what has had its time.
#[derive(Debug)]
pub struct MediaServiceProvider;

impl ServiceProvider for MediaServiceProvider {
    fn register(&self, app: &mut Registrar) {
        app.singleton(async |_| Ok(Uploads::default()));
        app.singleton(async |_| Ok(Room::default()));
        app.singleton(async |_| {
            let allowed = laravel::config::config().section::<Allowed>().mail_servers.clone();
            Ok(Outside::internet().allowing(allowed.unwrap_or_default()))
        });
        app.ticks()
            .every(1.hour(), clean_up)
            .name("media:clean-up")
            .jitter(5.minutes())
            .when(|host| host.is_server());
    }
}

/// How long the server may take to answer whoever sends a file. The usual 30 seconds would cut off a large one on a slow
/// line, and one that waits behind others. Each step has a limit of its own instead: to arrive, and to make the copies.
#[must_use]
pub const fn patience() -> Timeout {
    Timeout::none()
}

/// Delete the files of pictures that were just deleted for good. Nobody waits for it, and the clean-up does what is
/// left, also when a backup is being made that needs them.
pub fn delete_files() {
    let work = async {
        let Deleting::Allowed(_lock) = deleting()? else {
            return Ok(());
        };
        let files = FilesOn::chosen()?;
        if !owner::may_delete(&files).await? {
            return Ok(());
        }
        let host = ServerHost::start()?;
        let storage = LaravelStore::new();
        Library::new(&storage, &host).delete_unused_files(&files).await?;
        Ok(())
    };
    if let Err(error) = laravel::task::background(work) {
        tracing::warn!(%error, "the files are deleted later");
    }
}

/// Remove pictures that were in the trash for 30 days, earlier files after 30 days, and what broken uploads left
/// behind. Safe to run from several copies of the server at once, and while people upload. While a backup is being made,
/// it leaves everything for the next time. In a storage that belongs to another site, it deletes nothing.
///
/// # Errors
///
/// When the database or the storage for files fails. The next one goes on from there.
pub async fn clean_up() -> laravel::Result<()> {
    let Deleting::Allowed(_lock) = deleting()? else {
        return Ok(());
    };
    let files = FilesOn::chosen()?;
    if !owner::may_delete(&files).await? {
        tracing::warn!("Nothing is deleted from the trash. {}", owner::ANOTHERS);
        return Ok(());
    }
    let host = ServerHost::start()?;
    let storage = LaravelStore::new();
    let done = Library::new(&storage, &host).clean_up(&files).await?;
    if done != CleanedUp::default() {
        tracing::info!(?done, "cleaned up the library of pictures");
    }
    Ok(())
}
