//! The ways a site sorts its entries, such as categories and tags (record 0002, decision 4).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("taxonomies", |table| {
        // The columns every record table has: a UUIDv7 id made by the core, a version for optimistic
        // concurrency, per-field sync clocks, and two times (record 0002, decisions 1, 4, 10, 15).
        // No foreign keys: a replica may hold only part of a site and receive rows in any order.
        // The binary collation makes MySQL and MariaDB compare text exactly, like the others.
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.big_integer("version");
        table.jsonb("clocks");
        table.string("name").length(32).unique();
        table.jsonb("labels");
        table.boolean("hierarchical");
        // Which entries can have its terms, such as `[{"post_type": "post"}]`.
        table.jsonb("applies_to");
        table.jsonb("settings");
        table.string("source").length(64);
        table.timestamp("created_at");
        table.timestamp("updated_at");
    });
}
