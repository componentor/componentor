//! Two copies of the app on one database (record 0001, Decision 76).

use laravel::Application;
use laravel::foundation::ApplicationBuilder;

pub use componentor_accounts::testing::copies::run;

/// Runs a test with two copies of the app on a new database, and removes the database after it.
/// `configure` adds what the test needs to each copy.
pub async fn with_two_copies(
    configure: impl Fn(ApplicationBuilder) -> ApplicationBuilder,
    test: impl AsyncFnOnce(&Application, &Application),
) -> laravel::Result<()> {
    let copy = || configure(app::configure());
    componentor_accounts::testing::copies::with_two_copies(copy, env!("CARGO_MANIFEST_DIR"), test).await
}

/// The same while `APP_KEY` is being replaced: each copy has its own key, and knows the other's too.
pub async fn with_a_key_each(
    configure: impl Fn(ApplicationBuilder) -> ApplicationBuilder,
    test: impl AsyncFnOnce(&Application, &Application),
) -> laravel::Result<()> {
    let copy = || configure(app::configure());
    componentor_accounts::testing::copies::with_a_key_each(copy, env!("CARGO_MANIFEST_DIR"), test).await
}
