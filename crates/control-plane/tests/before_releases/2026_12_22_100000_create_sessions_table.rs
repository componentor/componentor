//! Signed-in browsers (record 0003, Decisions 12, 18 and 19).
use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("sessions", |table| {
            // The binary collation makes MySQL and MariaDB compare text exactly, like the others.
            table.charset("utf8mb4");
            table.collation("utf8mb4_bin");
            // Names a session in a list. It gives no access, unlike the token.
            table.uuid("id").primary();
            // The SHA-256 hash of the token as 64 hex digits, never the token itself.
            table.string("token_hash").length(64).unique();
            // Empty until someone signs in. The people table comes in a later migration.
            table.uuid("person_id").nullable();
            // The sign-in provider's key. Any text, because providers can be added (0001, Decision 75).
            table.string("signed_in_with").length(32).nullable();
            // Encrypted with AES-256-GCM.
            table.long_text("content");
            table.string("browser").length(20);
            table.string("system").length(20);
            // Someone else changed what this person may do, so the next request gets a new token.
            table.boolean("needs_new_token");
            table.timestamp("started_at");
            table.timestamp("last_used_at");

            table.index("person_id");
            table.index("started_at");
            table.index("last_used_at");
        })
        .await
}
