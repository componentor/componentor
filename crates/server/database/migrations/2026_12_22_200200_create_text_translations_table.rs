//! The texts of things that have no entry per language, such as the site's title, a user's bio or a post
//! type's name (record 0004, decision 7).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("text_translations", |table| {
        // The columns every record table has: a UUIDv7 id made by the core, a version for optimistic
        // concurrency, per-field sync clocks, and two times (record 0002, decisions 1, 4, 10, 15).
        // No foreign keys: a replica may hold only part of a site and receive rows in any order.
        // The binary collation makes MySQL and MariaDB compare text exactly, like the others.
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.big_integer("version");
        table.jsonb("clocks");
        table.string("entity_kind").length(32);
        table.uuid("entity_id");
        // Which text of it, such as `value` or `fields.bio`.
        table.string("field").length(191);
        table.string("language").length(35);
        table.text("text");
        table.timestamp("created_at");
        table.timestamp("updated_at");

        table.unique(["entity_kind", "entity_id", "field", "language"]);
    });
}
