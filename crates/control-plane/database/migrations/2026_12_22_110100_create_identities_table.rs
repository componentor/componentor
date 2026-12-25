//! The logins that open an account (record 0003, Decisions 12 and 35).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("identities", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.uuid("person_id");
        // The provider's key. Any text, because providers can be added (0001, Decision 75).
        table.string("provider").length(32);
        // The provider's own permanent ID, which decides who it is. An email address never does.
        table.string("provider_user_id").length(255);
        // In lower case, as the provider last gave it.
        table.string("email").length(254).nullable();
        table.boolean("email_verified");
        table.timestamp("connected_at");

        table.unique(["provider", "provider_user_id"]);
        table.index("person_id");
        table.index("email");
    });
}
