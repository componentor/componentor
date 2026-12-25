//! The capabilities each role grants, with the familiar names (record 0002, decision 5).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("role_capabilities", |table| {
        // The columns every record table has: a UUIDv7 id made by the core, a version for optimistic
        // concurrency, per-field sync clocks, and two times (record 0002, decisions 1, 4, 10, 15).
        // No foreign keys: a replica may hold only part of a site and receive rows in any order.
        // The binary collation makes MySQL and MariaDB compare text exactly, like the others.
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.big_integer("version");
        table.jsonb("clocks");
        table.uuid("role_id");
        table.string("capability").length(191);
        table.timestamp("created_at");
        table.timestamp("updated_at");

        table.unique(["role_id", "capability"]);
    });
}
