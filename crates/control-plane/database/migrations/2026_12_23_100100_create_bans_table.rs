//! People who are blocked, why, and what they said to it (record 0003, Decisions 12 and 52).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("bans", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.uuid("person_id");
        table.text("reason");
        // The member of staff.
        table.uuid("banned_by");
        table.timestamp("banned_at");
        table.text("appeal").nullable();
        table.timestamp("appealed_at").nullable();
        // Empty when the block was lifted instead.
        table.text("appeal_answer").nullable();
        table.uuid("appeal_decided_by").nullable();
        table.timestamp("appeal_decided_at").nullable();
        table.text("lift_reason").nullable();
        table.uuid("lifted_by").nullable();
        table.timestamp("lifted_at").nullable();
        // The person deleted the account while they were blocked. The row stays for 12 months.
        table.timestamp("account_deleted_at").nullable();

        table.index("person_id");
        table.index("appealed_at");
        table.index("lifted_at");
        table.index("account_deleted_at");
    });
}
