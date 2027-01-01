//! Changesets: everything one action changes, applied in one transaction (record 0002,
//! decisions 10–12).
//!
//! The admin, the API, MCP, sync, import and plugins all write through a [`ChangeSet`]. It holds
//! the rows to write, the revision each write produces and the change event each write
//! publishes, so an adapter only has to persist them together. Revisions and events can't be
//! skipped, because the only way to build a changeset is [`ChangeSetBuilder`], which makes them.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::str::FromStr;

use serde_json::Value as Json;

use crate::files::FileKey;
use crate::ports::{Clock, Rng};
use crate::query::{Comparison, Filter, Query, Target};
use crate::record::{Kind, Record, Scalar};
use crate::{Error, Hlc, Id, LanguageTag, Result, Timestamp};

/// The status of what is in the trash.
const TRASH: &str = "trash";

/// What a write does to a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Operation {
    /// The row is new.
    Insert,
    /// The row changes.
    Update,
    /// The row is deleted. The change log keeps a tombstone.
    Delete,
}

impl Operation {
    /// The name stored in revisions and the change log.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Insert => "insert",
            Self::Update => "update",
            Self::Delete => "delete",
        }
    }
}

impl fmt::Display for Operation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Operation {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        [Self::Insert, Self::Update, Self::Delete]
            .into_iter()
            .find(|operation| operation.as_str() == text)
            .ok_or_else(|| Error::Invalid(format!("`{text}` is not an operation")))
    }
}

/// Who made a change (decision 11).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ActorKind {
    /// A signed-in user.
    User,
    /// An AI client connected over MCP.
    McpClient,
    /// A plugin.
    Plugin,
    /// An import from another system.
    Import,
    /// A change received from another replica.
    Sync,
    /// The system itself, such as a migration or a scheduled task.
    System,
}

impl ActorKind {
    /// The name stored in revisions and the change log.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::McpClient => "mcp_client",
            Self::Plugin => "plugin",
            Self::Import => "import",
            Self::Sync => "sync",
            Self::System => "system",
        }
    }
}

impl FromStr for ActorKind {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        [
            Self::User,
            Self::McpClient,
            Self::Plugin,
            Self::Import,
            Self::Sync,
            Self::System,
        ]
        .into_iter()
        .find(|kind| kind.as_str() == text)
        .ok_or_else(|| Error::Invalid(format!("`{text}` is not an actor kind")))
    }
}

/// Who made a change: a kind, and which one of that kind when there is more than one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Actor {
    /// The kind of actor.
    pub kind: ActorKind,
    /// Which one, such as a user id or a plugin slug.
    pub id: Option<String>,
    /// The person an AI tool acts for (record 0006, decision 12).
    pub acts_for: Option<Id>,
    /// What the change was made through, as people know it: `dashboard`, `Claude`, or the name of a program
    /// that uses the API.
    pub tool: Option<String>,
}

impl Actor {
    /// The system itself.
    #[must_use]
    pub const fn system() -> Self {
        Self {
            kind: ActorKind::System,
            id: None,
            acts_for: None,
            tool: None,
        }
    }

    /// A signed-in user.
    #[must_use]
    pub fn user(id: Id) -> Self {
        Self {
            kind: ActorKind::User,
            id: Some(id.to_string()),
            acts_for: None,
            tool: None,
        }
    }

    /// The plugin with this slug, by itself.
    #[must_use]
    pub fn plugin(slug: &str) -> Self {
        Self {
            kind: ActorKind::Plugin,
            id: Some(slug.to_owned()),
            acts_for: None,
            tool: None,
        }
    }

    /// The plugin with this slug, which a person uses.
    #[must_use]
    pub fn plugin_for(slug: &str, person: Id) -> Self {
        Self {
            acts_for: Some(person),
            ..Self::plugin(slug)
        }
    }

    /// The AI tool `connection`, which acts for a person.
    #[must_use]
    pub fn ai(connection: &str, acts_for: Id) -> Self {
        Self {
            kind: ActorKind::McpClient,
            id: Some(connection.to_owned()),
            acts_for: Some(acts_for),
            tool: None,
        }
    }

    /// The same, through `tool`.
    #[must_use]
    pub fn through(mut self, tool: &str) -> Self {
        self.tool = Some(tool.to_owned());
        self
    }
}

