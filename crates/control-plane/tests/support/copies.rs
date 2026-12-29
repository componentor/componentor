//! Two copies of the app on one database (record 0001, Decision 76).

use componentor_accounts::people;
use laravel::Application;
use laravel::db;
use laravel::foundation::ApplicationBuilder;
use laravel::str::Uuid;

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

/// Delete an account like the app does: with the person's lock, in one transaction that is tried again if the
/// database stops it because someone else is changing the same rows.
pub async fn delete_account(person: Uuid) {
    db::transaction_with_attempts(people::TRIES, async |_| {
        people::lock(person).await?;
        app::people::delete(person).await
    })
    .await
    .unwrap();
}
