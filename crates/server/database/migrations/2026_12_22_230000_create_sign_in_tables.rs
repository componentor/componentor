//! How people get in to the dashboard (record 0006, Decisions 23 and 24). `crates/accounts` reads and writes
//! these, and knows them by these names.
//!
//! They belong to this server: they aren't records, never sync, and no client has them.
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    // The binary collation makes MySQL and MariaDB compare text exactly, like the others.
    step.add_table("people", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        // The same as in `users`, which holds the name and the address.
        table.uuid("id").primary();
        // It goes up when every other browser is signed out. A session of an earlier round is over.
        table.big_integer("session_round").default(0);
        // When someone got their first passkey or second step. Empty while there is none.
        table.timestamp("protected_since").nullable();
        // What this person chose for the dashboard (record 0004, Decision 25). Empty follows the browser.
        table.string("language").length(35).nullable();
        table.string("theme").length(10).nullable();
        table.timestamp("last_signed_in_at").nullable();
    });
    step.add_table("sessions", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        // Names a session in a list. It gives no access, unlike the token.
        table.uuid("id").primary();
        // The SHA-256 hash of the token as 64 hex digits, never the token itself.
        table.string("token_hash").length(64).unique();
        // Empty until someone signs in.
        table.uuid("person_id").nullable();
        table.string("signed_in_with").length(32).nullable();
        // Encrypted with AES-256-GCM.
        table.long_text("content");
        table.string("browser").length(20);
        table.string("system").length(20);
        // Always false: nothing reads it any more. A later release takes it away.
        table.boolean("needs_new_token");
        table.timestamp("started_at");
        table.timestamp("last_used_at");

        table.index("person_id");
        table.index("started_at");
        table.index("last_used_at");
    });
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
    step.add_table("second_steps", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("person_id").primary();
        table.timestamp("turned_on_at");
        // The authenticator app's secret, encrypted. Someone with a passkey may have no app.
        table.text("app_secret").nullable();
        // The half-minute of the last code that was used. Only later codes work.
        table.big_integer("app_last_code").nullable();
        table.timestamp("app_added_at").nullable();
        table.timestamp("app_last_used_at").nullable();
    });
    step.add_table("recovery_codes", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.uuid("person_id");
        // A keyed hash, which is worth nothing without the app's key.
        table.string("code_hash").length(64);
        table.timestamp("used_at").nullable();

        table.unique(["person_id", "code_hash"]);
    });
    step.add_table("rate_limits", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        // A keyed hash of the limit and who it's for. Addresses are only kept in the audit log.
        table.string("counted_for").length(64);
        table.timestamp("tried_at");

        table.index(["counted_for", "tried_at"]);
        table.index("tried_at");
    });
    step.add_table("audit_log", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        // Who did it. Only an ID, so an entry says nothing about a person who has left.
        table.uuid("person_id").nullable();
        // Such as `signed_in`. `crates/accounts/src/audit.rs` has them all.
        table.string("action").length(40);
        // What it was done to: a passkey, an invitation or a user.
        table.uuid("target_id").nullable();
        table.string("provider").length(32).nullable();
        // Removed after 30 days, long before the entry.
        table.string("ip_address").length(45).nullable();
        table.timestamp("happened_at");

        table.index(["person_id", "happened_at"]);
        table.index("happened_at");
    });
}
