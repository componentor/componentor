//! What people have kept of the changes that AI tools made to an entry. The rest is marked in the editor
//! (record 0006, decision 17).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("kept_changes", |table| {
        // The columns every record table has (record 0002, decisions 1, 4, 10, 15).
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        // The id of the entry, so an entry has one at most.
        table.uuid("id").primary();
        table.big_integer("version");
        table.jsonb("clocks");
        // The clock of the last change up to which everything is kept, or nothing.
        table.string("everything_until").length(64);
        // For single places on the page: the clock of the last change that is kept there.
        table.jsonb("places");
        table.timestamp("created_at");
        table.timestamp("updated_at");
    });
}
