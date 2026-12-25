//! Componentor's own staff (record 0003, Decisions 12 and 49).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("staff", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.uuid("person_id");
        // Who ran the command on the server, in their own words.
        table.string("added_by").length(100);
        table.timestamp("added_at");
        table.string("removed_by").length(100).nullable();
        // Whoever comes back later gets a new row.
        table.timestamp("removed_at").nullable();

        table.index("person_id");
        table.index("removed_at");
    });
}
