//! When an account will be deleted, because its owner asked for it (record 0003, Decision 30).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_column("people", "delete_at", |table| {
        // Empty when nobody has asked.
        table.timestamp("delete_at").nullable();
    });
}
