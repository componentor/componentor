//! Ports: the only way the core reaches the outside world (Decision 11).
//!
//! Each platform (server, browser, desktop, iOS, Android) supplies one adapter per port. The core
//! depends on these traits only, never on an adapter.
//!
//! The async ports use `async fn` in traits without a `Send` bound on purpose: futures in the
//! browser (`wasm32` and `wasm64`) are not `Send`. Native adapters can still be `Send`.

use serde_json::Value as Json;

use crate::changeset::{Actor, ActorKind, ChangeEvent, ChangeSet, Revision, RevisionInfo, Saved};
use crate::files::{FileKey, FilePath};
use crate::query::{Page, Query, Row};
use crate::record::{Kind, Record};
use crate::{Id, LanguageTag, Result, Timestamp};

/// The clock.
pub trait Clock {
    /// The current time.
    fn now(&self) -> Timestamp;
}

/// A source of cryptographically secure random bytes.
pub trait Rng {
    /// Fill `buffer` with random bytes.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Port`](crate::Error::Port) when the platform's random source fails.
    fn fill_bytes(&self, buffer: &mut [u8]) -> Result<()>;
}

/// Names a cryptographic algorithm, for example `"sha-512"` or `"ed25519+ml-dsa-65"`.
///
/// Every token, signature and ciphertext records the algorithm that made it, so algorithms can be
/// rotated without breaking what already exists (Decision 51).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AlgorithmId(pub &'static str);

/// The version of a key. Keys rotate on a schedule, and old versions are kept only to verify or
/// decrypt during an overlap window (Decision 52).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KeyVersion(pub u32);

/// A key held by the platform, named and versioned. The core never sees key material.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KeyRef {
    /// What the key is for, for example `"session"` or `"marketplace-signing"`.
    pub name: String,
    /// Which version of that key.
    pub version: KeyVersion,
}

/// Cryptographic primitives.
///
/// The port is algorithm-agnostic: callers name the algorithm, and the adapter refuses any it
/// doesn't support. Natively the adapter uses an audited implementation; in the browser it uses
/// pure-Rust code (Decision 51). Operations are added here as the pieces that need them are
/// built.
pub trait Crypto {
    /// The digest of `data` under `algorithm`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Port`](crate::Error::Port) when the adapter doesn't support `algorithm`.
    fn digest(&self, algorithm: AlgorithmId, data: &[u8]) -> Result<Vec<u8>>;
}

/// File storage for media and other binary content.
///
/// Files are read and written whole. The largest is a picture of 25 MB, and only one of those is in the works at a
/// time (record 0009, Decision 15), so streams would add much and save little.
#[allow(async_fn_in_trait)] // Futures are not `Send` in the browser; see the module docs.
pub trait Files {
    /// Read the whole file at `path`, unless it has more than `most` bytes. It's then an error before the memory for
    /// it is used.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`](crate::Error::NotFound) when there is no such file, or
    /// [`Error::Port`](crate::Error::Port) when it's larger or the adapter fails.
    async fn read(&self, path: &FilePath, most: u64) -> Result<Vec<u8>>;

    /// How many bytes the file at `path` has.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`](crate::Error::NotFound) when there is no such file, or
    /// [`Error::Port`](crate::Error::Port) when the adapter fails.
    async fn size(&self, path: &FilePath) -> Result<u64>;

    /// Write `contents` to `path`, replacing any existing file.
    ///
    /// It's all or nothing: until it's done, and also when it fails or the program stops in the middle, whoever
    /// reads gets what was there before.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Port`](crate::Error::Port) when the adapter fails, such as when the disk is full.
    async fn write(&self, path: &FilePath, contents: Vec<u8>) -> Result<()>;

    /// Delete the file at `path`. Deleting a file that doesn't exist succeeds.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Port`](crate::Error::Port) when the adapter fails.
    async fn delete(&self, path: &FilePath) -> Result<()>;

