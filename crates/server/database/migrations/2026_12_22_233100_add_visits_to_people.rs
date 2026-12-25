//! When someone was last in the dashboard, so that it can say what AI tools did since (record 0006, decision 5).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    // The last page they opened, and the last one of the visit before this one. Both are empty for whoever hasn't
    // been here since these were added.
    for name in ["last_there_at", "away_since"] {
        step.add_column("people", name, move |table| {
            table.timestamp(name).nullable();
        });
    }
}
