//! Two copies of the app on one database (record 0001, Decision 76).

use std::path::Path;

use laravel::Application;
use laravel::crypt::{Cipher, Encrypter};
use laravel::db;
use laravel::foundation::ApplicationBuilder;
use laravel::str::uuid7;
use laravel::testing::MakesConsoleRequests;
use tokio::sync::OnceCell;

/// A database with all migrations done, and which of its tables have something in them.
struct Migrated {
    name: String,
    tables: Vec<(String, bool)>,
}

/// Migrating is most of what a test asks of MySQL and MariaDB, so it's done once in each program with tests, and every
/// test gets a copy. As with Laravel's own test databases, the next run makes it anew.
static MIGRATED: OnceCell<Migrated> = OnceCell::const_new();

/// Runs a test with two copies of the app on a new database, and removes the database after it.
/// `configure` makes a copy, with what the test needs, and `folder` is the app's own.
pub async fn with_two_copies(
    configure: impl Fn() -> ApplicationBuilder,
    folder: &'static str,
    test: impl AsyncFnOnce(&Application, &Application),
) -> laravel::Result<()> {
    let key = Encrypter::generate_key(Cipher::Aes256Gcm);
    with_keys([&key, &key], configure, folder, test).await
}

/// The same while `APP_KEY` is being replaced: each copy has its own key, and knows the other's as a previous one.
pub async fn with_a_key_each(
    configure: impl Fn() -> ApplicationBuilder,
    folder: &'static str,
    test: impl AsyncFnOnce(&Application, &Application),
) -> laravel::Result<()> {
    let [one, two] = [(); 2].map(|()| Encrypter::generate_key(Cipher::Aes256Gcm));
    with_keys([&one, &two], configure, folder, test).await
}

/// Runs a test with the URL of a new database that has all migrations, and removes the database after it.
pub async fn with_a_migrated_database(
    configure: impl Fn() -> ApplicationBuilder,
    folder: &'static str,
    test: impl AsyncFnOnce(&str),
) -> laravel::Result<()> {
    let key = Encrypter::generate_key(Cipher::Aes256Gcm);
    with_database([&key, &key], configure, folder, async |url, copy| {
        copy(url, &key, &key).command("migrate").await.assert_successful();
        test(url).await;
    })
    .await
}

async fn with_keys(
    [first, second]: [&str; 2],
    configure: impl Fn() -> ApplicationBuilder,
    folder: &'static str,
    test: impl AsyncFnOnce(&Application, &Application),
) -> laravel::Result<()> {
    with_database([first, second], configure, folder, async |url, copy| {
        let (one, two) = (copy(url, first, second), copy(url, second, first));
        // Also after a copy, if this test's app has more migrations than the first one.
        one.command("migrate").await.assert_successful();
        test(&one, &two).await;
    })
    .await
}

/// Gives the test the URL, and what makes a copy of the app from a URL, its key and the previous one.
async fn with_database(
    [first, second]: [&str; 2],
    configure: impl Fn() -> ApplicationBuilder,
    folder: &'static str,
    test: impl AsyncFnOnce(&str, &dyn Fn(&str, &str, &str) -> Application),
) -> laravel::Result<()> {
    let server = std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite::memory:".to_owned());
    let name = format!("copies_{}", uuid7().simple());
    let copy = |url: &str, key: &str, previous: &str| {
        configure()
            .for_testing(folder)
            .with_envs(super::USUAL)
            .with_envs([
                ("APP_ENV", "testing"),
                ("DB_CONNECTION", "default"),
                ("CACHE_STORE", "memory"),
            ])
            .with_env("APP_KEY", key)
            .with_env("APP_PREVIOUS_KEYS", previous)
            .with_env("DATABASE_URL", url)
            .create()
    };

    // For SQLite, a folder of its own, because an app keeps more beside its database.
    let own = std::env::temp_dir().join(&name);
    let on_a_server = !server.starts_with("sqlite");
    let on = |database: &str| {
        let (address, _) = server.rsplit_once('/').expect("the URL names a database");
        format!("{address}/{database}")
    };
    // The database that every server has. The one in the URL may not exist: tests get their own.
    let always_there = if server.starts_with("postgres") {
        "postgres"
    } else {
        "mysql"
    };
    let url = if on_a_server {
        let admin = copy(&on(always_there), first, second);
        admin
            .scope(async || run(format!("CREATE DATABASE {name}")).await)
            .await?;
        if always_there == "mysql" {
            let migrated = MIGRATED
                .get_or_try_init(async || {
                    let of = Path::new(folder).file_name().and_then(|name| name.to_str());
                    let of = of.expect("the app has a folder").replace('-', "_");
                    let name = format!("componentor_{of}_migrated");
                    admin
                        .scope(async || {
                            run(format!("DROP DATABASE IF EXISTS {name}")).await?;
                            run(format!("CREATE DATABASE {name}")).await
                        })
                        .await?;
                    let app = copy(&on(&name), first, second);
                    app.command("migrate").await.assert_successful();
                    let tables = app.scope(tables).await?;
                    Ok::<_, laravel::Error>(Migrated { name, tables })
                })
                .await?;
            admin
                .scope(async || {
                    for (table, has_rows) in &migrated.tables {
                        let from = format!("{}.`{table}`", migrated.name);
                        run(format!("CREATE TABLE {name}.`{table}` LIKE {from}")).await?;
                        if *has_rows {
                            run(format!("INSERT INTO {name}.`{table}` SELECT * FROM {from}")).await?;
                        }
                    }
                    Ok::<_, laravel::Error>(())
                })
                .await?;
        }
        on(&name)
    } else {
        std::fs::create_dir(&own)?;
        format!("sqlite://{}/database.sqlite?mode=rwc", own.display())
    };

    test(&url, &copy).await;

    if on_a_server {
        let force = if server.starts_with("postgres") {
            " WITH (FORCE)"
        } else {
            ""
        };
        copy(&on(always_there), first, second)
            .scope(async || run(format!("DROP DATABASE {name}{force}")).await)
            .await?;
    } else {
        let _ = std::fs::remove_dir_all(own);
    }
    Ok(())
}

/// The tables of the app that this is called in, and whether each has something in it.
async fn tables() -> laravel::Result<Vec<(String, bool)>> {
    let db = laravel::resolve::<db::DatabaseManager>().await?.default_connection()?;
    let mut tables = Vec::new();
    for table in db.schema().tables().await? {
        let has_rows = db.table(table.name.as_str()).exists().await?;
        tables.push((table.name, has_rows));
    }
    Ok(tables)
}

/// Run SQL as it is, on the database of the app that this is called in.
pub async fn run(sql: String) -> laravel::Result<()> {
    laravel::resolve::<db::DatabaseManager>()
        .await?
        .default_connection()?
        .query(db::AssertSqlSafe(sql))
        .unprepared()
        .await?;
    Ok(())
}
