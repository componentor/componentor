//! Who has turned two-factor sign-in on: everyone with a row here (record 0003, Decisions 12 and 43).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("second_steps", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("person_id").primary();
        table.timestamp("turned_on_at");
        // The authenticator app's secret, encrypted. Someone with a passkey may have no app.
        table.text("app_secret").nullable();
        // The half-minute of the last code that was used. Only later codes work.
        table.big_integer("app_last_code").nullable();
        table.timestamp("app_added_at").nullable();
        table.timestamp("app_last_used_at").nullable();
    });
}
