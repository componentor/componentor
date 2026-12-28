//! Menus, and where each shows (record 0013).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    // The columns every record table has: a UUIDv7 id made by the core, a version for optimistic
    // concurrency, per-field sync clocks, and two times (record 0002, decisions 1, 4, 10, 15).
    // No foreign keys: a replica may hold only part of a site and receive rows in any order.
    step.add_table("menus", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.big_integer("version");
        table.jsonb("clocks");
        // Only people who work on the site see it.
        table.string("name").length(255);
        // The tree of items that people work on, and the one that visitors get.
        table.jsonb("items");
        table.jsonb("live");
        table.timestamp("published_at").nullable();
        table.timestamp("trashed_at").nullable();
        table.timestamp("created_at");
        table.timestamp("updated_at");
    });
    step.add_table("menu_locations", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.big_integer("version");
        table.jsonb("clocks");
        // Such as `header`. A theme declares its own.
        table.string("location").length(64);
        // Empty for every language that has no row of its own.
        table.string("language").length(35);
        // `menu`, `nothing`, or `usual` as if there were no row.
        table.string("shows").length(16);
        table.uuid("menu_id").nullable();
        table.timestamp("created_at");
        table.timestamp("updated_at");

        table.unique(["location", "language"]);
        table.index("menu_id");
    });
}
