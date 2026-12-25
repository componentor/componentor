//! Forward, back and forward again on a real database: the one in `DATABASE_URL`, or SQLite.

use crate::support::*;
use componentor_migrations::testing::{assert_goes_both_ways, connect, execute, fill, rows, schema, with_database};
use componentor_migrations::{Direction, Migrator, State};
use laravel::db::{Connection, col};

#[tokio::test]
async fn every_change_goes_both_ways_without_losing_a_row() {
    with_database(async |url| assert_goes_both_ways(&connect(url), &BLOG).await).await;
}

#[tokio::test]
async fn it_runs_in_order_to_a_release_and_back_in_reverse() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = Migrator::new(db.clone(), &BLOG);

        assert_eq!(
            names(&migrator.forward(Some(release("0.2.0")), quiet()).await.unwrap()),
            ["1_posts", "1_tags", "2_subtitle"]
        );
        assert!(db.schema().has_table("tags").await.unwrap());
        assert_eq!(
            names(&migrator.forward(None, quiet()).await.unwrap()),
            ["3_cleanup", "4_links"]
        );
        assert!(!db.schema().has_table("tags").await.unwrap());
        assert_eq!(names(&migrator.forward(None, quiet()).await.unwrap()), [""; 0]);

        assert_eq!(names(&migrator.back(release("0.4.0"), quiet()).await.unwrap()), [""; 0]);
        assert_eq!(
            names(&migrator.back(release("0.1.5"), quiet()).await.unwrap()),
            ["4_links", "3_cleanup", "2_subtitle"]
        );
        let states: Vec<_> = migrator
            .status()
            .await
            .unwrap()
            .iter()
            .map(|migration| migration.state)
            .collect();
        assert_eq!(
            states,
            [State::Done, State::Done, State::Pending, State::Pending, State::Pending]
        );
    })
    .await;
}

#[tokio::test]
async fn a_plan_says_what_a_run_does_and_changes_nothing() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = Migrator::new(db.clone(), &BLOG);
        let plan = migrator.plan_forward(None).await.unwrap();
        assert_eq!(db.schema().tables().await.unwrap(), [], "not even a table of our own");
        assert_eq!(plan.direction, Direction::Forward);
        assert_eq!(migrator.forward(None, quiet()).await.unwrap(), plan);

        fill(&db, 10).await;
        let before = (schema(&db).await, rows(&db).await, migrator.status().await.unwrap());
        let plan = migrator.plan_back(release("0.1.0")).await.unwrap();
        assert_eq!(
            (schema(&db).await, rows(&db).await, migrator.status().await.unwrap()),
            before
        );
        assert_eq!(migrator.back(release("0.1.0"), quiet()).await.unwrap(), plan);
        assert_eq!(names(&plan), ["4_links", "3_cleanup", "2_subtitle"]);
    })
    .await;
}

/// What people do while the older version runs counts too.
#[tokio::test]
async fn work_done_in_the_older_version_is_kept() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = Migrator::new(db.clone(), &BLOG);
        migrator.forward(Some(release("0.2.0")), quiet()).await.unwrap();
        execute(&db, "INSERT INTO posts (id, title, subtitle) VALUES (1, 'one', 'first'), (2, 'two', NULL), (3, 'three', 'third')".into()).await;

        migrator.back(release("0.1.0"), quiet()).await.unwrap();
        assert!(!db.schema().has_column("posts", "subtitle").await.unwrap());
        execute(&db, "INSERT INTO posts (id, title) VALUES (4, 'four')".into()).await;
        execute(&db, "UPDATE posts SET title = 'changed' WHERE id = 1".into()).await;
        execute(&db, "DELETE FROM posts WHERE id = 3".into()).await;
        migrator.forward(Some(release("0.2.0")), quiet()).await.unwrap();

        let read = db.table("posts").order_by("id").into_query().select().await.unwrap();
        let read: Vec<(i64, String, Option<String>)> = read
            .iter()
            .map(|row| (row.try_get("id").unwrap(), row.try_get("title").unwrap(), row.try_get("subtitle").unwrap()))
            .collect();
        // The first keeps its subtitle, although the title it was made from has changed. The second
        // stays empty. The new one gets what the migration fills in.
        let expected = [(1, "changed", Some("first")), (2, "two", None), (4, "four", Some("About four"))];
        assert_eq!(read, expected.map(|(id, title, subtitle)| (id, title.to_owned(), subtitle.map(str::to_owned))));
        // Nothing is left behind.
        let tables = db.schema().tables().await.unwrap();
        assert!(tables.iter().all(|table| !table.name.starts_with("aside_")), "{tables:?}");
    })
    .await;
}

#[tokio::test]
async fn first_rows_are_written_once() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = Migrator::new(db.clone(), &BLOG);
        let first = release("0.1.0");
        migrator.forward(Some(first), quiet()).await.unwrap();
        assert_eq!(tags(&db).await, ["news"]);
        execute(&db, "UPDATE tags SET name = 'events'".into()).await;

        migrator.back(release("0.0.0"), quiet()).await.unwrap();
        assert!(!db.schema().has_table("tags").await.unwrap());
        migrator.forward(Some(first), quiet()).await.unwrap();

        assert_eq!(tags(&db).await, ["events"]);
    })
    .await;
}

