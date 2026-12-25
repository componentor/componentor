//! Complaints about site names, which staff write down by hand (record 0003, Decisions 22 and 27).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("name_complaints", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.string("name").length(40);
        // The reservation and its account. Empty when the account was deleted.
        table.uuid("site_name_id").nullable();
        table.uuid("account_id").nullable();
        // Who complained and how we reach them. The owner of the name never sees it.
        table.text("complained_by");
        table.text("complaint");
        table.uuid("added_by");
        table.timestamp("added_at");
        // `nothing`, `frozen`, `released` or `warned`. Empty while it's open.
        table.string("outcome").length(20).nullable();
        // Why nothing was done. Otherwise the case has the reason.
        table.text("note").nullable();
        table.uuid("case_id").nullable();
        table.uuid("closed_by").nullable();
        table.timestamp("closed_at").nullable();

        table.index("account_id");
        table.index("closed_at");
    });
}
