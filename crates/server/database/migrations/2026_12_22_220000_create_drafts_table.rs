//! The working copy of an entry. Everyone edits it, also when the entry is published, and publishing moves it
//! to the entry (record 0005, decision 9).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("drafts", |table| {
        // The columns every record table has: a UUIDv7 id made by the core, a version for optimistic
        // concurrency, per-field sync clocks, and two times (record 0002, decisions 1, 4, 10, 15).
        // No foreign keys: a replica may hold only part of a site and receive rows in any order.
        // The binary collation makes MySQL and MariaDB compare text exactly, like the others.
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        // The id of the entry, so an entry has one draft at most.
        table.uuid("id").primary();
        table.big_integer("version");
        table.jsonb("clocks");
        // The version of the entry that it was made from.
        table.big_integer("base_version");
        table.text("title");
        table.string("slug").length(200);
        table.uuid("parent_id").nullable();
        table.jsonb("fields");
        table.timestamp("created_at");
        table.timestamp("updated_at");

        table.index("updated_at");
    });
    // Lists of entries start with what changed last, in both tables.
    step.add_index("posts", ["type", "updated_at"]);
}