    /// Delete everything that is stored under `key`, also a file that was only half written when the program
    /// stopped. When there is nothing, it succeeds.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Port`](crate::Error::Port) when the adapter fails. Some of it can be gone then, and trying
    /// again deletes the rest.
    async fn delete_all(&self, key: &FileKey) -> Result<()>;
}

/// An outgoing HTTP request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequest {
    /// The method, for example `"GET"`.
    pub method: String,
    /// The absolute URL.
    pub url: String,
    /// Header names and values, in order.
    pub headers: Vec<(String, String)>,
    /// The request body.
    pub body: Vec<u8>,
}

/// The response to an [`HttpRequest`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    /// The status code.
    pub status: u16,
    /// Header names and values, in order.
    pub headers: Vec<(String, String)>,
    /// The response body.
    pub body: Vec<u8>,
}

/// Outgoing HTTP.
#[allow(async_fn_in_trait)] // Futures are not `Send` in the browser; see the module docs.
pub trait Http {
    /// Send `request` and return the response. A non-2xx status is a response, not an error.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Port`](crate::Error::Port) when the request can't be completed.
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse>;
}

/// A position in a database's change log. Positions are local to one database; they are never
/// identities (record 0002, decision 2).
///
/// Adapters must make positions visible in order: once a reader has seen position N, no change
/// may later appear at or before N. That is what makes "everything after N" a complete catch-up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Seq(pub i64);

impl Seq {
    /// Before the first change.
    pub const START: Self = Self(0);
}

/// A change event as stored, with its position in the log.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredChange {
    /// Its position.
    pub seq: Seq,
    /// The event.
    pub event: ChangeEvent,
    /// The action that its sitting began with. Its own, unless it took the place of [an earlier one](ChangeSet::superseded).
    pub sitting: Id,
}

/// Which changes to read from the log.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ChangeQuery {
    /// Only changes by exactly this actor.
    pub actor: Option<Actor>,
    /// Only changes of this action.
    pub operation_id: Option<Id>,
    /// Only changes by this user: their own, and what others such as AI tools did for them.
    pub user: Option<Id>,
    /// Only changes by this kind of actor.
    pub actor_kind: Option<ActorKind>,
    /// Only changes to these rows.
    pub entities: Option<Vec<Id>>,
    /// Only changes that say what was done, and not those that followed from them.
    pub named: bool,
    /// Only changes that none has [taken the place of](ChangeSet::superseded). So of a sitting only the last one, as in the
    /// history.
    pub standing: bool,
    /// Only changes made after this moment.
    pub since: Option<Timestamp>,
    /// Only changes after this position.
    pub after: Option<Seq>,
    /// Only changes before this position.
    pub before: Option<Seq>,
    /// Newest first, instead of oldest first.
    pub newest_first: bool,
    /// The most changes to return.
    pub limit: u32,
}

/// A place that an entry has left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceLeft {
    /// The entry.
    pub entry: Id,
    /// The page that it was under.
    pub parent: Option<Id>,
    /// The last part of its address there.
    pub slug: String,
    /// Whether that address is or was another entry's since. Then it only says which pages were under this one.
    pub taken: bool,
}

/// Which files that nobody uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unused<'a> {
    /// Those that should have been taken before now.
    Before(Timestamp),
    /// These, if nobody has taken them. For whoever knows that nobody will.
    Key(&'a FileKey),
}

/// What [`Storage::apply`] wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    /// The log position of each change event, in the changeset's order.
    pub seqs: Vec<Seq>,
}

/// An entry without what is in it, and its working copy.
#[derive(Debug, Clone, PartialEq)]
pub struct Outline {
    /// The columns of the entry, without its fields and with when it changed last.
    pub entry: Row,
    /// Its working copy.
    pub copy: Option<CopyOutline>,
}

