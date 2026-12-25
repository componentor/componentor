//! Names for future sites, one row for each (record 0003, Decisions 12 and 23 to 25).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("site_names", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        // It decides who gets a name when several people want it at once.
        table.string("name").length(40).unique();
        // Empty when the account that had it was deleted.
        table.uuid("account_id").nullable();
        table.timestamp("reserved_at");
        // Empty while it's reserved. After 7 days the row counts as gone, and the hourly clean-up deletes it.
        table.timestamp("released_at").nullable();

        table.index("account_id");
        table.index("released_at");
    });
}
