//! Notices to everyone who has an account, and who has closed which (record 0007, Decisions 10 and 11).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("notices", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.string("title").length(200);
        table.text("text");
        // An address on this site, or one that starts with `https://`.
        table.string("link").length(500).nullable();
        // Where it says what has changed. Only for new terms.
        table.string("changes_link").length(500).nullable();
        // When new terms start to apply. Empty for any other notice.
        table.timestamp("applies_at").nullable();
        table.string("made_by").length(100);
        table.timestamp("made_at");

        table.index("made_at");
    });
    step.add_table("closed_notices", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("notice_id");
        table.uuid("person_id");
        table.timestamp("closed_at");

        table.primary(["notice_id", "person_id"]);
        table.index("person_id");
    });
}