/// A working copy without what is in it.
#[derive(Debug, Clone, PartialEq)]
pub struct CopyOutline {
    /// Its title.
    pub title: String,
    /// Its slug.
    pub slug: String,
    /// When it changed last.
    pub updated_at: Timestamp,
    /// The [snapshot](Record::to_snapshot) of the entry that it was made from, when the entry has changed since and that version is
    /// kept.
    pub base: Option<Json>,
}

/// The database, in the core's own terms: records, queries and changesets, never SQL (record
/// 0002, decision 10).
///
/// One adapter per database layer implements it, and the storage conformance suite is the proof
/// that an adapter is correct. Futures carry no `Send` bound (see the module docs): whether they
/// are `Send` is decided by the concrete adapter.
#[allow(async_fn_in_trait)] // Futures are not `Send` in the browser; see the module docs.
pub trait Storage {
    /// The record of `kind` with `id`, or `None` when there is none.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Port`](crate::Error::Port) when the database fails.
    async fn load(&self, kind: Kind, id: Id) -> Result<Option<Record>>;

    /// One page of the records `query` matches.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`](crate::Error::Invalid) when the query doesn't
    /// [validate](Query::validate), or [`Error::Port`](crate::Error::Port) when the database fails.
    async fn query(&self, query: &Query) -> Result<Page>;

    /// Only these columns of the records on the page that `query` matches, in order. The database reads nothing
    /// else, so this is how to list entries without their content, which can be a megabyte each.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`](crate::Error::Invalid) when the query doesn't
    /// [validate](Query::validate) or the kind has [no such column](Query::columns), or
    /// [`Error::Port`](crate::Error::Port) when the database fails.
    async fn rows(&self, query: &Query, columns: &[&str]) -> Result<Vec<Row>>;

    /// The `most` entries of each type that changed last, of those that `query` matches, which is for entries. They come
    /// without what is in them and in no order, and it's one question however many types there are. The order, the start and the
    /// limit of `query` don't matter.
    ///
    /// An entry changed when its working copy did too, if that was later. With `copies_by`, only those of entries by this author
    /// count, for somebody who can't see the others.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`](crate::Error::Invalid) when the query doesn't
    /// [validate](Query::validate), or [`Error::Port`](crate::Error::Port) when the database fails.
    async fn newest_of_each(&self, query: &Query, most: u32, copies_by: Option<Id>) -> Result<Vec<Outline>>;

    /// Write `changes` in one transaction: every row, revision and change event, or none of them. The
    /// revisions they supersede are deleted in it, and the log says which of its changes those were.
    ///
    /// Its [guards](crate::Guard) are checked after the writes, and no other changeset may be written
    /// between that check and the end of the transaction.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Conflict`](crate::Error::Conflict) when a row isn't at the version its
    /// write expects or an insert's id is taken, and
    /// [`Error::Duplicate`](crate::Error::Duplicate) when another row has one of its unique values.
    /// A guard that doesn't hold returns its own error.
    /// Returns [`Error::Conflict`](crate::Error::Conflict) too when its [window](Saved) has saved this or something later.
    /// Returns [`Error::NoRoom`](crate::Error::NoRoom) when the pictures would take more bytes than it lets them,
    /// and [`Error::NotFound`](crate::Error::NotFound) when it takes files that aren't set aside any more.
    /// Returns [`Error::Port`](crate::Error::Port) when the database fails. Nothing is written in
    /// any of these cases.
    async fn apply(&self, changes: &ChangeSet) -> Result<Applied>;

    /// The last save of a window, or `None` when it has saved nothing.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Port`](crate::Error::Port) when the database fails.
    async fn last_save(&self, window: Id) -> Result<Option<Saved>>;

    /// The places that entries of this type and language have left with one of these last parts, newest first, and at most
    /// [`MAX_LIMIT`](crate::query::MAX_LIMIT) of them.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Port`](crate::Error::Port) when the database fails.
    async fn places_left(&self, post_type: &str, language: &LanguageTag, slugs: &[String]) -> Result<Vec<PlaceLeft>>;