/// One row written by a changeset.
#[derive(Debug, Clone, PartialEq)]
pub struct Write {
    /// What the write does.
    pub operation: Operation,
    /// The row as it is after the write. For a delete, the row as it was.
    pub record: Record,
    /// The version the writer read. `None` for an insert. The write fails with
    /// [`Error::Conflict`] if the stored row isn't at this version.
    pub expected_version: Option<u64>,
}

/// Something that must be true when a changeset is written, besides the versions of its own rows: the
/// rows that `query` finds must be exactly `rows`.
///
/// The storage checks it after the writes, when no other changeset can get in between. So a rule about
/// several rows holds even when two people save at once.
#[derive(Debug, Clone, PartialEq)]
pub struct Guard {
    /// Finds the rows, in id order.
    pub query: Query,
    /// What it must find, smallest id first, and the version when that matters too.
    pub rows: Vec<(Id, Option<u64>)>,
    /// The error when it finds something else.
    pub refused: Error,
}

impl Guard {
    /// The rows of `query` must be exactly `ids`, or the changeset fails with `refused`.
    #[must_use]
    pub fn new(query: Query, ids: Vec<Id>, refused: Error) -> Self {
        Self::rows(query, ids.into_iter().map(|id| (id, None)).collect(), refused)
    }

    /// The rows of `query` must be exactly `records`, as they were read, or the changeset fails with
    /// `refused`.
    #[must_use]
    pub fn still(query: Query, records: &[Record], refused: Error) -> Self {
        let rows = records.iter().map(|record| (record.id, Some(record.version)));
        Self::rows(query, rows.collect(), refused)
    }

    fn rows(query: Query, mut rows: Vec<(Id, Option<u64>)>, refused: Error) -> Self {
        rows.sort_unstable();
        // One row too many is enough to know. More rows than a page holds fails validation.
        let limit = u32::try_from(rows.len().max(1)).unwrap_or(u32::MAX);
        Self {
            query: query.limit(limit),
            rows,
            refused,
        }
    }

    /// The row of `kind` with `id` must exist after the writes, whatever its version.
    #[must_use]
    pub fn exists(kind: Kind, id: Id) -> Self {
        let query = Query::new(kind).column_eq("id", Scalar::Id(id));
        Self::new(query, vec![id], conflict(kind, id))
    }

    /// `record`, which the changeset doesn't write, must still be as it was read.
    #[must_use]
    pub fn unchanged(record: &Record) -> Self {
        let query = Query::new(record.kind).column_eq("id", Scalar::Id(record.id));
        let refused = conflict(record.kind, record.id);
        Self::still(query, std::slice::from_ref(record), refused)
    }

    /// No other row may have the slug of `record` in the same place. `None` when it takes no slug.
    fn slug(record: &Record) -> Option<Self> {
        if !takes_its_slug(record) {
            return None;
        }
        let query = same_place(record)?.column_eq("slug", record.get("slug")?.clone());
        let refused = Error::Duplicate {
            kind: record.kind.as_str(),
            id: record.id.to_string(),
        };
        Some(Self::new(query, vec![record.id], refused))
    }
}

/// Whether nobody else can have the slug of `record`: it has one, and it isn't in the trash.
pub(crate) fn takes_its_slug(record: &Record) -> bool {
    let is = |column: &str, text: &str| matches!(record.get(column), Some(Scalar::Text(value)) if value == text);
    record.kind.slug_scope().is_some() && !is("slug", "") && !is("status", TRASH)
}

/// Finds the rows that compete with `record` for a slug, and `record` itself: the ones in the same type,
/// parent and language that aren't in the trash.
pub(crate) fn same_place(record: &Record) -> Option<Query> {
    let mut query = Query::new(record.kind);
    for column in record.kind.slug_scope()? {
        query = match record.get(column)? {
            Scalar::Null => query.filter(Filter::IsNull(Target::Column((*column).to_owned()))),
            value => query.column_eq(column, value.clone()),
        };
    }
    if record.kind.column("status").is_some() {
        query = query.filter(Filter::Compare {
            target: Target::Column("status".into()),
            comparison: Comparison::Ne,
            value: Scalar::Text(TRASH.into()),
        });
    }
    Some(query)
}

/// The row of `kind` with `id` isn't as it was read.
#[must_use]
pub fn conflict(kind: Kind, id: Id) -> Error {
    Error::Conflict {
        kind: kind.as_str(),
        id: id.to_string(),
    }
}

