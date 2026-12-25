//! An appeal keeps a name that staff released from everyone else until it's answered (record 0003, Decision 51).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    // The case whose appeal waits. Empty again when it's answered.
    step.add_column("site_names", "appealed_in", |table| {
        table.uuid("appealed_in").nullable();
    });
}