async fn tags(db: &Connection) -> Vec<String> {
    db.table("tags").order_by("id").pluck("name").await.unwrap()
}

/// Several sequences share a database, each with its own progress, as plugins will need.
#[tokio::test]
async fn two_sequences_do_not_disturb_each_other() {
    with_database(async |url| {
        let db = connect(url);
        let (blog, shop) = (Migrator::new(db.clone(), &BLOG), Migrator::new(db.clone(), &SHOP));
        blog.forward(None, quiet()).await.unwrap();
        assert_eq!(
            names(&shop.plan_forward(None).await.unwrap()),
            ["1_posts"],
            "the same name is another migration"
        );
        shop.forward(None, quiet()).await.unwrap();
        fill(&db, 10).await;
        let posts = rows(&db).await;

        shop.back(release("0.0.0"), quiet()).await.unwrap();

        assert!(!db.schema().has_table("shop_orders").await.unwrap());
        assert!(
            blog.status()
                .await
                .unwrap()
                .iter()
                .all(|migration| migration.state == State::Done)
        );
        shop.forward(None, quiet()).await.unwrap();
        assert_eq!(rows(&db).await, posts);
    })
    .await;
}

/// A program meets a database that a newer one has changed.
#[tokio::test]
async fn an_older_program_knows_when_it_is_too_old() {
    with_database(async |url| {
        let db = connect(url);
        Migrator::new(db.clone(), &BLOG)
            .forward(Some(release("0.2.0")), quiet())
            .await
            .unwrap();

        let old = Migrator::new(db.clone(), &BLOG_0_1);
        assert_eq!(old.too_old().await.unwrap(), None, "one newer minor release is fine");
        assert_eq!(names(&old.forward(None, quiet()).await.unwrap()), [""; 0]);
        let refused = old.back(release("0.1.0"), quiet()).await.unwrap_err().to_string();
        assert!(
            refused.contains("Use version 0.2.0 or newer to undo `2_subtitle`"),
            "{refused}"
        );
        let unknown = old.status().await.unwrap().pop().unwrap();
        assert_eq!(
            (unknown.name.as_str(), unknown.known, unknown.state),
            ("2_subtitle", false, State::Done)
        );

        Migrator::new(db.clone(), &BLOG)
            .forward(Some(release("0.3.0")), quiet())
            .await
            .unwrap();
        let problem = old
            .too_old()
            .await
            .unwrap()
            .expect("two newer minor releases are too many");
        for part in [
            "This program is version 0.1.0",
            "version 0.3.0 has changed",
            "0.2.0 or newer",
            "`migrate:back 0.1.0`",
        ] {
            assert!(problem.contains(part), "{problem}");
        }
        assert_eq!(old.forward(None, quiet()).await.unwrap_err().to_string(), problem);
        assert_eq!(Migrator::new(db.clone(), &BLOG).too_old().await.unwrap(), None);

        // What the message says to do works.
        Migrator::new(db.clone(), &BLOG)
            .back(release("0.1.0"), quiet())
            .await
            .unwrap();
        assert_eq!(old.too_old().await.unwrap(), None);
    })
    .await;
}

/// `migrations` is Laravel's own record. What it says has run doesn't run again.
#[tokio::test]
async fn what_laravel_ran_counts_as_done_until_it_is_undone() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = Migrator::new(db.clone(), &BLOG);
        migrator.forward(Some(release("0.1.0")), quiet()).await.unwrap();
        // As Laravel would have left it.
        db.schema().drop("migration_steps").await.unwrap();
        db.schema()
            .create("migrations", |table| {
                table.increments("id");
                table.string("migration");
                table.integer("batch");
            })
            .await
            .unwrap();
        execute(
            &db,
            "INSERT INTO migrations (migration, batch) VALUES ('1_posts', 1), ('1_tags', 1), ('another_app', 1)".into(),
        )
        .await;

        assert_eq!(
            names(&migrator.plan_forward(None).await.unwrap()),
            ["2_subtitle", "3_cleanup", "4_links"]
        );
        migrator.forward(None, quiet()).await.unwrap();
        assert_eq!(
            tags_in_laravel(&db).await,
            ["1_posts", "1_tags", "another_app"],
            "Laravel's record stays"
        );

        migrator.back(release("0.0.0"), quiet()).await.unwrap();
        assert_eq!(tags_in_laravel(&db).await, ["another_app"]);
        assert_eq!(migrator.plan_forward(None).await.unwrap().migrations.len(), 5);
    })
    .await;
}

async fn tags_in_laravel(db: &Connection) -> Vec<String> {
    db.table("migrations")
        .filter(col("id").gt(0))
        .order_by("id")
        .pluck("migration")
        .await
        .unwrap()
}
