//! What happens when a migration fails in the middle.

use crate::support::*;
use componentor_migrations::testing::{connect, execute, fill, rows, schema, with_database};
use componentor_migrations::{Migration, Migrator, Releases, Sequence, State, Step};
use laravel::db::{Connection, Driver};

/// The second migration fails while two posts share a title, after it has made two other changes. Its
/// way back fails while two posts share a subtitle, also after another change.
static STRICT: Sequence = Sequence::new(
    "blog",
    "0.2.0",
    &[
        Releases::new("0.1.0", &[], &[Migration::new("1_posts.rs", loose_posts)]),
        Releases::new("0.2.0", &[], &[Migration::new("2_strict.rs", strict)]),
    ],
);

fn loose_posts(step: &mut Step) {
    step.add_table("posts", |table| {
        table.id();
        table.string("title").length(50);
        table.string("subtitle").length(50).nullable().unique();
    });
}

fn strict(step: &mut Step) {
    step.remove_unique("posts", ["subtitle"]);
    step.add_column("posts", "note", |table| {
        table.string("note").length(50).nullable();
    });
    step.add_unique("posts", "title");
    step.add_table("extra", |table| {
        table.id();
    });
}

fn keeps_half(db: &Connection) -> bool {
    matches!(db.driver(), Driver::MySql | Driver::MariaDb)
}

#[tokio::test]
async fn a_failure_on_the_way_forward_says_what_to_do_and_can_be_continued_or_undone() {
    for undo in [false, true] {
        with_database(async |url| {
            let db = connect(url);
            let migrator = Migrator::new(db.clone(), &STRICT);
            migrator.forward(Some(release("0.1.0")), quiet()).await.unwrap();
            execute(
                &db,
                "INSERT INTO posts (title, subtitle) VALUES ('same', 'a'), ('same', 'b')".into(),
            )
            .await;
            let before = (schema(&db).await, rows(&db).await);

            for _ in 0..2 {
                let error = format!("{:#}", migrator.forward(None, quiet()).await.unwrap_err());
                assert!(error.contains("migration `2_strict` failed"), "{error}");
                assert!(error.contains("run the same command again"), "{error}");
                let state = migrator.status().await.unwrap()[1].state;
                if keeps_half(&db) {
                    assert!(error.contains("stopped with 4 of 7 changes"), "{error}");
                    assert!(error.contains("`migrate:back 0.1.0`"), "{error}");
                    assert_eq!(state, State::Halfway { finished: 4, of: 7 });
                } else {
                    assert!(error.contains("None of its changes were kept"), "{error}");
                    assert_eq!(state, State::Pending);
                    assert_eq!((schema(&db).await, rows(&db).await), before);
                }
            }

            if undo {
                migrator.back(release("0.1.0"), quiet()).await.unwrap();
                assert_eq!((schema(&db).await, rows(&db).await), before);
            } else {
                execute(&db, "UPDATE posts SET title = 'other' WHERE subtitle = 'b'".into()).await;
                migrator.forward(None, quiet()).await.unwrap();
                assert!(db.schema().has_table("extra").await.unwrap());
                assert_eq!(db.table("posts").count().await.unwrap(), 2);
            }
        })
        .await;
    }
}

#[tokio::test]
async fn a_failure_on_the_way_back_loses_nothing_and_can_be_continued_or_turned() {
    for turn in [false, true] {
        with_database(async |url| {
            let db = connect(url);
            let migrator = Migrator::new(db.clone(), &STRICT);
            migrator.forward(None, quiet()).await.unwrap();
            fill(&db, 10).await;
            execute(&db, "UPDATE posts SET subtitle = 'same'".into()).await;
            let before = (schema(&db).await, rows(&db).await);

            for _ in 0..2 {
                let error = format!("{:#}", migrator.back(release("0.1.0"), quiet()).await.unwrap_err());
                assert!(error.contains("migration `2_strict` failed"), "{error}");
                let state = migrator.status().await.unwrap()[1].state;
                if keeps_half(&db) {
                    assert!(error.contains("stopped with 0 of 7 changes"), "{error}");
                    assert!(matches!(state, State::Halfway { .. }), "{state:?}");
                } else {
                    assert_eq!(state, State::Done);
                    assert_eq!((schema(&db).await, rows(&db).await), before);
                }
            }

            if turn {
                migrator.forward(None, quiet()).await.unwrap();
                assert_eq!((schema(&db).await, rows(&db).await), before);
            } else {
                execute(&db, "UPDATE posts SET subtitle = title".into()).await;
                let content = rows(&db).await["posts"].len();
                migrator.back(release("0.1.0"), quiet()).await.unwrap();
                assert!(!db.schema().has_column("posts", "note").await.unwrap());
                assert_eq!(rows(&db).await["posts"].len(), content);
            }
        })
        .await;
    }
}

/// A function for rows that changes a table would be committed in the middle on MySQL and MariaDB, so
/// it's refused there, before anything counts as done.
#[tokio::test]
async fn a_table_change_hidden_in_a_write_is_refused_where_it_would_commit() {
    async fn sneaky(db: &Connection) -> laravel::Result<()> {
        db.query("CREATE TABLE sneaky (id INTEGER)").statement().await?;
        Ok(())
    }
    async fn nothing(_: &Connection) -> laravel::Result<()> {
        Ok(())
    }
    fn change(step: &mut Step) {
        step.write(sneaky, nothing);
    }
    static SNEAKY: Sequence = Sequence::new(
        "blog",
        "0.1.0",
        &[Releases::new("0.1.0", &[], &[Migration::new("1.rs", change)])],
    );

    with_database(async |url| {
        let db = connect(url);
        let migrator = Migrator::new(db.clone(), &SNEAKY);
        let result = migrator.forward(None, quiet()).await;
        assert_eq!(result.is_err(), keeps_half(&db), "{result:?}");
        let done = migrator.status().await.unwrap()[0].state == State::Done;
        assert_eq!(done, !keeps_half(&db));
    })
    .await;
}

/// A table that something else made is never taken for ours, also when it's tried again.
#[tokio::test]
async fn a_table_that_was_there_before_is_never_adopted() {
    with_database(async |url| {
        let db = connect(url);
        execute(&db, "CREATE TABLE posts (id INTEGER, precious INTEGER)".into()).await;
        let before = schema(&db).await;
        let migrator = Migrator::new(db.clone(), &STRICT);
        for _ in 0..2 {
            let error = format!("{:#}", migrator.forward(None, quiet()).await.unwrap_err());
            assert!(error.contains("already a table `posts`"), "{error}");
            assert_eq!(schema(&db).await, before);
        }
    })
    .await;
}
