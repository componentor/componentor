//! The terms of every taxonomy (record 0002, decision 4). Each language version is a term of its own, as with
//! posts (record 0004, decision 6).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("terms", |table| {
        // The columns every record table has: a UUIDv7 id made by the core, a version for optimistic
        // concurrency, per-field sync clocks, and two times (record 0002, decisions 1, 4, 10, 15).
        // No foreign keys: a replica may hold only part of a site and receive rows in any order.
        // The binary collation makes MySQL and MariaDB compare text exactly, like the others.
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.big_integer("version");
        table.jsonb("clocks");
        table.string("taxonomy").length(32);
        table.string("name").length(255);
        table.string("slug").length(200);
        table.uuid("parent_id").nullable();
        table.text("description");
        table.big_integer("position");
        table.jsonb("fields");
        table.string("language").length(35);
        table.uuid("translation_group");
        table.timestamp("created_at");
        table.timestamp("updated_at");

        // At most one term per language in a group.
        table.unique(["translation_group", "language"]);
        table.index(["taxonomy", "slug"]);
        table.index("parent_id");
    });
}
