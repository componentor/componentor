//! The fields that entries can have, as people, plugins and AI tools define them (record 0002, decisions 4
//! and 7).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("field_groups", |table| {
        // The columns every record table has: a UUIDv7 id made by the core, a version for optimistic
        // concurrency, per-field sync clocks, and two times (record 0002, decisions 1, 4, 10, 15).
        // No foreign keys: a replica may hold only part of a site and receive rows in any order.
        // The binary collation makes MySQL and MariaDB compare text exactly, like the others.
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.big_integer("version");
        table.jsonb("clocks");
        table.string("name").length(64).unique();
        table.string("title").length(255);
        // Which entries have the fields, such as `[{"post_type": "recipe"}]`.
        table.jsonb("locations");
        table.jsonb("definitions");
        table.string("source").length(64);
        table.big_integer("schema_version");
        table.string("sync_hash").length(64).nullable();
        table.timestamp("created_at");
        table.timestamp("updated_at");
    });
}
