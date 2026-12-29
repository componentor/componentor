//! This app's migrations, as a deployment runs them.

use std::process::{Command, Stdio};

use app::migrations::CONTROL_PLANE;
use componentor_migrations::testing::{assert_goes_both_ways, connect, execute, fill, rows, schema, with_database};
use componentor_migrations::{Migrator, State};
use laravel::Application;
use laravel::db::Connection;
use laravel::testing::prelude::*;

// The migration as Laravel ran it until our own migrations took over, in production too. It never
// changes again.
laravel::db::migrations!(fn before_releases = "tests/before_releases");

const PROGRAM: &str = env!("CARGO_BIN_EXE_componentor-control-plane");

/// The real program on a database, as a new container starts it.
fn program(url: &str, arguments: &[&str]) -> Command {
    let mut command = Command::new(PROGRAM);
    command
        .args(arguments)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .envs([
            ("APP_ENV", "production"),
            ("APP_KEY", "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="),
            ("APP_CIPHER", "aes-256-gcm"),
            ("LOG_CHANNEL", "stderr"),
            ("DB_CONNECTION", "default"),
            ("SERVER_PORT", "0"),
            ("DATABASE_URL", url),
        ]);
    command
}

/// Runs it to its end, and returns whether it succeeded with everything it said.
fn run(url: &str, arguments: &[&str]) -> (bool, String) {
    let done = program(url, arguments).output().unwrap();
    let said = [done.stdout, done.stderr].concat();
    (done.status.success(), String::from_utf8(said).unwrap())
}

/// The app as it was, with Laravel's own `migrate`.
fn old_app(url: &str) -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "production"),
            ("DB_CONNECTION", "default"),
            ("DATABASE_URL", url),
        ])
        .with_migrations(before_releases())
        .create()
}

async fn laravels_records(db: &Connection) -> Vec<String> {
    db.table("migrations").order_by("id").pluck("migration").await.unwrap()
}

#[tokio::test]
async fn every_migration_goes_both_ways() {
    with_database(async |url| assert_goes_both_ways(&connect(url), &CONTROL_PLANE).await).await;
}

/// The version that asked one member at a time must be able to use the new database: it still runs while the new one
/// starts, and it's the way back from it (`docs/migrations.md`, "Add first, remove later").
#[tokio::test]
async fn the_search_for_an_owner_only_adds_to_the_tables_before_it() {
    with_database(async |url| {
        let there_and_on = CONTROL_PLANE.with_a_release_from("2026_12_23_190000_create_owner_searches_tables");
        let db = connect(url);
        let migrator = Migrator::new(db.clone(), there_and_on);
        migrator
            .forward(Some("0.1.0".parse().unwrap()), &mut |_| ())
            .await
            .unwrap();
        fill(&db, 10).await;
        let (before, rows_before) = (schema(&db).await, rows(&db).await);
        assert!(before.contains_key("ownership_offers"));
        migrator.forward(None, &mut |_| ()).await.unwrap();
        let (after, rows_after) = (schema(&db).await, rows(&db).await);
        for (table, columns) in &before {
            if table == "site_names" {
                // Hosted sites add one column to it, which has a value of its own when nobody gives it one.
                let new = after[table].iter().filter(|column| !columns.contains(column));
                let new: Vec<_> = new.collect();
                assert!(new.len() == 1 && new[0].contains("\"had_site\""), "{new:?}");
                assert_eq!(rows_after[table].len(), rows_before[table].len());
                continue;
            }
            if table == "people" {
                // The notices from Apple add one, which is empty until somebody's only login is deleted there.
                let new = after[table].iter().filter(|column| !columns.contains(column));
                let new: Vec<_> = new.collect();
                assert!(
                    new.len() == 1 && new[0].contains("\"no_way_in_since\"") && new[0].contains("nullable: true"),
                    "{new:?}"
                );
                assert_eq!(rows_after[table].len(), rows_before[table].len());
                continue;
            }
            assert_eq!(after.get(table), Some(columns), "{table}");
            assert_eq!(rows_after[table], rows_before[table], "{table}");
        }
        let new: Vec<&String> = after.keys().filter(|table| !before.contains_key(*table)).collect();
        let later = [
            "apple_notices",
            "hosted_sites",
            "installation_days",
            "installations",
            "pending_sign_ins",
            "site_sign_ins",
        ];
        let new: Vec<&String> = new
            .into_iter()
            .filter(|table| !later.contains(&table.as_str()))
            .collect();
        assert_eq!(new, ["owner_refusals", "owner_searches"]);
    })
    .await;
}

