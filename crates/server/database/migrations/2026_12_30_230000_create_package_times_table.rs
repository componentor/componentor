//! When plugins do something by themselves (record 0019, Decision 29).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("package_times", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.string("slug").length(64);
        table.string("name").length(64);
        table.timestamp("next_at");
        // One copy of the site is doing it now.
        table.uuid("held_by").nullable();
        table.timestamp("held_until").nullable();

        table.primary(["slug", "name"]);
    });
}
