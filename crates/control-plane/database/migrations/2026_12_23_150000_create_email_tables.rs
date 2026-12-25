//! Emails that wait to be sent, and what we know about the addresses they go to (record 0007, Decisions 4 to 9).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("emails", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.uuid("person_id");
        table.string("address").length(320);
        // See `Kind` in `src/emails/outbox.rs`.
        table.string("kind").length(20);
        // What it's about, as JSON. Empty from the moment it's sent.
        table.text("content").nullable();
        // Whether every other email goes first.
        table.boolean("can_wait");
        table.timestamp("made_at");
        table.timestamp("send_at");
        // When we give up.
        table.timestamp("until");
        table.integer("tries").default(0);
        // The copy of the app that is sending it now, and until when nobody else may.
        table.uuid("claim").nullable();
        table.timestamp("claimed_until").nullable();
        table.timestamp("sent_at").nullable();

        table.index(["person_id", "address"]);
        table.index(["sent_at", "send_at"]);
    });
    step.add_table("former_addresses", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("person_id");
        table.string("address").length(320);
        table.timestamp("until");

        table.primary(["person_id", "address"]);
        table.index("until");
    });
    step.add_table("unreachable_addresses", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("person_id");
        table.string("address").length(320);
        table.timestamp("since");

        table.primary(["person_id", "address"]);
    });
    step.add_table("email_reports", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        // A hash of the supplier's ID for the piece of news.
        table.string("event").length(64).primary();
        table.timestamp("seen_at");

        table.index("seen_at");
    });
}
