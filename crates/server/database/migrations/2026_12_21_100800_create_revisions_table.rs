//! A full snapshot of a row after every write, for history and undo (record 0002, decision 11).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("revisions", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.string("entity_kind").length(32);
        table.uuid("entity_id");
        // The row's version after the write; a delete gets the next number.
        table.big_integer("number");
        table.string("operation").length(16);
        table.jsonb("snapshot");
        table.string("actor_kind").length(16);
        table.string("actor_id").length(191).nullable();
        // Every revision of one action shares it, so "undo what this AI session did" finds them.
        table.uuid("operation_id");
        table.string("hlc").length(48);
        table.timestamp("created_at");

        table.unique(["entity_kind", "entity_id", "number"]);
        table.index("operation_id");
    });
}