/// A full snapshot of a row after a write (decision 11).
#[derive(Debug, Clone, PartialEq)]
pub struct Revision {
    /// The revision's own id.
    pub id: Id,
    /// The kind of the row.
    pub kind: Kind,
    /// The row's id.
    pub entity_id: Id,
    /// The row's version after the write. A delete gets the next number after the last version.
    pub number: u64,
    /// What the write did.
    pub operation: Operation,
    /// The row, from [`Record::to_snapshot`]. For a delete, the row as it was.
    pub snapshot: Json,
    /// Who made the change.
    pub actor: Actor,
    /// What they did, such as `publish`, for the entry they did it to. `None` for what followed from it, such
    /// as a shared field in another language.
    pub action: Option<String>,
    /// The action this was part of.
    pub operation_id: Id,
    /// The clock of the change.
    pub hlc: Hlc,
    /// When the change was made.
    pub created_at: Timestamp,
}

/// A [`Revision`] without its snapshot, for lists.
#[derive(Debug, Clone, PartialEq)]
pub struct RevisionInfo {
    /// The kind of the row.
    pub kind: Kind,
    /// The row's version after the write.
    pub number: u64,
    /// What the write did.
    pub operation: Operation,
    /// Who made the change.
    pub actor: Actor,
    /// What they did, as in [`Revision::action`].
    pub action: Option<String>,
    /// The action this was part of.
    pub operation_id: Id,
    /// The clock of the change.
    pub hlc: Hlc,
    /// When the change was made.
    pub created_at: Timestamp,
}

/// One entry of the change log (decision 12).
#[derive(Debug, Clone, PartialEq)]
pub struct ChangeEvent {
    /// The event's own id.
    pub id: Id,
    /// The clock of the change.
    pub hlc: Hlc,
    /// The kind of the row.
    pub kind: Kind,
    /// The row's id.
    pub entity_id: Id,
    /// What the write did.
    pub operation: Operation,
    /// The columns and `fields.<name>` keys that changed. Every one, for an insert or delete.
    pub fields: Vec<String>,
    /// The revision this change produced.
    pub revision: u64,
    /// Who made the change.
    pub actor: Actor,
    /// What they did, as in [`Revision::action`].
    pub action: Option<String>,
    /// Where the change was made, such as `server` or a device's name.
    pub origin: String,
    /// The action this was part of.
    pub operation_id: Id,
    /// When the change was made.
    pub created_at: Timestamp,
}

/// Everything one action changes. Build one with [`ChangeSet::builder`].
#[derive(Debug, Clone, PartialEq)]
pub struct ChangeSet {
    /// The action's id, shared by all its revisions and events.
    pub operation_id: Id,
    /// The rows to write, in order.
    pub writes: Vec<Write>,
    /// One revision per write, in the same order.
    pub revisions: Vec<Revision>,
    /// One change event per write, in the same order.
    pub events: Vec<ChangeEvent>,
    /// What else must be true when it is written.
    pub guards: Vec<Guard>,
    /// Revisions that these ones take the place of, by row and number. They are deleted. Their changes stay in the log,
    /// marked, and the new change of the row carries on their sitting.
    pub superseded: Vec<(Kind, Id, u64)>,
    /// The files that it starts to use. Each must be [set aside](crate::ports::Storage::set_aside) until then, or
    /// nothing is written.
    pub takes: Vec<FileKey>,
    /// The files that nothing uses after it. They are set aside, to be deleted at once.
    pub leaves: Vec<FileKey>,
    /// The most bytes that all pictures may take together after it. `None` when it doesn't matter.
    pub room: Option<u64>,
    /// Which save of which window it is, when it's one.
    pub saved: Option<Saved>,
    /// The entries that visitors find somewhere else after it.
    pub moves: Vec<Move>,
    /// What others keep about the same entries. It's written in the same transaction, or nothing is.
    pub beside: Vec<Beside>,
    /// When it was made.
    pub at: Timestamp,
}

/// What somebody else than the core keeps about an entry, such as a plugin the price of a product (record 0019). The core
/// knows nothing more about it. A storage that can't write it refuses the whole changeset.
#[derive(Debug, Clone, PartialEq)]
pub struct Beside {
    /// Whose it is, such as the slug of a plugin.
    pub of: String,
    /// What to write, as they said it.
    pub changes: Json,
}

/// A place on the site: under what, and what it's called there. The address of an entry is made of its own place and those
/// of the pages above it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// The name of the entry's type.
    pub post_type: String,
    /// The language it's written in.
    pub language: LanguageTag,
    /// The page above it.
    pub parent: Option<Id>,
    /// The last part of its address.
    pub slug: String,
}

