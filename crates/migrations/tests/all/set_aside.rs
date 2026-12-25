//! What going back set aside is deleted after 30 days. `removed.rs` is about what an upgrade set aside.

use crate::support::*;
use componentor_migrations::testing::{connect, execute, fill, pass_days, rows, schema, with_database};
use componentor_migrations::{Migration, Migrator, Releases, Sequence, Step};
use laravel::db::{Connection, col};
use tokio::sync::Notify;

/// The tables with a name that starts like ours.
async fn asides(db: &Connection) -> Vec<String> {
    let tables = db.schema().tables().await.unwrap();
    let mut names: Vec<_> = tables.into_iter().map(|table| table.name).collect();
    names.retain(|name| name.starts_with("aside_"));
    names.sort();
    names
}

async fn what(migrator: &Migrator<'_>) -> Vec<String> {
    let found = migrator.set_aside().await.unwrap();
    let mut what: Vec<_> = found.into_iter().map(|set_aside| set_aside.what).collect();
    what.sort();
    what
}

/// A blog with everything, on its way back to the first release.
async fn went_back(db: &Connection) -> Migrator<'static> {
    let migrator = Migrator::new(db.clone(), &BLOG);
    migrator.forward(None, quiet()).await.unwrap();
    fill(db, 10).await;
    migrator.back(release("0.1.0"), quiet()).await.unwrap();
    migrator
}

const GONE: [&str; 3] = ["column links.weight", "column posts.subtitle", "table links"];

#[tokio::test]
async fn it_goes_after_30_days_and_not_before() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = went_back(&db).await;
        assert_eq!(what(&migrator).await, GONE);
        assert_eq!(asides(&db).await.len(), 3);
        let left = (schema(&db).await, rows(&db).await);

        pass_days(&db, 29).await;
        assert_eq!(migrator.clean_up().await.unwrap(), [""; 0]);
        assert_eq!(asides(&db).await.len(), 3);

        pass_days(&db, 1).await;
        let mut deleted = migrator.clean_up().await.unwrap();
        deleted.sort();
        assert_eq!(deleted, GONE);
        assert_eq!(asides(&db).await, [""; 0]);
        assert_eq!(migrator.set_aside().await.unwrap(), []);
        assert_eq!((schema(&db).await, rows(&db).await), left, "the rest is untouched");
        assert_eq!(migrator.clean_up().await.unwrap(), [""; 0]);
    })
    .await;
}

/// The upgrade works as it does for the first time, and says so.
#[tokio::test]
async fn an_upgrade_starts_over_with_what_is_gone() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = went_back(&db).await;
        pass_days(&db, 30).await;
        migrator.clean_up().await.unwrap();

        let plan = migrator.plan_forward(None).await.unwrap();
        let over: Vec<_> = plan
            .migrations
            .iter()
            .map(|migration| migration.starts_over.len())
            .collect();
        assert_eq!(names(&plan), ["2_subtitle", "3_cleanup", "4_links"]);
        assert_eq!(over, [1, 0, 2]);
        let mut said = String::new();
        let ran = migrator.forward(None, &mut |line| said.push_str(line)).await.unwrap();
        assert_eq!(ran, plan);
        assert!(
            said.contains("was deleted after 30 days, so it starts over: column posts.subtitle."),
            "{said}"
        );

        let subtitles: Vec<Option<String>> = db.table("posts").order_by("id").pluck("subtitle").await.unwrap();
        assert_eq!(subtitles.len(), 2);
        assert!(
            subtitles
                .iter()
                .all(|subtitle| subtitle.as_ref().unwrap().starts_with("About ")),
            "{subtitles:?}"
        );
        assert!(!db.table("links").exists().await.unwrap());

        // Having started over, it's an ordinary migration again.
        let before = (schema(&db).await, rows(&db).await);
        migrator.back(release("0.1.0"), quiet()).await.unwrap();
        let plan = migrator.plan_forward(None).await.unwrap();
        assert!(plan.migrations.iter().all(|migration| migration.starts_over.is_empty()));
        migrator.forward(None, quiet()).await.unwrap();
        assert_eq!((schema(&db).await, rows(&db).await), before);
    })
    .await;
}

