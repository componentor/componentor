//! Every post type's posts (record 0002, decisions 4, 6 and 7).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("posts", |table| {
        // The columns every record table has: a UUIDv7 id made by the core, a version for optimistic
        // concurrency, per-field sync clocks, and two times (record 0002, decisions 1, 4, 10, 15).
        // No foreign keys: a replica may hold only part of a site and receive rows in any order.
        // The binary collation makes MySQL and MariaDB compare text exactly, like the others.
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.big_integer("version");
        table.jsonb("clocks");
        table.string("type").length(20);
        table.string("status").length(20);
        table.text("title");
        table.string("slug").length(200);
        table.uuid("parent_id").nullable();
        table.uuid("author_id").nullable();
        table.big_integer("menu_order");
        table.timestamp("published_at").nullable();
        // The typed field values, keyed by field name. The main content is the field `content`
        // (record 0002, decision 7).
        table.jsonb("fields");
        table.timestamp("created_at");
        table.timestamp("updated_at");

        table.index(["type", "status", "published_at"]);
        table.index(["type", "slug"]);
        table.index("parent_id");
        table.index("author_id");
    });
}
