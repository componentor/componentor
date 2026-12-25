//! The roles each user holds. A user may hold several (record 0002, decision 4).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("user_roles", |table| {
        // The columns every record table has: a UUIDv7 id made by the core, a version for optimistic
        // concurrency, per-field sync clocks, and two times (record 0002, decisions 1, 4, 10, 15).
        // No foreign keys: a replica may hold only part of a site and receive rows in any order.
        // The binary collation makes MySQL and MariaDB compare text exactly, like the others.
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.big_integer("version");
        table.jsonb("clocks");
        table.uuid("user_id");
        table.uuid("role_id");
        table.timestamp("created_at");
        table.timestamp("updated_at");

        table.unique(["user_id", "role_id"]);
        table.index("role_id");
    });
}
