//! Room on the server's own disk for what people write (record 0011, "As built").
//!
//! A database that finds no room stops in the middle of what it does. SQLite undoes that and isn't damaged, but then
//! nobody can sign in either, and nothing says why. So writing stops while there is still room for everything else, and the
//! person reads what is wrong and how to make room. Pictures stop earlier ([`crate::media`]).
//!
//! Only pictures make room when they are deleted, so taking them away is always possible. Text stays in the history, also
//! after it's deleted for good, and moving it to the trash writes one version more. But whoever wrote something must be
//! able to take it down, so that may use half of what is left, and no more.
//!
//! A database that isn't on this computer has nothing to do with this disk.

use componentor_core::changeset::Operation;
use componentor_core::record::Scalar;
use componentor_core::{ChangeSet, Kind};
use laravel::db::{self, Connection, Driver};

use crate::backup::place;
use crate::media::Space;

/// What is always left for the rest of the site: a twentieth of the disk, but not less or more than this. It's less than
/// what pictures leave, so a site that is full of pictures can still be written in.
const LEFT: [u64; 2] = [50_000_000, 100_000_000];

/// How much of what is left for the rest of the site a change may use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum May {
    /// Nothing of it: what is written.
    Nothing,
    /// Half of it: what is taken down.
    Half,
    /// All of it: what makes room.
    All,
}

/// Whether there's room on the disk that the database is on.
#[derive(Debug, Default)]
pub struct Room(
    /// Instead of the real disk. Only for tests.
    Option<Space>,
);

impl Room {
    #[doc(hidden)]
    #[must_use]
    pub const fn on_a_disk_with(space: Space) -> Self {
        Self(Some(space))
    }

    /// Whether what may use so much can still be written.
    ///
    /// # Errors
    ///
    /// Fails when nobody knows which database there is.
    pub async fn is_there(&self, may: May) -> laravel::Result<bool> {
        let db = db::default_connection()?;
        let Some(Space { free, whole }) = self.space(&db) else {
            return Ok(true);
        };
        let left = match may {
            May::Nothing => left_of(whole),
            May::Half => left_of(whole) / 2,
            May::All => return Ok(true),
        };
        if free >= left || db.driver() != Driver::Sqlite {
            return Ok(free >= left);
        }
        // What was deleted leaves room inside the file, which the disk knows nothing of. It's used before the file grows.
        let inside = db
            .query("SELECT freelist_count * page_size FROM pragma_freelist_count, pragma_page_size")
            .scalar::<i64>()
            .await?;
        Ok(free.saturating_add(inside.unwrap_or(0).unsigned_abs()) >= left)
    }

    /// Whether a file of so many bytes can be beside the database for a while.
    ///
    /// # Errors
    ///
    /// Fails when nobody knows which database there is.
    pub fn has(&self, bytes: u64) -> laravel::Result<bool> {
        let space = self.space(&db::default_connection()?);
        Ok(space.is_none_or(|Space { free, whole }| free >= left_of(whole).saturating_add(bytes)))
    }

    fn space(&self, db: &Connection) -> Option<Space> {
        self.0.or_else(|| {
            let file = place::sqlite_file(db)?;
            let (free, whole) = place::space(place::folder(&file))?;
            Some(Space { free, whole })
        })
    }
}

/// What is always left of a disk of this size.
fn left_of(whole: u64) -> u64 {
    (whole / 20).clamp(LEFT[0], LEFT[1])
}

/// How much of what is left `changes` may use.
pub(super) fn may(changes: &ChangeSet) -> May {
    let trash = Scalar::Text("trash".to_owned());
    let goes = |event: &componentor_core::ChangeEvent| {
        // Saving and publishing delete rows too, such as the working copy. Those aren't on this list.
        let is_deleted = event.operation == Operation::Delete
            && matches!(
                event.kind,
                Kind::Media | Kind::Post | Kind::Term | Kind::User | Kind::UserRole
            );
        // A new row has every field.
        let is_moved = event.operation == Operation::Update && event.fields.iter().any(|field| field == "trashed_at");
        is_deleted || is_moved
    };
    let mut going = changes.events.iter().filter(|event| goes(event)).peekable();
    let is_trashed = |write: &componentor_core::changeset::Write| write.record.get("status") == Some(&trash);
    if going.peek().is_none() && !changes.writes.iter().any(is_trashed) {
        May::Nothing
    } else if going.any(|event| event.kind == Kind::Media) {
        May::All
    } else {
        May::Half
    }
}
