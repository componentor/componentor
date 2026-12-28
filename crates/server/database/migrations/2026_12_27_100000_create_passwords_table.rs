//! The passwords of those who chose one (record 0001, Decision 66). A table of its own, so that nothing that reads people
//! reads these too.
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("passwords", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        // Another one for each new password. So it says whether a password is still the same, also when its hash was
        // made again with higher costs.
        table.uuid("id").primary();
        table.uuid("person_id").unique();
        // Argon2id, in the format of the Password Hashing Competition, which names its own costs.
        table.string("hash").length(255);
        table.timestamp("changed_at");
        table.timestamp("last_used_at").nullable();
    });
}
