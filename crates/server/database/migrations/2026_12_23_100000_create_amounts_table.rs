//! How much each person and their AI tools have asked of the site lately: a row for each short period.
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("amounts", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("person_id");
        // What is counted, such as `calls` or `written`.
        table.string("what").length(32);
        // When the period began, in seconds since 1970.
        table.big_integer("since");
        table.big_integer("amount");

        table.primary(["person_id", "what", "since"]);
        table.index("since");
    });
}
