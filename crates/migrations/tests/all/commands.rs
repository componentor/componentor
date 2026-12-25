//! The commands and the check at the start, in an app.

use crate::support::*;
use componentor_migrations::testing::{connect, execute, fill, pass_days, rows, schema, with_database};
use componentor_migrations::{Migrations, Migrator, Sequence};
use laravel::Application;
use laravel::testing::prelude::*;

fn app(url: &str, sequence: &'static Sequence) -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("DB_CONNECTION", "default"),
            ("DATABASE_URL", url),
        ])
        .with_providers(|providers| {
            providers.add(Migrations::of(sequence));
        })
        .create()
}

#[tokio::test]
async fn the_commands_show_a_plan_run_it_and_go_back() {
    with_database(async |url| {
        let app = app(url, &BLOG);
        let db = connect(url);

        app.command("migrate --plan")
            .await
            .assert_successful()
            .assert_error_output_contains("These migrations run, in this order:")
            .assert_output_contains("1. 1_posts (0.1.0)")
            .assert_output_contains("5. 4_links (0.4.0)");
        assert_eq!(db.schema().tables().await.unwrap(), []);
        app.command("migrate --to 0.1.0")
            .await
            .assert_successful()
            .assert_error_output_contains("2 migrations ran.");
        app.command("migrate")
            .await
            .assert_successful()
            .assert_error_output_contains("3 migrations ran.");
        app.command("migrate")
            .await
            .assert_successful()
            .assert_error_output_contains("No pending migrations found.");

        fill(&db, 10).await;
        let before = (schema(&db).await, rows(&db).await);
        app.command("migrate:back 0.1.0 --plan")
            .await
            .assert_successful()
            .assert_error_output_contains("What they added is set aside for 30 days:")
            .assert_output_contains("1. 4_links (0.4.0)")
            .assert_output_contains("3. 2_subtitle (0.2.0)")
            .assert_output_missing("1_posts");
        assert_eq!((schema(&db).await, rows(&db).await), before);
        app.command("migrate:back 0.1.0")
            .await
            .assert_successful()
            .assert_error_output_contains("3 migrations undone. The database fits version 0.1.0.");
        let status = app.command("migrate:status").await;
        status.assert_successful();
        let line = |name: &str| {
            status
                .output()
                .lines()
                .find(|line| line.contains(name))
                .unwrap()
                .to_owned()
        };
        assert!(line("1_posts").contains("ran") && line("1_posts").contains("0.1.0"));
        assert!(line("4_links").contains("pending"));
        assert!(line("table links").contains("4_links"));
        let day = line("column posts.subtitle");
        let day = day
            .split_whitespace()
            .find(|word| word.starts_with("20") && word.len() == 10);
        assert!(day.is_some(), "it says when it goes: {}", status.output());
        execute(&db, "DROP TABLE migration_asides".into()).await;
        app.command("migrate:status")
            .await
            .assert_output_contains("30 days after the app next runs");

        app.command("migrate").await.assert_successful();
        assert_eq!((schema(&db).await, rows(&db).await), before);
        app.command("migrate --to 1.x").await.assert_failed();
        app.command("migrate:back").await.assert_failed();
    })
    .await;
}

/// The check at the start, before any command runs.
#[tokio::test]
async fn a_database_that_is_too_new_stops_the_app() {
    with_database(async |url| {
        let db = connect(url);
        Migrator::new(db.clone(), &BLOG).forward(None, quiet()).await.unwrap();
        let app = app(url, &BLOG_0_1);
        app.command("list")
            .await
            .assert_failed()
            .assert_error_output_contains("This program is version 0.1.0, but version 0.4.0 has changed the database");
    })
    .await;
}

/// The app has to start for the commands that don't need the database, or create it.
#[tokio::test]
async fn an_unreachable_database_does_not_stop_the_app() {
    app("postgres://nobody@127.0.0.1:1/nothing", &BLOG)
        .command("list")
        .await
        .assert_successful();
}

