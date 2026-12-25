//! Warnings about site names, what the owner answered, what was decided, and the appeal (record 0003, Decisions 12,
//! 27 and 51). A decision after a complaint can come without a warning, so the table isn't called `warnings`.
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("name_cases", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.uuid("account_id");
        // What led to it: one of these.
        table.uuid("review_id").nullable();
        table.uuid("complaint_id").nullable();
        // The warning. Empty when there was none.
        table.text("reason").nullable();
        table.uuid("warned_by").nullable();
        table.timestamp("warned_at").nullable();
        // Staff write the email by hand, and say here how it went. Never both.
        table.timestamp("email_sent_at").nullable();
        table.timestamp("email_failed_at").nullable();
        // When someone who can answer first had a page with the warning.
        table.timestamp("seen_at").nullable();
        // When the 14 days started.
        table.timestamp("starts_at").nullable();
        table.text("answer").nullable();
        table.timestamp("answered_at").nullable();
        table.text("decision_reason").nullable();
        table.uuid("decided_by").nullable();
        table.timestamp("decided_at").nullable();
        // As in `bans`. `src/appeals.rs` is for both.
        table.text("appeal").nullable();
        table.timestamp("appealed_at").nullable();
        // Empty when we agreed instead.
        table.text("appeal_answer").nullable();
        table.uuid("appeal_decided_by").nullable();
        table.timestamp("appeal_decided_at").nullable();

        table.index("account_id");
        table.index("review_id");
        table.index("decided_at");
        table.index("appealed_at");
    });
    step.add_table("name_case_names", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("case_id");
        // The reservation. It can be gone long before this.
        table.uuid("site_name_id");
        table.string("name").length(40);
        // `kept`, `released`, `frozen` or `gone`. Empty before the decision.
        table.string("outcome").length(20).nullable();
        table.text("undo_reason").nullable();
        table.timestamp("undone_at").nullable();

        table.primary(["case_id", "site_name_id"]);
    });
    // The case in which staff released or froze a name. Only they can change it then.
    step.add_column("site_names", "released_in", |table| {
        table.uuid("released_in").nullable();
    });
    step.add_column("site_names", "frozen_in", |table| {
        table.uuid("frozen_in").nullable();
    });
}
