//! Where each translated part came from: which version of the original, who wrote it and who approved it
//! (record 0004, decision 10).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("translations", |table| {
        // The columns every record table has: a UUIDv7 id made by the core, a version for optimistic
        // concurrency, per-field sync clocks, and two times (record 0002, decisions 1, 4, 10, 15).
        // No foreign keys: a replica may hold only part of a site and receive rows in any order.
        // The binary collation makes MySQL and MariaDB compare text exactly, like the others.
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.big_integer("version");
        table.jsonb("clocks");
        // The translated post or text, and the part of it, such as `title` or `fields.content`.
        table.string("entity_kind").length(32);
        table.uuid("entity_id");
        table.string("part").length(191);
        table.uuid("original_id");
        table.big_integer("original_version");
        table.string("written_by").length(16);
        table.uuid("approved_by").nullable();
        table.timestamp("created_at");
        table.timestamp("updated_at");

        table.unique(["entity_kind", "entity_id", "part"]);
        table.index("original_id");
    });
}
