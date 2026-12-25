//! Everyone with an account (record 0003, Decision 12).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("people", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.string("name").length(200);
        // The contact address, in lower case. Unique, so that two first sign-ins at the same moment
        // can't make two accounts for one address (Decision 17). It's never used to sign in.
        table.string("email").length(254).unique();
        table.timestamp("created_at");
        table.timestamp("last_signed_in_at");
    });
}
