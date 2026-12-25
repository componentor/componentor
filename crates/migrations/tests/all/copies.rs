//! Several copies of a program on one database, as real processes. This file's own test program is
//! the copy: a test starts it again, with the name of one of the helpers at the end.

use std::io::{BufRead as _, BufReader};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use crate::support::*;
use componentor_migrations::testing::{connect, rows, schema, with_database};
use componentor_migrations::{Migration, Migrator, Releases, Sequence, Step};
use laravel::config::database::{ConnectionConfig, Database};
use laravel::db::{Connection, DatabaseManager};

/// Each migration writes a row that says it ran. If two copies ran one, there would be two.
static COUNTED: Sequence = Sequence::new(
    "blog",
    "0.2.0",
    &[
        Releases::new(
            "0.1.0",
            &[],
            &[
                Migration::new("1_runs.rs", runs),
                Migration::new("2_posts.rs", counted_posts),
            ],
        ),
        Releases::new("0.2.0", &[], &[Migration::new("3_subtitle.rs", counted_subtitle)]),
    ],
);

fn runs(step: &mut Step) {
    step.add_table("runs", |table| {
        table.id();
        table.string("name").length(20);
    });
}

fn counted_posts(step: &mut Step) {
    posts(step);
    step.write(ran_posts, nothing);
}

fn counted_subtitle(step: &mut Step) {
    subtitle(step);
    step.write(ran_subtitle, nothing);
}

async fn ran_posts(db: &Connection) -> laravel::Result<()> {
    db.query("INSERT INTO runs (name) VALUES ('posts')").insert().await?;
    Ok(())
}

async fn ran_subtitle(db: &Connection) -> laravel::Result<()> {
    db.query("INSERT INTO runs (name) VALUES ('subtitle')").insert().await?;
    Ok(())
}

async fn nothing(_: &Connection) -> laravel::Result<()> {
    Ok(())
}

/// The same, but the process hangs in the middle of the last migration while `HANG` is set.
static HANGING: Sequence = Sequence::new(
    "blog",
    "0.2.0",
    &[
        Releases::new(
            "0.1.0",
            &[],
            &[
                Migration::new("1_runs.rs", runs),
                Migration::new("2_posts.rs", counted_posts),
            ],
        ),
        Releases::new("0.2.0", &[], &[Migration::new("3_hang.rs", hang_halfway)]),
    ],
);

fn hang_halfway(step: &mut Step) {
    step.add_index("runs", "name");
    step.write(hang, nothing);
    step.write(ran_subtitle, nothing);
}

