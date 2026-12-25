//! When someone was told that their unused account will be deleted (record 0007, Decision 12).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_column("people", "told_unused_at", |table| {
        table.timestamp("told_unused_at").nullable();
    });
    // When the app last ran, to know after a stop or a restored backup that it may have missed something.
    step.add_table("last_runs", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.string("name").length(50).primary();
        table.timestamp("ran_at");
    });
}
