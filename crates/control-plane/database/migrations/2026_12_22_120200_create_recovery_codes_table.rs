//! Codes for when the phone is lost (record 0003, Decisions 12 and 43).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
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
}
