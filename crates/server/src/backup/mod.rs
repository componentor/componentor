//! Backing up a site, restoring it, and a copy of its database before every upgrade (record 0010).
//!
//! | Module | What it does |
//! |---|---|
//! | `archive` | the file that a backup is: writing one, and checking one from anybody |
//! | `place` | the database file of a SQLite site, and the files beside it |
//! | `in_use` | who uses the database now, and when pictures may be deleted |
//! | `key` | recognizing the site's `APP_KEY` without storing it |
//! | `stored` | what a backup needs to know about the content |
//! | `reading` | telling a picture that can't be read from a storage that can't |
//! | `content` | comparing what people made in two databases |
//! | `likeness` | whether what stays has what goes away |
//! | `earlier` | what becomes of an earlier backup with the same name |
//! | `make` | making a backup |
//! | `owner` | which site may delete files in a shared storage |
//! | `restore` | putting one in the place of a site |
//! | `sent` | a backup that is sent to the program instead of lying in a file |
//! | `replaced` | what was replaced, until it's removed |
//! | `upgrade` | the copy before an upgrade |
//! | `aging` | deleting copies and replaced sites that nobody can need any more, after 90 days |
//! | `commands` | `backup`, `restore`, `restore:clean-up`, `pictures:take-over` and `logout` |

pub mod aging;
pub mod archive;
mod commands;
pub mod content;
mod earlier;
pub mod in_use;
mod key;
pub mod likeness;
pub mod make;
pub mod owner;
pub mod place;
mod reading;
pub mod replaced;
pub mod restore;
pub(crate) mod sent;
pub mod stored;
pub mod upgrade;

use laravel::Result;
use laravel::container::{Container, Registrar};
use laravel::db;
use laravel::foundation::ServiceProvider;
use laravel::time::ToSpan as _;

use in_use::InUse;

const RUNNING: &str = "The site is running. Stop it first, and every other program that uses its database. Nothing was \
                       changed.";

/// What has just been done, for whoever waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step<'a> {
    Begun,
    DatabaseCopied,
    DatabasePacked,
    Migrating(&'a str),
    DatabaseReady,
    PicturesCompared,
    Putting,
    Picture {
        done: usize,
        all: usize,
    },
    Written,
    Checked,
    OldKept,
    /// The new database has the site's name.
    InPlace,
    Done,
}

/// Hears each step as soon as it's done.
pub type Say<'a> = &'a mut (dyn FnMut(Step<'_>) + Send);

/// Says that this program uses the database, before anything else does. It comes before all other providers.
#[derive(Debug)]
pub struct BackupServiceProvider;

impl ServiceProvider for BackupServiceProvider {
    fn register(&self, app: &mut Registrar) {
        app.instance(InUse::default());
        app.instance(make::Sending::default());
        app.instance(aging::Counting::default());
        // At the start too, because many never run for a whole day.
        app.ticks()
            .every(24.hours(), aging::clean_up)
            .name("backup:clean-up")
            .immediately()
            .when(|host| host.is_server());
        app.ticks()
            .every(aging::EVERY, aging::count)
            .name("backup:count-days")
            .when(|host| host.is_server());
    }

    async fn boot(&self, app: &Container) -> Result<()> {
        match place::sqlite_file(&db::default_connection()?) {
            Some(database) => app.resolve::<InUse>().await?.begin(&database),
            None => Ok(()),
        }
    }
}