/// A published entry changes places. It's written in the same transaction as the change, so that its old address leads to it
/// from the moment that it has a new one (record 0016).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Move {
    /// The entry.
    pub entry: Id,
    /// Where it was, if it leaves that.
    pub leaves: Option<Left>,
    /// Where visitors find it from now on. What was there before leads nowhere any more: the address is its own now.
    pub takes: Option<Place>,
}

/// The place that an entry leaves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Left {
    /// The id of the line that remembers it.
    pub id: Id,
    /// The place.
    pub place: Place,
    /// How sure it is that the address was its own.
    pub was: Holder,
}

/// Whether an entry had an address to itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holder {
    /// Visitors could see it there until now.
    Public,
    /// It was published before, and nobody else could be there meanwhile. Whether visitors ever saw it there isn't known.
    Hidden,
    /// It comes out of the trash, and somebody else may have taken its address.
    Trashed,
}

/// The last save of a window that somebody writes in, with what came of it. It's written in the same transaction as the
/// change, so whoever lost the answer can ask again, and the save is never done twice (record 0005).
#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    /// The window.
    pub window: Id,
    /// Which of its saves it was. Only one with a higher number is written.
    pub number: u64,
    /// The entry that it saves.
    pub entry: Id,
    /// Who works in it.
    pub person: Id,
    /// What it was answered.
    pub answer: Json,
}

impl ChangeSet {
    /// Start a changeset made by `actor` at `origin`, stamped with the clock value `hlc`.
    ///
    /// # Errors
    ///
    /// Returns an error when the random source fails while making the operation's id.
    pub fn builder<'a, C: Clock, R: Rng>(
        clock: &'a C,
        rng: &'a R,
        hlc: Hlc,
        actor: Actor,
        origin: impl Into<String>,
    ) -> Result<ChangeSetBuilder<'a, C, R>> {
        Ok(ChangeSetBuilder {
            clock,
            rng,
            now: clock.now(),
            hlc,
            actor,
            origin: origin.into(),
            changes: Self {
                operation_id: Id::generate(clock, rng)?,
                writes: Vec::new(),
                revisions: Vec::new(),
                events: Vec::new(),
                guards: Vec::new(),
                superseded: Vec::new(),
                takes: Vec::new(),
                leaves: Vec::new(),
                room: None,
                saved: None,
                moves: Vec::new(),
                beside: Vec::new(),
                at: clock.now(),
            },
            actions: BTreeMap::new(),
            checked: BTreeSet::new(),
            checks_fields: true,
        })
    }

    /// Whether the changeset writes nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.writes.is_empty() && self.saved.is_none()
    }
}

/// Builds a [`ChangeSet`], setting versions, times and clocks, and making the revision and
/// change event for every write.
#[derive(Debug)]
pub struct ChangeSetBuilder<'a, C, R> {
    clock: &'a C,
    rng: &'a R,
    now: Timestamp,
    hlc: Hlc,
    actor: Actor,
    origin: String,
    changes: ChangeSet,
    /// What is done to which entry.
    actions: BTreeMap<Id, String>,
    /// The rows whose field values were checked against their definitions.
    checked: BTreeSet<(Kind, Id)>,
    checks_fields: bool,
}

