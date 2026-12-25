//! What staff decide about an organization: that it can't reserve names, and who can own it when every owner is blocked
//! (record 0003, Decision 52).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("reserving_stops", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.uuid("account_id");
        table.text("reason");
        // The member of staff.
        table.uuid("stopped_by");
        table.timestamp("stopped_at");
        table.text("appeal").nullable();
        table.timestamp("appealed_at").nullable();
        // Empty when the stop was lifted instead.
        table.text("appeal_answer").nullable();
        table.uuid("appeal_decided_by").nullable();
        table.timestamp("appeal_decided_at").nullable();
        table.text("lift_reason").nullable();
        table.uuid("lifted_by").nullable();
        table.timestamp("lifted_at").nullable();

        table.index("account_id");
        table.index("appealed_at");
        table.index("lifted_at");
    });
    step.add_table("ownership_offers", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        // One for each organization at a time.
        table.uuid("account_id").primary();
        table.uuid("person_id");
        // The member of staff.
        table.uuid("offered_by");
        table.timestamp("offered_at");
        table.timestamp("expires_at");

        table.index("person_id");
        table.index("expires_at");
    });
}
