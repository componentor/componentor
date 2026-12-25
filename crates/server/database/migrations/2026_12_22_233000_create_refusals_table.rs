//! What the site refused, for the Event log (record 0006, decision 19). Everything else in that log is written down
//! where it happens: in `changes` and in `audit_log`.
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("refusals", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        // Who asked, or for whom an AI tool did.
        table.uuid("person_id");
        table.string("actor_kind").length(16);
        table.string("tool").length(191).nullable();
        // What they wanted, such as `publish`, and on which entry.
        table.string("action").length(48);
        table.uuid("entry_id").nullable();
        // The same again within a day is counted, not written once more.
        table.big_integer("times");
        table.timestamp("happened_at");
        table.timestamp("last_at");

        table.index(["person_id", "happened_at"]);
        table.index("happened_at");
    });
}
