//! A copy of the database before it's migrated. How one is made differs, so the app that has the content does it.

use std::fmt;
use std::path::PathBuf;
use std::pin::Pin;

use laravel::Result;
use laravel::db::Connection;

use crate::release::Release;

/// What a [`KeepCopy`] gives.
pub type Working<'a, T> = Pin<Box<dyn Future<Output = Result<T>> + Send + 'a>>;

/// Makes sure that there's a copy of the database before a migration changes it.
///
/// The first two are asked while nobody else can migrate, and only when there is something to run.
pub trait KeepCopy: fmt::Debug + Send + Sync {
    /// Why a person must say that they have a copy, in words for them. `None` when [`make`](Self::make) makes one,
    /// or when nothing in the database could be lost.
    fn needs_word<'a>(&'a self, db: &'a Connection) -> Working<'a, Option<String>>;

    /// Make a copy, if this can. The database is as the release `from` left it, and nothing is changed when this
    /// fails. `say` hears where the copy is.
    fn make<'a>(
        &'a self,
        db: &'a Connection,
        from: Option<Release>,
        say: &'a mut (dyn FnMut(&str) + Send),
    ) -> Working<'a, ()>;

    /// Migrations have run, and none is left, also none of a newer program. So what was copied before isn't needed to get back from a failed one. Until this is
    /// called, the oldest copy since the last time may be the only one from before the failures.
    fn finished<'a>(&'a self, db: &'a Connection) -> Working<'a, ()> {
        let _ = db;
        Box::pin(async { Ok(()) })
    }

    /// Another program here that knows the changes of this release, which the database has and this program doesn't know.
    /// Only that one can undo them, so `migrate:back` is left to it.
    fn newer(&self, database: Release) -> Option<PathBuf> {
        let _ = database;
        None
    }
}

/// What to do about a [reason](KeepCopy::needs_word), for whoever has no terminal to answer in.
pub(crate) const HOW_TO_SAY_IT: &str = "Nothing was changed. Make a copy first. Then run this again and answer yes, or \
                                        say that the copy exists with `--copy-exists`.";
