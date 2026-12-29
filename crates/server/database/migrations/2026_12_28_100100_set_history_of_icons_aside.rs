//! A version that doesn't know icon sets can't read their history. So on the way back it waits in the tables that the history
//! of menus has for that, and on the way forward it goes in its place again (record 0013, Decision 16).
//!
//! The rows that say which icons an entry has can't be read there either, because of what they point at. The older version
//! makes them anew for each entry that it saves, so they can't wait somewhere else. They say that they point at pictures as
//! long as it runs. No picture has the id of an icon, so nothing comes of it.
use componentor_migrations::Step;
use laravel::db::{AssertSqlSafe, Connection};

/// The kinds that this version brings.
const NEW: &str = "('icon_set', 'icon')";

/// The history, where it waits, and its columns.
const HISTORY: [(&str, &str, &str); 2] = [
    (
        "changes",
        "changes_for_later",
        "seq, id, hlc, entity_kind, entity_id, operation, fields, revision, actor_kind, actor_id, origin, operation_id, \
         created_at, acts_for, tool, action",
    ),
    (
        "revisions",
        "revisions_for_later",
        "id, entity_kind, entity_id, number, operation, snapshot, actor_kind, actor_id, operation_id, hlc, created_at, \
         acts_for, tool, action",
    ),
];

pub fn change(step: &mut Step) {
    step.write(put_back, set_aside);
}

/// Move what is about the new kinds. A step that was cut off can run again: what has arrived already isn't moved twice.
async fn move_rows(db: &Connection, from: &str, to: &str, columns: &str) -> laravel::Result<()> {
    let copy = format!(
        "INSERT INTO {to} ({columns}) SELECT {columns} FROM {from} \
         WHERE entity_kind IN {NEW} AND id NOT IN (SELECT id FROM {to} WHERE entity_kind IN {NEW})"
    );
    db.query(AssertSqlSafe(copy)).statement().await?;
    let remove = format!("DELETE FROM {from} WHERE entity_kind IN {NEW}");
    db.query(AssertSqlSafe(remove)).statement().await?;
    Ok(())
}

async fn put_back(db: &Connection) -> laravel::Result<()> {
    for (history, later, columns) in HISTORY {
        move_rows(db, later, history, columns).await?;
    }
    // Of an icon that is gone there's only its history.
    let point = "UPDATE relations SET to_kind = 'icon' WHERE to_kind = 'media' \
                 AND to_id IN (SELECT entity_id FROM changes WHERE entity_kind = 'icon')";
    db.query(AssertSqlSafe(point.to_owned())).statement().await?;
    Ok(())
}

async fn set_aside(db: &Connection) -> laravel::Result<()> {
    let point = "UPDATE relations SET to_kind = 'media' WHERE to_kind = 'icon'";
    db.query(AssertSqlSafe(point.to_owned())).statement().await?;
    for (history, later, columns) in HISTORY {
        move_rows(db, history, later, columns).await?;
    }
    Ok(())
}
