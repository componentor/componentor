//! Whether the site is set up (record 0001, Decision 77). It is once there's a row, and it stays that way.
//! The row's fixed ID makes two people who finish at the same moment impossible.
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("setup", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.integer("id").primary();
        table.timestamp("finished_at");
    });
}
