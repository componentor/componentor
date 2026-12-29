use componentor_email::{Supplier, Suppliers};
use laravel::Application;
use laravel::foundation::ApplicationBuilder;

/// A fresh application for tests, against the database in `DATABASE_URL`. CI runs every test on
/// PostgreSQL, MySQL, MariaDB and SQLite.
pub fn create() -> Application {
    configure().create()
}

pub fn configure() -> ApplicationBuilder {
    prepare(crate::configure())
}

/// Makes any version of the app one for tests.
pub fn prepare(app: ApplicationBuilder) -> ApplicationBuilder {
    // A developer's own `.env` is read too, so what it may hold has its usual value here.
    let app = componentor_accounts::testing::prepare(app, env!("CARGO_MANIFEST_DIR"), "control_plane");
    // Also the keys, so that no test can reach a real supplier.
    let suppliers = Suppliers::ours();
    let email = suppliers.iter().flat_map(Supplier::settings);
    let app = email.fold(app, |app, setting| {
        app.with_env(format!("EMAIL_{}", setting.key.to_uppercase()), "")
    });
    app.with_envs([
        ("APPLE_CLIENT_ID", ""),
        ("APPLE_KEY_ID", ""),
        ("APPLE_PRIVATE_KEY", ""),
        ("APPLE_TEAM_ID", ""),
        ("DELETED_ACCOUNTS_DIR", ""),
        ("EMAIL_SUPPLIER", ""),
        ("GITHUB_CLIENT_ID", ""),
        ("GITHUB_CLIENT_SECRET", ""),
        ("GOOGLE_ANALYTICS_ID", ""),
        ("GOOGLE_CLIENT_ID", ""),
        ("GOOGLE_CLIENT_SECRET", ""),
        ("HOSTING_KEY", ""),
        ("HOSTING_KEY_BEFORE", ""),
        ("HOSTING_PEOPLE", ""),
    ])
}
