//! The change log: one row per written row, in the same transaction as the write (record 0002,
//! decision 12). `seq` is the local cursor that sync, caches, real-time and hooks read after.
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("changes", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        // Allocated from `change_log_head`, not by the database: see that table.
        table.big_integer("seq").primary();
        table.uuid("id").unique();
        table.string("hlc").length(48);
        table.string("entity_kind").length(32);
        table.uuid("entity_id");
        table.string("operation").length(16);
        // The columns and `fields.<name>` keys that changed.
        table.jsonb("fields");
        table.big_integer("revision");
        table.string("actor_kind").length(16);
        table.string("actor_id").length(191).nullable();
        table.string("origin").length(64);
        table.uuid("operation_id");
        table.timestamp("created_at");

        table.index(["entity_kind", "entity_id"]);
        table.index("operation_id");
    });
}