/// The running app deletes what is too old by itself, and the commands say what is left and what is gone.
#[tokio::test]
async fn the_app_deletes_what_was_set_aside_and_an_upgrade_says_so() {
    with_database(async |url| {
        let app = app(url, &BLOG);
        let db = connect(url);
        app.command("migrate").await.assert_successful();
        app.command("migrate:back 0.1.0")
            .await
            .assert_successful()
            .assert_output_contains("table links");

        app.tick("delete-set-aside").await.unwrap();
        app.command("migrate:status")
            .await
            .assert_output_contains("column posts.subtitle");
        pass_days(&db, 30).await;
        app.tick("delete-set-aside").await.unwrap();
        app.command("migrate:status")
            .await
            .assert_successful()
            .assert_output_missing("column posts.subtitle");
        app.command("migrate --plan")
            .await
            .assert_output_contains("was deleted after 30 days, so it starts over: table links, column links.weight");
        app.command("migrate")
            .await
            .assert_successful()
            .assert_error_output_contains("3 migrations ran.");
    })
    .await;
}

/// `--force` answers a question. It doesn't say that data may be missing, so an unattended deployment
/// stops before it changes anything.
#[tokio::test]
async fn going_back_without_the_data_needs_a_flag_of_its_own() {
    with_database(async |url| {
        let app = app(url, &BLOG);
        let db = connect(url);
        app.command("migrate --plan")
            .await
            .assert_output_contains("Removes this, and deletes it after 90 days: column posts.open, table tags");
        app.command("migrate")
            .await
            .assert_successful()
            .assert_error_output_contains("An upgrade removed this. Going back needs it")
            .assert_output_contains("table tags");
        fill(&db, 10).await;
        app.command("migrate:back 0.2.0 --plan")
            .await
            .assert_successful()
            .assert_output_missing("Can't restore")
            .assert_output_missing("may miss");

        app.command("migrate:back 0.3.0").await.assert_successful();
        let status = app.command("migrate:status").await;
        status
            .assert_error_output_contains("The next upgrade puts it back, until it's deleted after 30 days:")
            .assert_error_output_contains("Going back needs it, and it's deleted after 90 days:");
        let output = status.output();
        for what in ["table links", "column links.weight", "table tags", "column posts.open"] {
            assert_eq!(output.matches(what).count(), 1, "each is in one list: {output}");
        }
        let place = |text: &str| output.find(text).unwrap();
        assert!(
            place("table links") < place("Removed") && place("Removed") < place("table tags"),
            "{output}"
        );
        app.command("migrate").await.assert_successful();

        pass_days(&db, 90).await;
        app.tick("delete-set-aside").await.unwrap();
        app.command("migrate:status")
            .await
            .assert_successful()
            .assert_error_output_missing("Going back needs it")
            .assert_error_output_contains("Going back can't restore it:")
            .assert_output_contains("table tags");
        app.command("migrate:back 0.2.0 --plan")
            .await
            .assert_successful()
            .assert_output_contains("Can't restore this, because its data was deleted: table tags, column posts.open")
            .assert_error_output_contains("needs `--without-data`");

        let before = (schema(&db).await, rows(&db).await);
        app.command("migrate:back 0.2.0 --force")
            .await
            .assert_failed()
            .assert_error_output_contains("table tags (removed by `3_cleanup`), column posts.open")
            .assert_error_output_contains("Nothing was changed.");
        assert_eq!((schema(&db).await, rows(&db).await), before);

        app.command("migrate:back 0.2.0 --force --without-data")
            .await
            .assert_successful()
            .assert_error_output_contains("These came back without their data: table tags, column posts.open.");
        assert!(!db.table("tags").exists().await.unwrap());
        app.command("migrate:status")
            .await
            .assert_error_output_missing("can't restore")
            .assert_output_missing("table tags");
    })
    .await;
}
