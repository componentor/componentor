//! Whether an AI tool may upload pictures (record 0009, decision 22). Nobody has allowed it to those that are connected
//! already, nor to any that an older version connects, which doesn't know the column.
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_column("connections", "may_upload", |table| {
        table.boolean("may_upload").default(false);
    });
}
