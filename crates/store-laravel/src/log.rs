//! Revisions and the change log (record 0002, decisions 11 and 12).

use std::collections::HashMap;

use componentor_core::ports::{ChangeQuery, Seq, StoredChange};
use componentor_core::{
    Actor, ActorKind, ChangeEvent, Error, Hlc, Id, Kind, Operation, Result, Revision, RevisionInfo,
};
use laravel::db::{Builder, Condition, Connection, Driver, Row, Values, col, is_unique_violation};
use laravel::str::Uuid;

use crate::convert::{read, read_id, read_timestamp, read_unsigned, signed, timestamp, uuid};
use crate::{Refused, port, sorted};

/// Rows per insert. SQLite allows 32,766 parameters in a statement, and a row has at most 17.
const BATCH: usize = 1_000;

pub(crate) async fn insert_revisions(connection: &Connection, revisions: &[Revision]) -> laravel::Result<()> {
    for batch in revisions.chunks(BATCH) {
        let rows = batch.iter().map(revision_values).collect::<laravel::Result<Vec<_>>>()?;
        match connection.table("revisions").insert(rows).await {
            Ok(_) => {}
            // The rows themselves were written, so only an id used before a delete gets here: its
            // history already holds these numbers.
            Err(error) if is_unique_violation(&error) => {
                return Err(Refused::Taken(batch[0].kind, batch[0].entity_id).into());
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// Take the next `count` positions of the change log.
///
/// Advancing the head row locks it until the transaction ends, so changesets are written one at a time,
/// and positions become visible in order: a reader that has seen one never misses an earlier one.
pub(crate) async fn take_positions(connection: &Connection, count: usize) -> laravel::Result<Vec<Seq>> {
    let count = i64::try_from(count)?;
    let head = connection.table("change_log_head").filter(col("id").eq(1));
    head.update(Values::new().set("seq", col("seq") + count)).await?;
    let last: i64 = head.use_write_connection().value("seq").await?.ok_or(MissingHead)?;
    Ok((last - count + 1..=last).map(Seq).collect())
}

/// Write `events` to the change log at `positions`, with the sittings that they carry on.
pub(crate) async fn append_changes(
    connection: &Connection,
    positions: &[Seq],
    events: &[ChangeEvent],
    sittings: &Sittings,
) -> laravel::Result<()> {
    let entries: Vec<_> = positions.iter().zip(events).collect();
    for batch in entries.chunks(BATCH) {
        let rows = batch
            .iter()
            .map(|(seq, event)| change_values(**seq, event, sittings))
            .collect::<laravel::Result<Vec<_>>>()?;
        connection.table("changes").insert(rows).await?;
    }
    Ok(())
}

/// The migration that creates `change_log_head` also creates its only row.
#[derive(Debug)]
struct MissingHead;

impl std::fmt::Display for MissingHead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the table `change_log_head` has lost its row")
    }
}

impl std::error::Error for MissingHead {}

/// A newer version may have written changes of kinds that this one doesn't know: it runs on the same database, or it did
/// until somebody went back (record 0012, Decision 16).
fn is_known() -> Condition {
    col("entity_kind").is_in(Kind::ALL.map(Kind::as_str))
}

pub(crate) async fn changes_after(connection: &Connection, after: Seq, limit: u32) -> Result<Vec<StoredChange>> {
    let rows = connection
        .table("changes")
        // Whoever waits for the next change wants it now, and not when a replica has it too.
        .use_write_connection()
        .filter(col("seq").gt(after.0))
        .filter(is_known())
        .order_by("seq")
        .limit(u64::from(limit))
        .into_query()
        .select()
        .await
        .map_err(port)?;
    rows.iter().map(read_change).collect()
}

pub(crate) async fn revisions(connection: &Connection, kind: Kind, id: Id) -> Result<Vec<Revision>> {
    let sorted = revisions_of(connection, kind, id).order_by("number");
    let rows = sorted::rows(sorted, None).await.map_err(port)?;
    rows.iter().map(read_revision).collect()
}

/// The rows whose last change is carried on, and the action that the sitting of each began with.
pub(crate) type Sittings = HashMap<(Kind, Id), Uuid>;

/// Delete the revisions that new ones take the place of, and mark their changes in the log.
///
/// The changes are found by their action, which the revision knows. A row can have thousands of them, and this happens
/// at every save.
pub(crate) async fn supersede(connection: &Connection, superseded: &[(Kind, Id, u64)]) -> laravel::Result<Sittings> {
    let mut sittings = Sittings::new();
    for (kind, id, number) in superseded {
        let revision = revisions_of(connection, *kind, *id).filter(col("number").eq(signed(*number)?));
        let action: Option<Uuid> = revision.clone().use_write_connection().value("operation_id").await?;
        let Some(action) = action else { continue };
        revision.delete().await?;
        let change = connection
            .table("changes")
            .filter(col("operation_id").eq(action))
            .filter(col("entity_kind").eq(kind.as_str()))
            .filter(col("entity_id").eq(uuid(*id)));
        let began: Option<Option<Uuid>> = change.clone().use_write_connection().value("sitting").await?;
        change.update(Values::new().set("superseded", true)).await?;
        sittings.insert((*kind, *id), began.flatten().unwrap_or(action));
    }
    Ok(sittings)
}

fn revisions_of(connection: &Connection, kind: Kind, id: Id) -> Builder {
    connection
        .table("revisions")
        .filter(col("entity_kind").eq(kind.as_str()))
        .filter(col("entity_id").eq(uuid(id)))
}

pub(crate) async fn history(connection: &Connection, kind: Kind, id: Id) -> Result<Vec<RevisionInfo>> {
    let rows = revisions_of(connection, kind, id)
        .order_by("number")
        .select([
            "entity_kind",
            "number",
            "operation",
            "actor_kind",
            "actor_id",
            "acts_for",
            "tool",
            "action",
            "operation_id",
            "hlc",
            "created_at",
        ])
        .into_query()
        .select()
        .await
        .map_err(port)?;
    let read_info = |row: &Row| {
        Ok(RevisionInfo {
            kind: read::<String>(row, "entity_kind")?.parse()?,
            number: read_unsigned(row, "number")?,
            operation: read_operation(row)?,
            actor: read_actor(row)?,
            action: read(row, "action")?,
            operation_id: read_id(row, "operation_id")?,
            hlc: read_hlc(row)?,
            created_at: read_timestamp(row, "created_at")?,
        })
    };
    rows.iter().map(read_info).collect()
}

pub(crate) async fn revision(connection: &Connection, kind: Kind, id: Id, number: u64) -> Result<Option<Revision>> {
    let number = signed(number).map_err(port)?;
    let query = revisions_of(connection, kind, id).filter(col("number").eq(number));
    let rows = query.into_query().select().await.map_err(port)?;
    rows.first().map(read_revision).transpose()
}

pub(crate) async fn revisions_numbered(
    connection: &Connection,
    kind: Kind,
    id: Id,
    numbers: &[u64],
) -> Result<Vec<Revision>> {
    if numbers.is_empty() {
        return Ok(Vec::new());
    }
    let numbers: laravel::Result<Vec<_>> = numbers.iter().map(|number| signed(*number)).collect();
    let sorted = revisions_of(connection, kind, id)
        .filter(col("number").is_in(numbers.map_err(port)?))
        .order_by("number");
    let rows = sorted::rows(sorted, None).await.map_err(port)?;
    rows.iter().map(read_revision).collect()
}

pub(crate) async fn changes(connection: &Connection, query: &ChangeQuery) -> Result<Vec<StoredChange>> {
    let mut rows = connection.table("changes").filter(is_known());
    if let Some(actor) = &query.actor {
        rows = rows.filter(col("actor_kind").eq(actor.kind.as_str()));
        rows = rows.filter(match &actor.id {
            Some(id) => col("actor_id").eq(id.clone()),
            None => col("actor_id").is_null(),
        });
        rows = rows.filter(match actor.acts_for {
            Some(user) => col("acts_for").eq(uuid(user)),
            None => col("acts_for").is_null(),
        });
        rows = rows.filter(match &actor.tool {
            Some(tool) => col("tool").eq(tool.clone()),
            None => col("tool").is_null(),
        });
    }
    if let Some(operation) = query.operation_id {
        rows = rows.filter(col("operation_id").eq(uuid(operation)));
    }
    if let Some(user) = query.user {
        let own = col("actor_kind").eq(ActorKind::User.as_str()) & col("actor_id").eq(user.to_string());
        rows = rows.filter(own | col("acts_for").eq(uuid(user)));
    }
    if let Some(kind) = query.actor_kind {
        rows = rows.filter(col("actor_kind").eq(kind.as_str()));
    }
    if let Some(entities) = &query.entities {
        rows = rows.filter(col("entity_id").is_in(entities.iter().map(|id| uuid(*id)).collect::<Vec<_>>()));
    }
    if query.named {
        rows = rows.filter(col("action").is_not_null());
    }
    if let Some(since) = query.since {
        rows = rows.filter(col("created_at").gt(timestamp(since).map_err(port)?));
    }
    if let Some(after) = query.after {
        rows = rows.filter(col("seq").gt(after.0));
    }
    if let Some(before) = query.before {
        rows = rows.filter(col("seq").lt(before.0));
    }
    if query.standing {
        rows = standing(rows, connection.driver(), query.newest_first);
    }
    let seq = col("seq");
    let sorted = rows
        .order_by(if query.newest_first { seq.desc() } else { seq.asc() })
        .limit(u64::from(query.limit));
    let rows = sorted::rows(sorted, None).await.map_err(port)?;
    rows.iter().map(read_change).collect()
}

/// Only the changes that no later save took the place of, by the index that has them alone.
///
/// With `superseded = false`, the databases that guess how many rows they will read go through all of a long sitting to
/// find the lines next to it, because few rows are superseded on the whole. So they're asked for a range in the order of
/// that index, which no other index has. It begins and ends at the right place, so nothing else is read. SQLite doesn't
/// guess, and would read a range from its end.
fn standing(rows: Builder, driver: Driver, newest_first: bool) -> Builder {
    let superseded = || col("superseded");
    match driver {
        Driver::Sqlite => rows.filter(superseded().eq(false)),
        _ if newest_first => rows.filter(superseded().le(false)).order_by(superseded().desc()),
        _ => rows
            .filter(superseded().ge(false) & superseded().lt(true))
            .order_by(superseded().asc()),
    }
}

fn revision_values(revision: &Revision) -> laravel::Result<Values> {
    Ok(Values::new()
        .set("id", uuid(revision.id))
        .set("entity_kind", revision.kind.as_str())
        .set("entity_id", uuid(revision.entity_id))
        .set("number", signed(revision.number)?)
        .set("operation", revision.operation.as_str())
        .set("snapshot", revision.snapshot.clone())
        .set("actor_kind", revision.actor.kind.as_str())
        .set("actor_id", revision.actor.id.clone())
        .set("acts_for", revision.actor.acts_for.map(uuid))
        .set("tool", revision.actor.tool.clone())
        .set("action", revision.action.clone())
        .set("operation_id", uuid(revision.operation_id))
        .set("hlc", revision.hlc.to_string())
        .set("created_at", timestamp(revision.created_at)?))
}

fn change_values(seq: Seq, event: &ChangeEvent, sittings: &Sittings) -> laravel::Result<Values> {
    Ok(Values::new()
        .set("seq", seq.0)
        .set("id", uuid(event.id))
        .set("hlc", event.hlc.to_string())
        .set("entity_kind", event.kind.as_str())
        .set("entity_id", uuid(event.entity_id))
        .set("operation", event.operation.as_str())
        .set("fields", serde_json::Value::from(event.fields.clone()))
        .set("revision", signed(event.revision)?)
        .set("actor_kind", event.actor.kind.as_str())
        .set("actor_id", event.actor.id.clone())
        .set("acts_for", event.actor.acts_for.map(uuid))
        .set("tool", event.actor.tool.clone())
        .set("action", event.action.clone())
        .set("origin", event.origin.clone())
        .set("operation_id", uuid(event.operation_id))
        .set("sitting", sittings.get(&(event.kind, event.entity_id)).copied())
        .set("created_at", timestamp(event.created_at)?))
}

fn read_revision(row: &Row) -> Result<Revision> {
    Ok(Revision {
        id: read_id(row, "id")?,
        kind: read::<String>(row, "entity_kind")?.parse()?,
        entity_id: read_id(row, "entity_id")?,
        number: read_unsigned(row, "number")?,
        operation: read_operation(row)?,
        snapshot: read(row, "snapshot")?,
        actor: read_actor(row)?,
        action: read(row, "action")?,
        operation_id: read_id(row, "operation_id")?,
        hlc: read_hlc(row)?,
        created_at: read_timestamp(row, "created_at")?,
    })
}

fn read_change(row: &Row) -> Result<StoredChange> {
    let fields: serde_json::Value = read(row, "fields")?;
    let fields = fields
        .as_array()
        .and_then(|names| names.iter().map(|name| name.as_str().map(str::to_owned)).collect())
        .ok_or_else(|| Error::Invalid("a change's `fields` must be a list of names".into()))?;
    let operation_id = read_id(row, "operation_id")?;
    let sitting = read::<Option<Uuid>>(row, "sitting")?;
    Ok(StoredChange {
        sitting: sitting.map_or(operation_id, |id| Id::from_bytes(*id.as_bytes())),
        seq: Seq(read(row, "seq")?),
        event: ChangeEvent {
            id: read_id(row, "id")?,
            hlc: read_hlc(row)?,
            kind: read::<String>(row, "entity_kind")?.parse()?,
            entity_id: read_id(row, "entity_id")?,
            operation: read_operation(row)?,
            fields,
            revision: read_unsigned(row, "revision")?,
            actor: read_actor(row)?,
            action: read(row, "action")?,
            origin: read(row, "origin")?,
            operation_id,
            created_at: read_timestamp(row, "created_at")?,
        },
    })
}

fn read_operation(row: &Row) -> Result<Operation> {
    read::<String>(row, "operation")?.parse()
}

fn read_hlc(row: &Row) -> Result<Hlc> {
    read::<String>(row, "hlc")?.parse()
}

fn read_actor(row: &Row) -> Result<Actor> {
    Ok(Actor {
        kind: read::<String>(row, "actor_kind")?.parse()?,
        id: read(row, "actor_id")?,
        acts_for: read::<Option<Uuid>>(row, "acts_for")?.map(|id| Id::from_bytes(*id.as_bytes())),
        tool: read(row, "tool")?,
    })
}
