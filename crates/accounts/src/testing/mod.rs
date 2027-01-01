//! What the tests of the apps share. A device with passkeys and the pages are there only with the feature
//! `testing`, so no app that people run can hold them.

#[cfg(feature = "testing")]
pub mod copies;
#[cfg(feature = "testing")]
pub mod device;
#[cfg(feature = "testing")]
pub mod pages;
#[cfg(feature = "testing")]
pub mod tries;

use std::sync::{Arc, OnceLock};
use std::thread;

use laravel::container::{Container, Registrar};
use laravel::db::{DatabaseManager, Driver};
use laravel::foundation::{ApplicationBuilder, ServiceProvider};
use laravel::task;
use laravel::time::ToSpan;

/// A developer's own `.env` is read in tests too, so what it may hold has its usual value there.
const USUAL: [(&str, &str); 2] = [("APP_URL", "http://localhost"), ("TRUSTED_PROXIES", "")];

/// Makes an app one for tests, against the database in `DATABASE_URL`. `folder` is the app's own, and `name`
/// keeps its databases apart from those of the others. CI runs every test on PostgreSQL, MySQL, MariaDB and
/// SQLite.
pub fn prepare(app: ApplicationBuilder, folder: &'static str, name: &str) -> ApplicationBuilder {
    let app = match std::env::var("DATABASE_URL") {
        Ok(url) => app.with_env("DATABASE_URL", own_database(url, name)),
        Err(_) => app,
    };
    app.for_testing(folder)
        .with_envs(USUAL)
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "true"),
            ("BROADCAST_CONNECTION", "discard"),
            ("CACHE_STORE", "memory"),
            ("MAIL_MAILER", "log"),
            ("QUEUE_CONNECTION", "sync"),
        ])
        .refresh_database()
        .with_providers(|providers| {
            providers.add(CleanEnd);
        })
}

/// The tests of every app get the same `DATABASE_URL`. Laravel makes the test databases from its name, and an
/// app that finds another one's builds them again. So each app has a name of its own. SQLite's files are in
/// each app's own folder already.
fn own_database(url: String, app: &str) -> String {
    let end = url.find('?').unwrap_or(url.len());
    let (name, options) = url.split_at(end);
    if url.starts_with("sqlite") || name.ends_with(&format!("_{app}")) {
        url
    } else {
        format!("{name}_{app}{options}")
    }
}

/// Tests take turns with a few databases. Laravel passes one on before SQLite has undone the last
/// test in it, and then the next test may fail at once with "database is locked". So the end of a test
/// waits until its database is closed. The servers don't need it: there, the next test waits.
#[derive(Debug)]
pub struct CleanEnd;

#[derive(Default)]
struct InUse(OnceLock<Arc<DatabaseManager>>);

impl ServiceProvider for CleanEnd {
    fn register(&self, app: &mut Registrar) {
        app.instance(InUse::default());
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let _ = app.resolve::<InUse>().await?.0.set(app.resolve().await?);
        Ok(())
    }
}

impl Drop for InUse {
    fn drop(&mut self) {
        // The next test gets the database when the last `DatabaseManager` is gone: keep this one.
        let databases = self.0.take();
        let Some(connection) = databases
            .as_ref()
            .and_then(|databases| databases.default_connection().ok())
        else {
            return;
        };
        if connection.driver() != Driver::Sqlite {
            return;
        }
        // The test's own runtime is busy dropping this.
        let closing = thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
            runtime.map(|runtime| runtime.block_on(async { task::timeout(5.seconds(), connection.close()).await }))
        });
        let _ = closing.join();
    }
}
