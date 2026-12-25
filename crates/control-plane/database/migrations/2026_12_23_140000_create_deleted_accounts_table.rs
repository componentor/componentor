//! The IDs of deleted accounts, until the same is on the list outside the database (record 0007, Decision 13).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("deleted_accounts", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("person_id").primary();
        // The start of the day, in UTC.
        table.timestamp("deleted_on");

        table.index("deleted_on");
    });
}
