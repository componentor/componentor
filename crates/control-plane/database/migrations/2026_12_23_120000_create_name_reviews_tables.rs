//! Accounts that may be hoarding site names, and why they are on the list (record 0003, Decisions 12 and 50).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("name_reviews", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.uuid("account_id");
        table.timestamp("listed_at");
        // Empty while a person has yet to decide. A warning closes it with the decision that ends it.
        table.timestamp("closed_at").nullable();
        // The member of staff.
        table.uuid("closed_by").nullable();
        // Why the account is fine. Empty when it was warned.
        table.text("reason").nullable();
        // How many names it had when it was closed.
        table.big_integer("names_then").nullable();
        // The person was blocked while it was open.
        table.uuid("ban_id").nullable();

        table.index("account_id");
        table.index("closed_at");
    });
    step.add_table("name_review_signs", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("review_id");
        // Such as `many`. `src/fair_names/signs.rs` has them all.
        table.string("sign").length(20);
        // The figures. What they count depends on the sign.
        table.big_integer("names");
        table.big_integer("accounts").nullable();
        table.big_integer("times").nullable();
        table.timestamp("seen_at");

        table.primary(["review_id", "sign"]);
    });
    // The job looks for names that were taken back.
    step.add_index("audit_log", ["action", "target_id"]);
}
