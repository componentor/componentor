//! Programs that use the site's API over a connection, and whether one may use what plugins have there (record 0019, Decision
//! 21). Every connection from before is an AI tool's, and opens nothing in the API.
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_column("connections", "is_for_api", |table| {
        table.boolean("is_for_api").default(false);
    });
    step.add_column("connections", "may_use_plugins", |table| {
        table.boolean("may_use_plugins").default(false);
    });
}
