//! Recent tries, counted here so that the limits hold after a restart and across copies of the app
//! (record 0003, Decision 31).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("rate_limits", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        // A keyed hash of the limit and who it's for. Addresses are only kept in the audit log.
        table.string("counted_for").length(64);
        table.timestamp("tried_at");

        table.index(["counted_for", "tried_at"]);
        table.index("tried_at");
    });
}
