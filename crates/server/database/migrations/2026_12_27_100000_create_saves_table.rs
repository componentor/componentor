//! The last save of each window that somebody writes in, so that one whose answer got lost isn't done twice (record 0005).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("saves", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        // The window, which makes its id up itself.
        table.uuid("id").primary();
        // Each save of a window has a higher number than the one before.
        table.big_integer("number");
        table.uuid("entry_id");
        table.uuid("user_id");
        // What it was answered, without the entry.
        table.jsonb("answer");
        table.timestamp("saved_at");

        table.index("entry_id");
    });
}
