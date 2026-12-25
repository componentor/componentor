//! The files that pictures had before they were replaced. They can be brought back for 30 days after `created_at`
//! (record 0009, decisions 8 and 24).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("media_files", |table| {
        // The columns every record table has: a UUIDv7 id made by the core, a version for optimistic
        // concurrency, per-field sync clocks, and two times (record 0002, decisions 1, 4, 10, 15).
        // No foreign keys: a replica may hold only part of a site and receive rows in any order.
        // The binary collation makes MySQL and MariaDB compare text exactly, like the others. A file's key is
        // another one with other cases of its letters.
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.big_integer("version");
        table.jsonb("clocks");
        table.uuid("media_id").index();
        // The random part of the address of its files.
        table.string("file_key").length(43).unique();
        table.string("mime_type").length(64);
        // Of the original, and of it with all copies.
        table.big_integer("bytes");
        table.big_integer("stored_bytes");
        table.big_integer("width");
        table.big_integer("height");
        // The SHA-256 of the original.
        table.string("hash").length(64);
        table.jsonb("copies");
        // What the original says besides its picture, such as a place.
        table.jsonb("hidden");
        table.timestamp("created_at");
        table.timestamp("updated_at");

        table.index("created_at");
    });
}
