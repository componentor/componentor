//! Which sessions of a person still count (record 0003, Decision 18).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_column("people", "session_round", |table| {
        // It goes up when every other browser is signed out. A session of an earlier round is over.
        table.big_integer("session_round").default(0);
    });
}
