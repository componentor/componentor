//! The app for these tests, with the same tables as a site.

pub use componentor_accounts::testing::pages::*;

use componentor_accounts::Accounts;
use componentor_migrations::{Migration, Migrations, Releases, Sequence};
use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel::http::MiddlewareGroup;

#[path = "../../../server/database/migrations/2026_12_22_230000_create_sign_in_tables.rs"]
mod tables;

static TABLES: Sequence = Sequence::new(
    "accounts",
    env!("CARGO_PKG_VERSION"),
    &[Releases::new(
        "0.1.0",
        &[],
        &[Migration::new(
            "2026_12_22_230000_create_sign_in_tables.rs",
            tables::change,
        )],
    )],
);

laravel::db::migrations!(fn laravel_migrations = "tests/migrations");

pub const COOKIE: &str = "tests_session";

pub fn plain() -> ApplicationBuilder {
    let app = Application::configure()
        .with_providers(|providers| {
            providers.add(Accounts {
                cookie: COOKIE,
                listener: None,
                other_proof: None,
            });
            providers.add(Migrations::of(&TABLES));
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| *web = MiddlewareGroup::new());
        })
        .with_migrations(laravel_migrations());
    with_test_routes(app)
}

pub fn configure() -> ApplicationBuilder {
    componentor_accounts::testing::prepare(plain(), env!("CARGO_MANIFEST_DIR"), "accounts")
}

pub fn create() -> Application {
    configure().create()
}