/// Until it's deleted it comes back, however long ago that was.
#[tokio::test]
async fn what_is_past_its_time_but_still_there_comes_back() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = Migrator::new(db.clone(), &BLOG);
        migrator.forward(None, quiet()).await.unwrap();
        fill(&db, 10).await;
        let before = (schema(&db).await, rows(&db).await);
        migrator.back(release("0.1.0"), quiet()).await.unwrap();
        pass_days(&db, 90).await;
        migrator.forward(None, quiet()).await.unwrap();
        assert_eq!((schema(&db).await, rows(&db).await), before);

        // The next visit starts a time of its own.
        migrator.back(release("0.1.0"), quiet()).await.unwrap();
        assert_eq!(migrator.clean_up().await.unwrap(), [""; 0]);
        assert_eq!(what(&migrator).await, GONE);
    })
    .await;
}

/// A stopped program can leave the time of an earlier visit behind.
#[tokio::test]
async fn an_old_time_is_never_used_for_new_data() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = went_back(&db).await;
        let old = migrator.set_aside().await.unwrap();
        migrator.forward(None, quiet()).await.unwrap();
        for old in &old {
            let deleted = if old.what == "table links" { "2" } else { "NULL" };
            execute(
                &db,
                format!(
                    "INSERT INTO migration_asides (name, sequence, migration, what, since, deleted) \
                     VALUES ('{}', 'blog', '{}', '{}', 1, {deleted})",
                    old.table, old.migration, old.what
                ),
            )
            .await;
        }
        migrator.back(release("0.1.0"), quiet()).await.unwrap();
        assert_eq!(migrator.clean_up().await.unwrap(), [""; 0]);
        assert_eq!(asides(&db).await.len(), 3);
        assert_eq!(what(&migrator).await, GONE);
    })
    .await;
}

/// The older program doesn't know the migrations, and keeps the promise all the same.
#[tokio::test]
async fn an_older_program_knows_when_it_goes() {
    with_database(async |url| {
        let db = connect(url);
        went_back(&db).await;
        let older = Migrator::new(db.clone(), &BLOG_0_1);
        assert_eq!(what(&older).await, GONE);
        let shop = Migrator::new(db.clone(), &SHOP);
        shop.forward(None, quiet()).await.unwrap();
        pass_days(&db, 30).await;
        assert_eq!(older.clean_up().await.unwrap().len(), 3);
        assert_eq!(asides(&db).await, [""; 0]);
    })
    .await;
}

/// As by a program from before times were written down.
#[tokio::test]
async fn without_a_time_it_counts_from_when_it_is_first_seen() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = went_back(&db).await;
        execute(&db, "DROP TABLE migration_asides".into()).await;
        let found = migrator.set_aside().await.unwrap();
        assert_eq!(found.len(), 3);
        assert!(found.iter().all(|set_aside| set_aside.until.is_none()));

        // An older program can't be sure whose they are.
        let older = Migrator::new(db.clone(), &BLOG_0_1);
        assert_eq!(older.set_aside().await.unwrap(), []);
        assert_eq!(older.clean_up().await.unwrap(), [""; 0]);
        assert!(
            migrator
                .set_aside()
                .await
                .unwrap()
                .iter()
                .all(|set_aside| set_aside.until.is_none())
        );

        assert_eq!(migrator.clean_up().await.unwrap(), [""; 0]);
        assert!(
            migrator
                .set_aside()
                .await
                .unwrap()
                .iter()
                .all(|set_aside| set_aside.until.is_some())
        );
        pass_days(&db, 29).await;
        assert_eq!(migrator.clean_up().await.unwrap(), [""; 0]);
        pass_days(&db, 1).await;
        assert_eq!(migrator.clean_up().await.unwrap().len(), 3);
    })
    .await;
}

/// Neither what an upgrade set aside, before its own time, nor tables that only look like ours, nor what
/// the list says by mistake.
#[tokio::test]
async fn nothing_else_is_ever_deleted() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = Migrator::new(db.clone(), &BLOG);
        migrator.forward(None, quiet()).await.unwrap();
        fill(&db, 10).await;
        // `tags` and `posts.open`, which the way back needs.
        let upgrade = asides(&db).await;
        assert_eq!(upgrade.len(), 2);
        for table in ["aside_00000000_mine", "aside_notes"] {
            execute(&db, format!("CREATE TABLE {table} (id INTEGER)")).await;
        }
        migrator.back(release("0.3.0"), quiet()).await.unwrap();
        for table in ["posts", "aside_notes"] {
            execute(
                &db,
                format!(
                    "INSERT INTO migration_asides (name, sequence, migration, what, since, deleted) \
                     VALUES ('{table}', 'blog', '4_links', 'a mistake', 1, NULL)"
                ),
            )
            .await;
        }
        let left = (schema(&db).await, rows(&db).await);
        pass_days(&db, 89).await;
        migrator.clean_up().await.unwrap();
        assert_eq!((schema(&db).await, rows(&db).await), left);
        let mut expected = upgrade;
        expected.extend(["aside_00000000_mine".to_owned(), "aside_notes".to_owned()]);
        expected.sort();
        assert_eq!(asides(&db).await, expected);

        migrator.back(release("0.1.0"), quiet()).await.unwrap();
        assert!(
            db.table("tags").exists().await.unwrap(),
            "the way back still has what it needs"
        );
    })
    .await;
}

