//! Which terms each person has accepted, and when (record 0003, build step 11).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("accepted_terms", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("person_id");
        // `TERMS_VERSION` in `src/legal.rs` at that time. Earlier versions stay, one row for each.
        table.string("version").length(40);
        table.timestamp("accepted_at");

        table.primary(["person_id", "version"]);
    });
}
