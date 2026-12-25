//! History says which tool a change was made through, which person an AI tool acted for, and what was done to
//! the entry, such as `publish` (record 0006, decisions 17 to 19).
//!
//! The columns may be NULL, because older changes don't say.
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    for name in ["revisions", "changes"] {
        step.add_column(name, "acts_for", |table| {
            table.uuid("acts_for").nullable();
        });
        step.add_column(name, "tool", |table| {
            table.string("tool").length(64).nullable();
        });
        step.add_column(name, "action", |table| {
            table.string("action").length(32).nullable();
        });
    }
    // What one tool did lately, to undo a session.
    step.add_index("changes", ["actor_kind", "actor_id", "seq"]);
}
