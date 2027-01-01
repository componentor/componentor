//! The site's storage, where what each person writes is counted.

use componentor_core::files::FileKey;
use componentor_core::ports::{Applied, ChangeQuery, Outline, PlaceLeft, Seq, Storage, StoredChange, Unused};
use componentor_core::{
    Actor, ActorKind, ChangeSet, Error, Id, Kind, LanguageTag, Page, Query, Record, Result, Revision, RevisionInfo,
    Row, Saved, Timestamp,
};
use componentor_store_laravel::LaravelStore;
use laravel::str::Uuid;

use super::amounts::{self, Amount};
use super::{Room, TOOL_WRITTEN, WRITTEN, room};
use crate::changes::uuid;

/// The size of a change besides what it says: its rows in the log.
const AROUND: u64 = 1_024;
/// What takes the place of the last save is written too, but makes nothing larger. So it counts for this part of it.
const REPLACED: u64 = 10;

/// Storage for what people and their AI tools do. A write that would be more than they may is refused before anything
/// is written.
#[derive(Debug, Clone, Default)]
pub struct Counted(LaravelStore);

impl Counted {
    #[must_use]
    pub const fn new() -> Self {
        Self(LaravelStore::new())
    }
}

/// How many bytes a changeset adds to the history. Each version of an entry is kept whole.
fn size(changes: &ChangeSet) -> u64 {
    let sizes = changes.revisions.iter().map(|revision| {
        let size = revision.snapshot.to_string().len() as u64;
        let is_replacing = |(kind, id, _): &(Kind, Id, u64)| (*kind, *id) == (revision.kind, revision.entity_id);
        if changes.superseded.iter().any(is_replacing) {
            size / REPLACED
        } else {
            size + AROUND
        }
    });
    sizes.sum()
}

/// Who it counts for, and up to which limit. Nobody, for what the site does itself.
fn limit(actor: &Actor) -> Option<(Amount, Uuid)> {
    let own = || actor.id.as_ref().and_then(|id| id.parse().ok());
    match (actor.kind, actor.acts_for) {
        (_, Some(person)) => Some((TOOL_WRITTEN, uuid(person))),
        (ActorKind::User, None) => Some((WRITTEN, uuid(own()?))),
        _ => None,
    }
}

fn failed(error: laravel::Error) -> Error {
    Error::Port {
        port: "storage",
        message: format!("{error:#}"),
    }
}

/// Write it, together with what plugins keep about the same entries.
async fn apply(store: &LaravelStore, changes: &ChangeSet) -> Result<Applied> {
    #[cfg(unix)]
    if !changes.beside.is_empty() {
        let others = || crate::plugins::types::write(&changes.beside);
        return store.apply_beside(changes, others).await;
    }
    store.apply(changes).await
}

impl Storage for Counted {
    async fn apply(&self, changes: &ChangeSet) -> Result<Applied> {
        let who = changes.events.first().and_then(|event| limit(&event.actor));
        let Some((amount, person)) = who else {
            return apply(&self.0, changes).await;
        };
        let room = laravel::resolve::<Room>().await.map_err(failed)?;
        if !room.is_there(room::may(changes)).await.map_err(failed)? {
            return Err(Error::DiskFull);
        }
        let spent = match amounts::spend(amount, person, size(changes)).await.map_err(failed)? {
            Ok(spent) => spent,
            Err(too_many) => {
                return Err(Error::TooMuch {
                    wait: too_many.wait.as_secs(),
                });
            }
        };
        let result = apply(&self.0, changes).await;
        if result.is_err() {
            spent.take_back().await.map_err(failed)?;
        }
        result
    }

    async fn load(&self, kind: Kind, id: Id) -> Result<Option<Record>> {
        self.0.load(kind, id).await
    }

    async fn query(&self, query: &Query) -> Result<Page> {
        self.0.query(query).await
    }

    async fn rows(&self, query: &Query, columns: &[&str]) -> Result<Vec<Row>> {
        self.0.rows(query, columns).await
    }

    async fn newest_of_each(&self, query: &Query, most: u32, copies_by: Option<Id>) -> Result<Vec<Outline>> {
        self.0.newest_of_each(query, most, copies_by).await
    }

    async fn last_save(&self, window: Id) -> Result<Option<Saved>> {
        self.0.last_save(window).await
    }

    async fn places_left(&self, post_type: &str, language: &LanguageTag, slugs: &[String]) -> Result<Vec<PlaceLeft>> {
        self.0.places_left(post_type, language, slugs).await
    }

    async fn published_parts(&self, size: u32) -> Result<Vec<Id>> {
        self.0.published_parts(size).await
    }

    async fn changes_after(&self, after: Seq, limit: u32) -> Result<Vec<StoredChange>> {
        self.0.changes_after(after, limit).await
    }

    async fn revisions(&self, kind: Kind, id: Id) -> Result<Vec<Revision>> {
        self.0.revisions(kind, id).await
    }

    async fn history(&self, kind: Kind, id: Id) -> Result<Vec<RevisionInfo>> {
        self.0.history(kind, id).await
    }

    async fn revision(&self, kind: Kind, id: Id, number: u64) -> Result<Option<Revision>> {
        self.0.revision(kind, id, number).await
    }

    async fn revisions_numbered(&self, kind: Kind, id: Id, numbers: &[u64]) -> Result<Vec<Revision>> {
        self.0.revisions_numbered(kind, id, numbers).await
    }

    async fn changes(&self, query: &ChangeQuery) -> Result<Vec<StoredChange>> {
        self.0.changes(query).await
    }

    async fn set_aside(&self, key: &FileKey, until: Timestamp) -> Result<()> {
        self.0.set_aside(key, until).await
    }

    async fn unused_files(&self, which: Unused<'_>, limit: u32) -> Result<Vec<FileKey>> {
        self.0.unused_files(which, limit).await
    }

    async fn forget_files(&self, key: &FileKey) -> Result<()> {
        self.0.forget_files(key).await
    }

    async fn count(&self, query: &Query) -> Result<u64> {
        self.0.count(query).await
    }

    async fn space_used(&self) -> Result<u64> {
        self.0.space_used().await
    }
}
