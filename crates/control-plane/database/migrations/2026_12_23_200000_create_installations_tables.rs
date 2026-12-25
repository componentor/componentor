//! Installations of Componentor that told us they're there (record 0008, Decision 17), and how many there were each day.
//!
//! There is no moment in either table, only days in UTC, such as `2026-12-23`. So a row can't be put together with the
//! counted tries of an address.
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("installations", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        // The random number that the installation made for this only.
        table.string("number").length(32).primary();
        table.string("version").length(32);
        table.string("first_day").length(10).index();
        table.string("last_day").length(10).index();
    });
    // Kept for good. Nobody can tell from it who was counted.
    step.add_table("installation_days", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.string("day").length(10).primary();
        table.big_integer("heard");
        // Those of them that were heard for the first time.
        table.big_integer("first_heard");
    });
}
