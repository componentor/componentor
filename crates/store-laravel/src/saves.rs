//! The last save of each window that somebody writes in (record 0005, step 4).

use componentor_core::{ChangeSet, Id, Kind, Operation, Result, Saved, Timestamp};
use laravel::db::{self, Connection, Values, col};

use crate::convert::{read, read_id, read_unsigned, signed, timestamp, uuid};
use crate::{Refused, port};

const TABLE: &str = "saves";

/// How long a window is remembered after its last save, in milliseconds: 90 days. One that has been without a connection for
/// longer than that is a new one, and is still told what it writes over.
const REMEMBERED: i64 = 90 * 86_400_000;

pub(crate) async fn last(connection: &Connection, window: Id) -> Result<Option<Saved>> {
    let rows = connection.table(TABLE).filter(col("id").eq(uuid(window)));
    let rows = rows.into_query().select().await.map_err(port)?;
    let saved = rows.first().map(|row| {
        Ok(Saved {
            window,
            number: read_unsigned(row, "number")?,
            entry: read_id(row, "entry_id")?,
            person: read_id(row, "user_id")?,
            answer: read(row, "answer")?,
        })
    });
    saved.transpose()
}

/// Do what a changeset says about saves, in its transaction. The change log is locked, so nobody else writes one now.
pub(crate) async fn write(connection: &Connection, changes: &ChangeSet) -> laravel::Result<()> {
    // What was saved of an entry goes with it.
    for write in &changes.writes {
        if (write.operation, write.record.kind) == (Operation::Delete, Kind::Post) {
            let of_entry = connection
                .table(TABLE)
                .filter(col("entry_id").eq(uuid(write.record.id)));
            of_entry.delete().await?;
        }
    }
    let Some(saved) = &changes.saved else {
        return Ok(());
    };
    let number = signed(saved.number)?;
    let values = Values::new()
        .set("number", number)
        .set("answer", saved.answer.clone())
        .set("saved_at", timestamp(changes.at)?);
    let earlier = connection
        .table(TABLE)
        .filter(col("id").eq(uuid(saved.window)))
        .filter(col("number").lt(number));
    if earlier.update(values.clone()).await? > 0 {
        return Ok(());
    }
    let old = timestamp(Timestamp::from_unix_millis(changes.at.unix_millis() - REMEMBERED))?;
    let forgotten = connection.table(TABLE).filter(col("entry_id").eq(uuid(saved.entry)));
    forgotten.filter(col("saved_at").lt(old)).delete().await?;
    let values = values
        .set("id", uuid(saved.window))
        .set("entry_id", uuid(saved.entry))
        .set("user_id", uuid(saved.person));
    match connection.table(TABLE).insert(values).await {
        Ok(_) => Ok(()),
        // The same one was written since it was looked for.
        Err(error) if db::is_unique_violation(&error) => Err(Refused::Moved(Kind::Draft, saved.entry).into()),
        Err(error) => Err(error),
    }
}
