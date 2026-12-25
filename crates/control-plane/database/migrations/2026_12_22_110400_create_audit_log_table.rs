//! Who did what, when and to what (record 0003, Decisions 12, 15 and 29).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("audit_log", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        // Who did it. Only an ID, so an entry says nothing about a person who has left.
        table.uuid("person_id").nullable();
        // Such as `signed_in`. `src/audit.rs` has them all.
        table.string("action").length(40);
        // What it was done to: a login, an account or a person.
        table.uuid("target_id").nullable();
        table.string("provider").length(32).nullable();
        // Removed after 30 days, long before the entry.
        table.string("ip_address").length(45).nullable();
        table.timestamp("happened_at");

        table.index(["person_id", "happened_at"]);
        table.index("happened_at");
    });
}
