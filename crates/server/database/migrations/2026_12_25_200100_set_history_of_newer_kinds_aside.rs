//! A version that doesn't know menus can't read their history, and the Event log and the live view would stop at it. So on
//! the way back it waits in tables of its own, and on the way forward it goes in its place again (record 0013,
//! Decision 16). A later version with new kinds can use the same tables.
use componentor_migrations::Step;
use laravel::db::{AssertSqlSafe, Connection};

/// The kinds that this version brings.
const NEW: &str = "('menu', 'menu_location')";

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
    step.add_table("changes_for_later", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.big_integer("seq").primary();
        table.uuid("id");
        table.string("hlc").length(48);
        table.string("entity_kind").length(32);
        table.uuid("entity_id");
        table.string("operation").length(16);
        table.jsonb("fields");
        table.big_integer("revision");
        table.string("actor_kind").length(16);
        table.string("actor_id").length(191).nullable();
        table.string("origin").length(64);
        table.uuid("operation_id");
        table.timestamp("created_at");
        table.uuid("acts_for").nullable();
        table.string("tool").length(64).nullable();
        table.string("action").length(32).nullable();
    });
    step.add_table("revisions_for_later", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.string("entity_kind").length(32);
        table.uuid("entity_id");
        table.big_integer("number");
        table.string("operation").length(16);
        table.jsonb("snapshot");
        table.string("actor_kind").length(16);
        table.string("actor_id").length(191).nullable();
        table.uuid("operation_id");
        table.string("hlc").length(48);
        table.timestamp("created_at");
        table.uuid("acts_for").nullable();
        table.string("tool").length(64).nullable();
        table.string("action").length(32).nullable();
    });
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
    Ok(())
}

async fn set_aside(db: &Connection) -> laravel::Result<()> {
    for (history, later, columns) in HISTORY {
        move_rows(db, history, later, columns).await?;
    }
    Ok(())
}
