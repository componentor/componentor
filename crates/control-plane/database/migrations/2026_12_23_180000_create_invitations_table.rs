//! Links with which someone joins an organization, and the rule that its members need two-factor sign-in (record 0003,
//! Decisions 12, 14 and 45).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_column("accounts", "two_factor_since", |table| {
        // Since when every member must have two-factor sign-in on. Empty for those who needn't.
        table.timestamp("two_factor_since").nullable();
    });
    step.add_table("invitations", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.uuid("account_id");
        table.string("role").length(20);
        // The SHA-256 hash of the code in the link. Nobody can read the code from here.
        table.string("code_hash").length(64).unique();
        table.uuid("invited_by");
        table.timestamp("created_at");
        table.timestamp("expires_at");
        table.uuid("used_by").nullable();
        table.timestamp("used_at").nullable();

        table.index("account_id");
        table.index("invited_by");
        table.index("used_by");
        table.index("expires_at");
    });
}
