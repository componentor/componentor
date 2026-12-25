//! Links that open something once (record 0001, Decision 77; record 0003, Decision 14): setting up the site,
//! signing in without a passkey, and invitations.
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("links", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        // `setup`, `sign_in` or `invitation`.
        table.string("purpose").length(20);
        // The SHA-256 hash of the code in the link as 64 hex digits, never the code itself.
        table.string("code_hash").length(64).unique();
        // Whom a sign-in link is for, and who sent an invitation.
        table.uuid("person_id").nullable();
        // Whom an invitation is for, and the role they get. An address can be invited once at a time.
        table.string("email").length(191).nullable().unique();
        table.string("role").length(64).nullable();
        table.timestamp("created_at");
        table.timestamp("expires_at");

        table.index(["purpose", "created_at"]);
        table.index("expires_at");
    });
}
