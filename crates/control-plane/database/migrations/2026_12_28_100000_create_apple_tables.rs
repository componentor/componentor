//! What Apple sends back when somebody signs in with it, and what it tells us by itself (record 0003, Decisions 39 and 40).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("pending_sign_ins", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.string("state_hash").length(64).primary();
        // Encrypted. Empty until it's there.
        table.text("reply").nullable();
        table.timestamp("expires_at");

        table.index("expires_at");
    });
    step.add_table("apple_notices", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        // A hash of Apple's ID for it.
        table.string("notice").length(64).primary();
        table.uuid("person_id");
        table.uuid("login_id");
        table.string("what").length(20);
        table.timestamp("happened_at");
        table.timestamp("heard_at");

        table.index("person_id");
        table.index("login_id");
        table.index("heard_at");
    });
    // Since when nothing opens the account, because its only login was deleted at the provider.
    step.add_column("people", "no_way_in_since", |table| {
        table.timestamp("no_way_in_since").nullable();
    });
}
