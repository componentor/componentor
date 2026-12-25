//! Which entries have which terms (record 0002, decision 4). Posts for now, users and media later.
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("term_relationships", |table| {
        // The columns every record table has: a UUIDv7 id made by the core, a version for optimistic
        // concurrency, per-field sync clocks, and two times (record 0002, decisions 1, 4, 10, 15).
        // No foreign keys: a replica may hold only part of a site and receive rows in any order.
        // The binary collation makes MySQL and MariaDB compare text exactly, like the others.
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.big_integer("version");
        table.jsonb("clocks");
        table.uuid("term_id");
        table.string("object_kind").length(32);
        table.uuid("object_id");
        table.big_integer("position");
        table.timestamp("created_at");
        table.timestamp("updated_at");

        table.unique(["object_kind", "object_id", "term_id"]);
        // For the entries of a term, without reading the rows themselves.
        table.index(["term_id", "object_kind", "object_id"]);
    });
}
