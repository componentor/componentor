//! Whether the site may tell componentor.com that it's there, and what it tells (record 0008, Decision 17). It has at
//! most one row.
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("contact", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.integer("id").primary();
        table.boolean("allowed");
        // Random, and made for this only.
        table.string("number").length(32).nullable();
        table.timestamp("next_at");
        // The newest version, as it was last heard.
        table.string("newest").length(32).nullable();
    });
}