#[test]
fn every_migration_file_is_in_the_list() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/database/migrations");
    assert_eq!(CONTROL_PLANE.unlisted(folder).unwrap(), [""; 0]);
}

/// The first deployment with our own migrations: the table is there, Laravel has recorded it, and the
/// container runs the same command as always.
#[tokio::test]
async fn it_takes_over_what_laravel_ran_without_touching_a_row() {
    with_database(async |url| {
        old_app(url).command("migrate --force").await.assert_successful();
        let db = connect(url);
        fill(&db, 10).await;
        let before = (schema(&db).await, rows(&db).await);
        assert_eq!(before.1["sessions"].len(), 2);
        let recorded = laravels_records(&db).await;
        assert_eq!(recorded, ["2026_12_22_100000_create_sessions_table"]);

        // The table that was there stays as it is, and the newer ones come next to it.
        let (worked, said) = run(url, &["migrate", "--force"]);
        assert!(worked && !said.contains("create_sessions_table"), "{said}");
        let after = (schema(&db).await, rows(&db).await);
        assert_eq!(after.0["sessions"], before.0["sessions"]);
        assert_eq!(after.1["sessions"], before.1["sessions"]);
        assert!(
            after
                .1
                .iter()
                .all(|(table, rows)| table == "sessions" || rows.is_empty())
        );

        for _ in 0..2 {
            let (worked, said) = run(url, &["migrate", "--force"]);
            assert!(worked && said.contains("No pending migrations found."), "{said}");
            assert_eq!((schema(&db).await, rows(&db).await), after);
            assert_eq!(laravels_records(&db).await, recorded);
            let status = Migrator::new(db.clone(), &CONTROL_PLANE).status().await.unwrap();
            assert!(
                status.iter().all(|migration| migration.state == State::Done),
                "{status:?}"
            );
        }

        // The version before this one can be put back.
        old_app(url).command("migrate --force").await.assert_successful();
        assert_eq!((schema(&db).await, rows(&db).await), after);

        // A new installation gets the same tables.
        with_database(async |url| {
            let (worked, said) = run(url, &["migrate", "--force"]);
            assert!(worked, "{said}");
            assert_eq!(schema(&connect(url)).await, after.0);
        })
        .await;
    })
    .await;
}

/// A deployment that starts several copies on a server without the database.
#[tokio::test]
async fn copies_that_start_together_create_the_database_and_migrate_once() {
    with_database(async |url| {
        if url.starts_with("sqlite") {
            // The file is the database, and doesn't exist yet either.
        } else {
            let db = connect(url);
            let name = url.rsplit_once('/').unwrap().1;
            if url.starts_with("postgres") {
                let (address, _) = url.rsplit_once('/').unwrap();
                db.close().await;
                execute(
                    &connect(&format!("{address}/postgres")),
                    format!("DROP DATABASE {name}"),
                )
                .await;
            } else {
                execute(&db, format!("DROP DATABASE {name}")).await;
                db.close().await;
            }
        }
        let copies: Vec<_> = (0..4)
            .map(|_| program(url, &["migrate", "--force"]).spawn().unwrap())
            .collect();
        let mut ran = 0;
        for copy in copies {
            let done = copy.wait_with_output().unwrap();
            let said = String::from_utf8(done.stderr).unwrap();
            assert!(done.status.success(), "{said}");
            ran += usize::from(said.contains("migrations ran."));
        }
        assert_eq!(ran, 1);
        assert_eq!(connect(url).table("sessions").count().await.unwrap(), 0);
    })
    .await;
}

/// The way back after a bad release, and the refusal of the version that is too old by then.
#[tokio::test]
async fn it_refuses_to_start_on_a_database_that_is_too_new() {
    with_database(async |url| {
        let (worked, said) = run(url, &["migrate", "--force"]);
        assert!(worked, "{said}");
        let db = connect(url);
        let from_the_future = "INSERT INTO migration_steps \
             (sequence, name, release, usable_from, operations, finished, underway) \
             VALUES ('control-plane', '2030_01_01_000000_future', '9.1.0', '9.0.0', 1, 1, FALSE)";
        let quoted = if url.starts_with("mysql") {
            from_the_future.replace(" release,", " `release`,")
        } else {
            from_the_future.into()
        };
        execute(&db, quoted).await;

        for arguments in [&["serve"][..], &["migrate", "--force"]] {
            let (worked, said) = run(url, arguments);
            assert!(!worked, "{arguments:?} should have refused");
            assert!(said.contains("version 9.1.0 has changed the database"), "{said}");
            assert!(said.contains("Start a newer version, or run `migrate:back"), "{said}");
        }
    })
    .await;
}
