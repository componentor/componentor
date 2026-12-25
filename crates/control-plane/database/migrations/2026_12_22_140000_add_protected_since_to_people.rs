//! Since when an account is protected by more than a login (record 0003, Decision 44).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_column("people", "protected_since", |table| {
        // When someone without a passkey and a second step got their first one. Empty while there is none,
        // and for those who had one before this column.
        table.timestamp("protected_since").nullable();
    });
}
