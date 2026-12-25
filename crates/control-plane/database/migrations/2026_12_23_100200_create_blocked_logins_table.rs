//! Logins that a blocked person had when they deleted the account (record 0003, Decisions 12 and 52).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("blocked_logins", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        // Of the provider and the user ID there. Nothing here says whose it was.
        table.string("login_hash").length(64).primary();
        table.timestamp("expires_at");

        table.index("expires_at");
    });
}
