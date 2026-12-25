//! Passkeys, for signing in and as the second step (record 0003, Decisions 12, 42 and 43).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("passkeys", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.uuid("person_id");
        // SHA-256 of the ID that the device gave the passkey, which can be too long for an index.
        table.string("credential_hash").length(64).unique();
        // The public key and what is known about the device, as JSON. Nothing in it is secret.
        table.text("credential");
        // How often the device says it was used, or 0 if it doesn't count.
        table.big_integer("counter");
        table.string("name").length(60);
        table.timestamp("added_at");
        table.timestamp("last_used_at").nullable();

        table.index("person_id");
    });
}