/// A clean-up that stopped after deciding is finished by whoever comes next, before anything is put
/// back.
#[tokio::test]
async fn half_a_clean_up_is_finished_before_an_upgrade() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = went_back(&db).await;
        db.table("migration_asides")
            .update(laravel::db::Values::new().set("deleted", 5))
            .await
            .unwrap();
        assert_eq!(migrator.set_aside().await.unwrap(), []);
        migrator.forward(None, quiet()).await.unwrap();
        assert!(
            !db.table("links").exists().await.unwrap(),
            "all of it is gone, not a part"
        );
        let kept: Vec<String> = db
            .table("posts")
            .filter(col("subtitle").is_not_null())
            .pluck("subtitle")
            .await
            .unwrap();
        assert!(kept.iter().all(|subtitle| subtitle.starts_with("About ")), "{kept:?}");
    })
    .await;
}

/// A migration that stopped may need what is set aside to go on.
#[tokio::test]
async fn nothing_goes_while_a_migration_is_halfway() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = went_back(&db).await;
        pass_days(&db, 30).await;
        execute(
            &db,
            "UPDATE migration_steps SET finished = 0 WHERE name = '1_tags'".into(),
        )
        .await;
        assert_eq!(migrator.clean_up().await.unwrap(), [""; 0]);
        assert_eq!(asides(&db).await.len(), 3);
    })
    .await;
}

/// Many copies clean up while others go back and forward. Whatever comes first, nobody fails, and data
/// that isn't old stays.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn copies_clean_up_at_once_while_others_migrate() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = went_back(&db).await;
        for round in 0..6 {
            let old = round % 2 == 0;
            if old {
                pass_days(&db, 30).await;
            }
            let copies: Vec<_> = (0..4)
                .map(|_| {
                    let migrator = Migrator::new(connect(url), &BLOG);
                    tokio::spawn(async move { migrator.clean_up().await.unwrap().len() })
                })
                .collect();
            let upgrade = {
                let migrator = Migrator::new(connect(url), &BLOG);
                tokio::spawn(async move {
                    migrator.forward(None, quiet()).await.unwrap();
                    migrator.back(release("0.1.0"), quiet()).await.unwrap();
                })
            };
            let mut deleted = 0;
            for copy in copies {
                deleted += copy.await.unwrap();
            }
            upgrade.await.unwrap();
            assert!(deleted == 0 || (old && deleted == 3), "{deleted} in round {round}");
            assert_eq!(what(&migrator).await, GONE);
            assert_eq!(asides(&db).await.len(), 3);
        }
        // The posts were there all along.
        assert_eq!(db.table("posts").count().await.unwrap(), 2);
    })
    .await;
}

/// The clean-up doesn't wait for a migration, which can take long.
#[tokio::test]
async fn it_does_not_wait_for_a_migration() {
    static SLOW: Sequence = Sequence::new(
        "slow",
        "0.1.0",
        &[Releases::new("0.1.0", &[], &[Migration::new("1_slow.rs", slow)])],
    );
    fn slow(step: &mut Step) {
        step.write(wait, wait);
    }
    static BEGAN: Notify = Notify::const_new();
    static GO_ON: Notify = Notify::const_new();
    async fn wait(_: &Connection) -> laravel::Result<()> {
        BEGAN.notify_one();
        GO_ON.notified().await;
        Ok(())
    }
    with_database(async |url| {
        let db = connect(url);
        let migrator = went_back(&db).await;
        pass_days(&db, 30).await;
        let other = connect(url);
        let slow = tokio::spawn(async move { Migrator::new(other, &SLOW).forward(None, quiet()).await.unwrap() });
        BEGAN.notified().await;
        let cleaned = tokio::time::timeout(std::time::Duration::from_secs(2), migrator.clean_up()).await;
        if !url.starts_with("sqlite") {
            assert_eq!(cleaned.expect("it returns at once").unwrap(), [""; 0]);
        }
        GO_ON.notify_one();
        slow.await.unwrap();
        migrator.clean_up().await.unwrap();
        assert_eq!(asides(&db).await, [""; 0]);
    })
    .await;
}