impl<C: Clock, R: Rng> ChangeSetBuilder<'_, C, R> {
    /// Insert `record` as a new row at version 1. Every column and field gets this changeset's
    /// clock.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when the record isn't valid for its kind.
    pub fn insert(&mut self, record: Record) -> Result<&mut Self> {
        self.insert_after(record, 0)
    }

    /// Insert `record` as a new row whose id was used before, up to the revision `last`. Its versions go on
    /// from there, so that the row keeps one history.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when the record isn't valid for its kind.
    pub fn insert_after(&mut self, mut record: Record, last: u64) -> Result<&mut Self> {
        record.validate()?;
        record.version = last + 1;
        record.created_at = self.now;
        record.updated_at = self.now;
        let names = record.clock_names();
        record.clocks = names.iter().map(|name| (name.clone(), self.hlc)).collect();
        self.push(Operation::Insert, record, None, names)
    }

    /// Replace `before`, the row as read, with `after`. Only the columns and fields that differ
    /// get this changeset's clock. Writes nothing when nothing differs.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when `after` isn't valid, or isn't the same row as `before`.
    pub fn update(&mut self, before: &Record, mut after: Record) -> Result<&mut Self> {
        after.validate()?;
        if (after.kind, after.id) != (before.kind, before.id) {
            return Err(Error::Invalid("an update must keep the row's kind and id".into()));
        }
        let changed = before.changed_names(&after);
        if changed.is_empty() {
            return Ok(self);
        }
        after.version = before.version + 1;
        after.created_at = before.created_at;
        after.updated_at = self.now;
        let names = after.clock_names();
        after.clocks = before.clocks.clone();
        // A removed field no longer needs a clock; its removal is in the revision and the event.
        after.clocks.retain(|name, _| names.contains(name));
        for name in changed.iter().filter(|name| names.contains(name)) {
            after.clocks.insert(name.clone(), self.hlc);
        }
        self.push(Operation::Update, after, Some(before.version), changed)
    }

    /// Delete `before`, the row as read.
    ///
    /// # Errors
    ///
    /// Never fails today; the signature matches the other writes.
    pub fn delete(&mut self, before: &Record) -> Result<&mut Self> {
        let names = before.clock_names();
        self.push(Operation::Delete, before.clone(), Some(before.version), names)
    }

    /// Say what is being done to the entry `id`. The revisions and events of its rows carry it.
    pub fn does(&mut self, id: Id, action: &str) {
        self.actions.insert(id, action.to_owned());
    }

    /// Let this changeset's revision of a row take the place of an older one, which is deleted.
    pub fn supersede(&mut self, kind: Kind, id: Id, number: u64) {
        self.changes.superseded.push((kind, id, number));
    }

    /// Start to use the files of `key`, which must be set aside until now, if all pictures together take at most
    /// `room` bytes then.
    pub fn take(&mut self, key: FileKey, room: Option<u64>) {
        self.changes.takes.push(key);
        self.changes.room = room;
    }

    /// Nothing uses the files of `key` after this.
    pub fn leave(&mut self, key: FileKey) {
        self.changes.leaves.push(key);
    }

    /// Remember which save this is.
    pub fn save(&mut self, saved: Saved) {
        self.changes.saved = Some(saved);
    }

    /// Write this too, for somebody else.
    pub fn beside(&mut self, beside: Beside) {
        self.changes.beside.push(beside);
    }

    /// Say that an entry changes places.
    pub(crate) fn moves(&mut self, moved: Move) {
        self.changes.moves.push(moved);
    }

    /// Take field values as they are. Otherwise a write that changes them is refused, unless it comes
    /// from the operations in [`content`](crate::content), which check them against their definitions and
    /// keep the index of relations.
    ///
    /// Only for tests of a storage adapter, which is about any values at all.
    #[must_use]
    pub const fn without_field_checks(mut self) -> Self {
        self.checks_fields = false;
        self
    }

    /// The field values of this row fit their definitions, and its relations are in the changeset.
    pub(crate) fn fields_are_checked(&mut self, kind: Kind, id: Id) {
        self.checked.insert((kind, id));
    }

    /// Write the changeset only if `guard` holds.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when the guard's query isn't valid.
    pub fn require(&mut self, guard: Guard) -> Result<&mut Self> {
        guard.query.validate()?;
        if !self.changes.guards.contains(&guard) {
            self.changes.guards.push(guard);
        }
        Ok(self)
    }

    /// An id for a new row.
    ///
    /// # Errors
    ///
    /// Returns an error when the random source fails.
    pub fn new_id(&self) -> Result<Id> {
        Id::generate(self.clock, self.rng)
    }

    /// What it writes so far.
    pub(crate) const fn operation_id(&self) -> Id {
        self.changes.operation_id
    }

    /// What it writes so far.
    pub(crate) fn writes(&self) -> &[Write] {
        &self.changes.writes
    }

    /// Who makes the change.
    #[must_use]
    pub const fn actor(&self) -> &Actor {
        &self.actor
    }

    /// The finished changeset.
    #[must_use]
    pub fn build(self) -> ChangeSet {
        self.changes
    }

    fn push(
        &mut self,
        operation: Operation,
        record: Record,
        expected_version: Option<u64>,
        fields: Vec<String>,
    ) -> Result<&mut Self> {
        if self
            .changes
            .writes
            .iter()
            .any(|write| (write.record.kind, write.record.id) == (record.kind, record.id))
        {
            return Err(Error::Invalid(format!(
                "a changeset writes the {} {} once at most",
                record.kind, record.id
            )));
        }
        if operation != Operation::Delete
            && self.checks_fields
            && !self.checked.contains(&(record.kind, record.id))
            && fields.iter().any(|name| name.starts_with("fields."))
        {
            return Err(Error::Invalid(format!(
                "the fields of the {} {} weren't checked. Save it through the operations of its kind",
                record.kind, record.id
            )));
        }
        // Leaving the trash takes the slug again, and that is a change of status.
        let in_place = |name: &String| {
            name == "slug"
                || name == "status"
                || record
                    .kind
                    .slug_scope()
                    .is_some_and(|scope| scope.contains(&name.as_str()))
        };
        if operation != Operation::Delete
            && fields.iter().any(in_place)
            && let Some(guard) = Guard::slug(&record)
        {
            self.require(guard)?;
        }
        let number = match operation {
            Operation::Delete => record.version + 1,
            Operation::Insert | Operation::Update => record.version,
        };
        let operation_id = self.changes.operation_id;
        let action = self.actions.get(&record.id).cloned();
        self.changes.revisions.push(Revision {
            id: Id::generate(self.clock, self.rng)?,
            kind: record.kind,
            entity_id: record.id,
            number,
            operation,
            snapshot: record.to_snapshot(),
            actor: self.actor.clone(),
            action: action.clone(),
            operation_id,
            hlc: self.hlc,
            created_at: self.now,
        });
        self.changes.events.push(ChangeEvent {
            id: Id::generate(self.clock, self.rng)?,
            hlc: self.hlc,
            kind: record.kind,
            entity_id: record.id,
            operation,
            fields,
            revision: number,
            actor: self.actor.clone(),
            action,
            origin: self.origin.clone(),
            operation_id,
            created_at: self.now,
        });
        self.changes.writes.push(Write {
            operation,
            record,
            expected_version,
        });
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use serde_json::json;

    use super::{Actor, ActorKind, ChangeSet, Guard, Operation};
    use crate::content::Post;
    use crate::ports::{Clock, Rng};
    use crate::query::{Filter, Query, Target};
    use crate::record::{Kind, Record, Scalar};
    use crate::{Error, Hlc, Id, NodeId, Result, Timestamp};

    struct TestClock(Cell<i64>);

    impl Clock for TestClock {
        fn now(&self) -> Timestamp {
            Timestamp::from_unix_millis(self.0.get())
        }
    }

    struct CountingRng(Cell<u8>);

    impl Rng for CountingRng {
        fn fill_bytes(&self, buffer: &mut [u8]) -> Result<()> {
            for byte in buffer {
                self.0.set(self.0.get().wrapping_add(1));
                *byte = self.0.get();
            }
            Ok(())
        }
    }

    fn rng_id(clock: &TestClock, rng: &CountingRng) -> Id {
        Id::generate(clock, rng).unwrap()
    }

    fn role(clock: &TestClock, rng: &CountingRng, name: &str) -> Record {
        Record::new(Kind::Role, Id::generate(clock, rng).unwrap())
            .with("name", Scalar::Text(name.into()))
            .with("label", Scalar::Text(name.into()))
    }

    fn hlc(millis: i64) -> Hlc {
        Hlc::new(Timestamp::from_unix_millis(millis), 0, NodeId(1)).unwrap()
    }

    #[test]
    fn an_insert_starts_at_version_one_with_a_revision_and_an_event() {
        let (clock, rng) = (TestClock(Cell::new(1_000)), CountingRng(Cell::new(0)));
        let record = role(&clock, &rng, "editor");
        let mut builder = ChangeSet::builder(&clock, &rng, hlc(1_000), Actor::system(), "server").unwrap();
        builder.insert(record.clone()).unwrap();
        let changes = builder.build();

        let written = &changes.writes[0].record;
        assert_eq!(written.version, 1);
        assert_eq!(written.created_at, Timestamp::from_unix_millis(1_000));
        assert_eq!(written.clocks.len(), 2, "one clock per column");
        assert_eq!(changes.writes[0].expected_version, None);
        assert_eq!(changes.revisions[0].number, 1);
        assert_eq!(changes.revisions[0].snapshot, written.to_snapshot());
        assert_eq!(changes.events[0].fields, ["label", "name"]);
        assert_eq!(changes.events[0].operation_id, changes.operation_id);
    }

    #[test]
    fn an_update_bumps_the_version_and_clocks_only_what_changed() {
        let (clock, rng) = (TestClock(Cell::new(1_000)), CountingRng(Cell::new(0)));
        let mut builder = ChangeSet::builder(&clock, &rng, hlc(1_000), Actor::system(), "server").unwrap();
        builder.insert(role(&clock, &rng, "editor")).unwrap();
        let before = builder.build().writes.remove(0).record;

        clock.0.set(2_000);
        let after = before.clone().with("label", Scalar::Text("Editor".into()));
        let mut builder = ChangeSet::builder(&clock, &rng, hlc(2_000), Actor::system(), "server").unwrap();
        builder.update(&before, after).unwrap();
        let changes = builder.build();

        let written = &changes.writes[0].record;
        assert_eq!(written.version, 2);
        assert_eq!(changes.writes[0].expected_version, Some(1));
        assert_eq!(written.created_at, before.created_at);
        assert_eq!(written.updated_at, Timestamp::from_unix_millis(2_000));
        assert_eq!(written.clocks["label"], hlc(2_000));
        assert_eq!(written.clocks["name"], hlc(1_000));
        assert_eq!(changes.events[0].fields, ["label"]);
        assert_eq!(changes.events[0].operation, Operation::Update);
    }

    #[test]
    fn an_update_that_changes_nothing_writes_nothing() {
        let (clock, rng) = (TestClock(Cell::new(1_000)), CountingRng(Cell::new(0)));
        let record = role(&clock, &rng, "editor");
        let mut builder = ChangeSet::builder(&clock, &rng, hlc(1_000), Actor::system(), "server").unwrap();
        builder.update(&record, record.clone()).unwrap();

        assert!(builder.build().is_empty());
    }

    #[test]
    fn field_changes_get_their_own_clocks() {
        let (clock, rng) = (TestClock(Cell::new(1_000)), CountingRng(Cell::new(0)));
        let user = Record::new(Kind::User, Id::generate(&clock, &rng).unwrap())
            .with("login", Scalar::Text("ada".into()))
            .with("email", Scalar::Text("ada@example.com".into()))
            .with("display_name", Scalar::Text("Ada".into()))
            .with("status", Scalar::Text("active".into()))
            .with("fields", Scalar::Json(json!({ "bio": "Hi", "city": "Oslo" })));
        let mut builder = ChangeSet::builder(&clock, &rng, hlc(1_000), Actor::system(), "server")
            .unwrap()
            .without_field_checks();
        builder.insert(user).unwrap();
        let before = builder.build().writes.remove(0).record;
        assert!(before.clocks.contains_key("fields.bio"));

        let after = before.clone().with("fields", Scalar::Json(json!({ "bio": "Hello" })));
        let mut builder = ChangeSet::builder(&clock, &rng, hlc(2_000), Actor::system(), "server").unwrap();
        assert!(
            builder.update(&before, after.clone()).is_err(),
            "nobody checked the fields"
        );
        let mut builder = builder.without_field_checks();
        builder.update(&before, after).unwrap();
        let changes = builder.build();

        assert_eq!(changes.events[0].fields, ["fields.bio", "fields.city"]);
        let clocks = &changes.writes[0].record.clocks;
        assert_eq!(clocks["fields.bio"], hlc(2_000));
        assert!(!clocks.contains_key("fields.city"), "a removed field loses its clock");
        assert_eq!(clocks["login"], hlc(1_000));
    }

    #[test]
    fn a_delete_keeps_the_last_state_as_the_next_revision() {
        let (clock, rng) = (TestClock(Cell::new(1_000)), CountingRng(Cell::new(0)));
        let mut builder = ChangeSet::builder(&clock, &rng, hlc(1_000), Actor::system(), "server").unwrap();
        builder.insert(role(&clock, &rng, "editor")).unwrap();
        let before = builder.build().writes.remove(0).record;

        let mut builder = ChangeSet::builder(&clock, &rng, hlc(2_000), Actor::system(), "server").unwrap();
        builder.delete(&before).unwrap();
        let changes = builder.build();

        assert_eq!(changes.writes[0].expected_version, Some(1));
        assert_eq!(changes.revisions[0].number, 2);
        assert_eq!(changes.revisions[0].operation, Operation::Delete);
        assert_eq!(changes.revisions[0].snapshot, before.to_snapshot());
    }

    #[test]
    fn a_row_is_written_once_per_changeset() {
        let (clock, rng) = (TestClock(Cell::new(1_000)), CountingRng(Cell::new(0)));
        let record = role(&clock, &rng, "editor");
        let mut builder = ChangeSet::builder(&clock, &rng, hlc(1_000), Actor::system(), "server").unwrap();
        builder.insert(record.clone()).unwrap();

        assert!(builder.insert(record).is_err());
    }

    /// Nobody has to remember the rule about slugs, whoever writes the post.
    #[test]
    fn a_slug_is_guarded_whenever_it_or_its_place_changes() {
        let (clock, rng) = (TestClock(Cell::new(1_000)), CountingRng(Cell::new(0)));
        let start = || ChangeSet::builder(&clock, &rng, hlc(1_000), Actor::system(), "server").unwrap();
        let id = Id::generate(&clock, &rng).unwrap();
        let post = Post::draft(id, &"nb".parse().unwrap(), "page", "Om oss", "om-oss").to_record();

        let mut builder = start();
        builder.insert(post.clone()).unwrap();
        let guards = builder.build().guards;
        assert_eq!(guards.len(), 1);
        assert_eq!(guards[0].rows, [(id, None)]);
        assert!(matches!(guards[0].refused, Error::Duplicate { kind: "post", .. }));
        assert!(
            guards[0]
                .query
                .filters
                .contains(&Filter::IsNull(Target::Column("parent_id".into()))),
            "without a parent is a place too"
        );

        for (column, value, guarded) in [
            ("slug", Scalar::Text("om".into()), 1),
            ("language", Scalar::Text("nn".into()), 1),
            ("type", Scalar::Text("post".into()), 1),
            ("parent_id", Scalar::Id(rng_id(&clock, &rng)), 1),
            ("title", Scalar::Text("Om".into()), 0),
            ("status", Scalar::Text("trash".into()), 0),
            ("slug", Scalar::Text(String::new()), 0),
        ] {
            let mut builder = start();
            builder.update(&post, post.clone().with(column, value)).unwrap();
            assert_eq!(builder.build().guards.len(), guarded, "{column}");
        }
        let mut builder = start();
        builder.delete(&post).unwrap();
        assert!(builder.build().guards.is_empty());

        // In the trash it has no address, and it takes one again when it leaves.
        let trashed = post.clone().with("status", Scalar::Text("trash".into()));
        for (after, guarded) in [(trashed.clone().with("slug", Scalar::Text("om".into())), 0), (post, 1)] {
            let mut builder = start();
            builder.update(&trashed, after).unwrap();
            assert_eq!(builder.build().guards.len(), guarded);
        }
    }

    #[test]
    fn a_guard_asks_for_its_ids_in_order_and_is_kept_once() {
        let (clock, rng) = (TestClock(Cell::new(1_000)), CountingRng(Cell::new(0)));
        let (one, two) = (rng_id(&clock, &rng), rng_id(&clock, &rng));
        let guard = Guard::new(Query::new(Kind::Role), vec![two, one], Error::NotFound);
        assert_eq!(guard.rows, [(one.min(two), None), (one.max(two), None)]);
        assert_eq!(guard.query.limit, 2);

        let mut builder = ChangeSet::builder(&clock, &rng, hlc(1_000), Actor::system(), "server").unwrap();
        builder.require(guard.clone()).unwrap().require(guard).unwrap();
        let no_column = Query::new(Kind::Role).column_eq("nope", Scalar::Int(1));
        assert!(builder.require(Guard::new(no_column, vec![], Error::NotFound)).is_err());
        assert_eq!(builder.build().guards.len(), 1);
    }

    #[test]
    fn an_update_cannot_turn_a_row_into_another_one() {
        let (clock, rng) = (TestClock(Cell::new(1_000)), CountingRng(Cell::new(0)));
        let (one, other) = (role(&clock, &rng, "editor"), role(&clock, &rng, "author"));
        let mut builder = ChangeSet::builder(&clock, &rng, hlc(1_000), Actor::system(), "server").unwrap();

        assert!(builder.update(&one, other).is_err());
        assert!(builder.build().is_empty());
    }

    #[test]
    fn who_and_what_round_trip_through_their_stored_names() {
        for operation in [Operation::Insert, Operation::Update, Operation::Delete] {
            assert_eq!(operation.as_str().parse(), Ok(operation));
        }
        for kind in [
            ActorKind::User,
            ActorKind::McpClient,
            ActorKind::Plugin,
            ActorKind::Import,
            ActorKind::Sync,
            ActorKind::System,
        ] {
            assert_eq!(kind.as_str().parse(), Ok(kind));
        }
        assert!("replace".parse::<Operation>().is_err());
        assert!("robot".parse::<ActorKind>().is_err());
    }
}