    /// The [translation groups](crate::content::Post::translation_group) of every `size`-th published entry, starting with the
    /// first, when they are in the order of their groups. So each part from one of them to the next has about `size` entries,
    /// and every language version of what is in it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Port`](crate::Error::Port) when the database fails.
    async fn published_parts(&self, size: u32) -> Result<Vec<Id>>;

    /// Up to `limit` change events after `after`, in log order.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Port`](crate::Error::Port) when the database fails.
    async fn changes_after(&self, after: Seq, limit: u32) -> Result<Vec<StoredChange>>;

    /// Every revision of the record of `kind` with `id`, oldest first.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Port`](crate::Error::Port) when the database fails.
    async fn revisions(&self, kind: Kind, id: Id) -> Result<Vec<Revision>>;

    /// The same without the snapshots, which can be large.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Port`](crate::Error::Port) when the database fails.
    async fn history(&self, kind: Kind, id: Id) -> Result<Vec<RevisionInfo>>;

    /// One revision of the record of `kind` with `id`, or `None` when it isn't kept.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Port`](crate::Error::Port) when the database fails.
    async fn revision(&self, kind: Kind, id: Id, number: u64) -> Result<Option<Revision>>;

    /// The revisions of the record of `kind` with `id` that have one of these `numbers`, oldest first, in one
    /// query. Those that aren't kept are left out.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Port`](crate::Error::Port) when the database fails.
    async fn revisions_numbered(&self, kind: Kind, id: Id, numbers: &[u64]) -> Result<Vec<Revision>>;

    /// The change events that `query` matches, in log order or the reverse.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Port`](crate::Error::Port) when the database fails.
    async fn changes(&self, query: &ChangeQuery) -> Result<Vec<StoredChange>>;

    /// Remember that files are about to be written under `key`, before the first one is. Every key is in the
    /// database from then on: here until a changeset [takes](ChangeSet::takes) it, and in the row that uses it
    /// after that. So files that nobody uses are always found, wherever the program stopped.
    ///
    /// Nobody took it `until` then? Then the files can go.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Port`](crate::Error::Port) when the database fails, or the key is known already.
    async fn set_aside(&self, key: &FileKey, until: Timestamp) -> Result<()>;

    /// Up to `limit` keys whose files must be deleted: nobody has taken them, and nobody can any more. The ones that
    /// were given out before and aren't [forgotten](Self::forget_files) come again, because whoever got them may
    /// have stopped halfway.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Port`](crate::Error::Port) when the database fails.
    async fn unused_files(&self, which: Unused<'_>, limit: u32) -> Result<Vec<FileKey>>;

    /// The files of `key`, which came from [`unused_files`](Self::unused_files), are deleted.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Port`](crate::Error::Port) when the database fails.
    async fn forget_files(&self, key: &FileKey) -> Result<()>;

    /// How many records meet the conditions of `query`. Its order, its start and its limit don't matter.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`](crate::Error::Invalid) when the query is wrong, and
    /// [`Error::Port`](crate::Error::Port) when the database fails.
    async fn count(&self, query: &Query) -> Result<u64>;

    /// How many bytes all pictures take: with their copies, their earlier files and those in the trash.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Port`](crate::Error::Port) when the database fails.
    async fn space_used(&self) -> Result<u64>;
}

#[cfg(test)]
mod tests {
    use super::Clock;
    use crate::Timestamp;

    struct FixedClock(Timestamp);

    impl Clock for FixedClock {
        fn now(&self) -> Timestamp {
            self.0
        }
    }

    #[test]
    fn a_clock_adapter_supplies_the_time() {
        let clock = FixedClock(Timestamp::from_unix_millis(1_766_275_200_000));

        assert_eq!(clock.now().unix_millis(), 1_766_275_200_000);
    }
}