async fn hang(_: &Connection) -> laravel::Result<()> {
    if std::env::var_os("HANG").is_some() {
        println!("hanging");
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
    Ok(())
}

/// A copy that ends with the test, also when the test fails.
struct Copy(Child);

impl Drop for Copy {
    fn drop(&mut self) {
        // It has usually ended already.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(helper: &str, url: &str, hang: bool) -> Copy {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", helper, "--ignored", "--nocapture"])
        .env("COPY_OF", url)
        .stdout(Stdio::piped());
    if hang {
        command.env("HANG", "1");
    }
    Copy(command.spawn().unwrap())
}

/// Reads what a copy prints until a line contains `text`.
fn wait_for(copy: &mut Copy, text: &str) {
    let lines = BufReader::new(copy.0.stdout.as_mut().unwrap()).lines();
    for line in lines {
        if line.unwrap().contains(text) {
            return;
        }
    }
    panic!("the copy ended without saying `{text}`");
}

#[tokio::test]
async fn copies_that_start_at_the_same_time_run_each_migration_once() {
    for _ in 0..3 {
        with_database(async |url| {
            let copies: Vec<_> = (0..4)
                .map(|_| start("copies::copy_that_migrates", url, false))
                .collect();
            for mut copy in copies {
                assert!(copy.0.wait().unwrap().success(), "a copy failed instead of waiting");
            }
            let db = connect(url);
            let ran: Vec<String> = db.table("runs").order_by("id").pluck("name").await.unwrap();
            assert_eq!(ran, ["posts", "subtitle"]);
        })
        .await;
    }
}

#[tokio::test]
async fn copies_in_one_process_take_turns_too() {
    with_database(async |url| {
        let copies: Vec<_> = (0..4)
            .map(|_| {
                let db = connect(url);
                tokio::spawn(async move {
                    Migrator::new(db, &COUNTED)
                        .forward(None, quiet())
                        .await
                        .unwrap()
                        .migrations
                        .len()
                })
            })
            .collect();
        let mut ran = Vec::new();
        for copy in copies {
            ran.push(copy.await.unwrap());
        }
        ran.sort_unstable();
        assert_eq!(ran, [0, 0, 0, 3], "one ran them all, and the others found nothing left");
    })
    .await;
}

/// The one that waits says so, goes on when the other is killed, and finishes what it left.
#[tokio::test]
async fn a_killed_process_does_not_keep_the_lock() {
    with_database(async |url| {
        let mut first = start("copies::copy_that_hangs", url, true);
        wait_for(&mut first, "hanging");
        let mut second = start("copies::copy_that_hangs", url, false);
        wait_for(&mut second, "Another program is migrating");
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(
            second.0.try_wait().unwrap().is_none(),
            "the second waits while the first runs"
        );

        first.0.kill().unwrap();
        first.0.wait().unwrap();
        let finished = async {
            while second.0.try_wait().unwrap().is_none() {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        let in_time = tokio::time::timeout(Duration::from_secs(20), finished).await;
        if in_time.is_err() {
            second.0.kill().unwrap();
        }
        assert!(in_time.is_ok(), "the lock is stuck");
        assert!(second.0.wait().unwrap().success());

        let db = connect(url);
        let ran: Vec<String> = db.table("runs").order_by("id").pluck("name").await.unwrap();
        assert_eq!(ran, ["posts", "subtitle"]);
        // The same as if nothing had happened.
        let found = (schema(&db).await, rows(&db).await);
        with_database(async |url| {
            let db = connect(url);
            Migrator::new(db.clone(), &HANGING)
                .forward(None, quiet())
                .await
                .unwrap();
            assert_eq!((schema(&db).await, rows(&db).await), found);
        })
        .await;
    })
    .await;
}

/// The lock is free again after a failure, in the same process.
#[tokio::test]
async fn a_failed_run_gives_the_lock_back() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = Migrator::new(db.clone(), &COUNTED);
        db.query("CREATE TABLE runs (id INTEGER)").statement().await.unwrap();
        let _ = migrator.forward(None, quiet()).await.unwrap_err();
        db.query("DROP TABLE runs").statement().await.unwrap();

        let other = connect(url);
        let run = Migrator::new(other, &COUNTED);
        tokio::time::timeout(Duration::from_secs(20), run.forward(None, quiet()))
            .await
            .expect("the lock is free")
            .unwrap();
    })
    .await;
}

/// The lock has a connection of its own. Without one it would wait for itself.
#[tokio::test]
async fn one_connection_is_too_few_where_the_lock_needs_its_own() {
    with_database(async |url| {
        let _started = connect(url);
        let one = DatabaseManager::new(&Database::default(), "/")
            .connect(ConnectionConfig::new(url).max_connections(1))
            .unwrap();
        let result = Migrator::new(one, &COUNTED).forward(None, quiet()).await;
        if url.starts_with("sqlite") {
            result.unwrap();
        } else {
            let error = format!("{:#}", result.unwrap_err());
            assert!(error.contains("Set DB_MAX_CONNECTIONS to 2 or more"), "{error}");
        }
    })
    .await;
}

async fn be_a_copy(sequence: &'static Sequence) {
    let Ok(url) = std::env::var("COPY_OF") else {
        return;
    };
    Migrator::new(connect(&url), sequence)
        .forward(None, &mut |line| println!("{line}"))
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "a helper that other tests start as a process"]
async fn copy_that_migrates() {
    be_a_copy(&COUNTED).await;
}

#[tokio::test]
#[ignore = "a helper that other tests start as a process"]
async fn copy_that_hangs() {
    be_a_copy(&HANGING).await;
}
