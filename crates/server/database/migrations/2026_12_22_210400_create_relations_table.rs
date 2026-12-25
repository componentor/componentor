//! What the relation fields of every entry point at, kept by the core with each save (record 0002,
//! decision 4).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("relations", |table| {
        // The columns every record table has: a UUIDv7 id made by the core, a version for optimistic
        // concurrency, per-field sync clocks, and two times (record 0002, decisions 1, 4, 10, 15).
        // No foreign keys: a replica may hold only part of a site and receive rows in any order.
        // The binary collation makes MySQL and MariaDB compare text exactly, like the others.
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.big_integer("version");
        table.jsonb("clocks");
        table.string("from_kind").length(32);
        table.uuid("from_id");
        // The field, with the ones it's inside, such as `ingredients.product`.
        table.string("field").length(600);
        table.string("to_kind").length(32);
        table.uuid("to_id");
        table.big_integer("position");
        table.timestamp("created_at");
        table.timestamp("updated_at");

        table.unique(["from_kind", "from_id", "field", "to_id"]);
        table.index(["to_kind", "to_id"]);
    });
}
