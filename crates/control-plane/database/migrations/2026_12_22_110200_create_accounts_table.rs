//! What owns things: one person's account, or later an organization (record 0003, Decision 12).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("accounts", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        // `personal`, or later `organization`.
        table.string("kind").length(20);
        table.string("name").length(200);
        table.timestamp("created_at");
    });
}
