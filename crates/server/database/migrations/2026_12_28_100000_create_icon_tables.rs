//! The icon sets of a site, and the icons in them (record 0014).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    // The columns every record table has, as in `create_menus_tables`.
    step.add_table("icon_sets", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.big_integer("version");
        table.jsonb("clocks");
        table.string("name").length(100);
        // How many it has.
        table.big_integer("icons");
        table.timestamp("created_at");
        table.timestamp("updated_at");
    });
    step.add_table("icons", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.big_integer("version");
        table.jsonb("clocks");
        table.uuid("set_id");
        table.string("name").length(100);
        // What it's made of, and never the file that somebody sent.
        table.jsonb("drawing");
        table.timestamp("created_at");
        table.timestamp("updated_at");

        table.unique(["set_id", "name"]);
    });
}
