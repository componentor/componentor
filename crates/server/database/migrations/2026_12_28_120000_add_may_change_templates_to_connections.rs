//! Whether an AI tool may work on templates (record 0005, step 6). Nobody has allowed it to those that are connected
//! already, nor to any that an older version connects, which doesn't know the column.
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_column("connections", "may_change_templates", |table| {
        table.boolean("may_change_templates").default(false);
    });
}
