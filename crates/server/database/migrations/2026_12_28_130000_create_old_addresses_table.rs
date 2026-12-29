//! Where entries were on the site, so that their old addresses lead to them (record 0016). Each row is one place: a last
//! part, under a parent. An entry that never moved has none.
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("old_addresses", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.uuid("entry_id");
        table.string("type").length(20);
        table.string("language").length(35);
        table.uuid("parent_id").nullable();
        table.string("slug").length(200);
        // Another one is or was there since. Then it only says which pages were under it.
        table.boolean("taken");
        table.timestamp("left_at");

        table.index(["type", "language", "slug"]);
        table.index("entry_id");
        table.index("parent_id");
    });
}
