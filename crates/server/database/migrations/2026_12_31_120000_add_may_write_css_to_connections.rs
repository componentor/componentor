//! Whether an AI tool may write CSS (record 0005, decision 40). Nobody has allowed it to those that are connected already,
//! nor to any that an older version connects, which doesn't know the column.
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_column("connections", "may_write_css", |table| {
        table.boolean("may_write_css").default(false);
    });
}
