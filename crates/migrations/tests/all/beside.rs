//! A migration while others use the same tables: the version before goes on (record 0012, Decision 30).

use std::time::Duration;

use componentor_migrations::testing::{connect, with_database};
use componentor_migrations::{Migration, Migrator, Releases, Sequence, Step};

use crate::support::{posts, quiet};

static WIDER: Sequence = Sequence::new(
    "blog",
    "0.2.0",
    &[
        Releases::new("0.1.0", &[], &[Migration::new("1_posts.rs", posts)]),
        Releases::new("0.2.0", &[], &[Migration::new("2_wider.rs", wider)]),
    ],
);
static NARROW: Sequence = Sequence::new(
    "blog",
    "0.1.0",
    &[Releases::new("0.1.0", &[], &[Migration::new("1_posts.rs", posts)])],
);

fn wider(step: &mut Step) {
    step.add_column("posts", "subtitle", |table| {
        table.string("subtitle").length(200).nullable();
    });
    step.add_index("posts", "subtitle");
}

/// Somebody reads a table for a long time, such as a copy of the database does. The change waits for them, and others go
/// on reading meanwhile. MySQL and MariaDB can't do that: there, everybody waits behind the change.
#[tokio::test]
async fn a_change_that_waits_for_one_reader_holds_up_no_other() {
    with_database(async |url| {
        if !url.starts_with("postgres") {
            return;
        }
        let db = connect(url);
        Migrator::new(db.clone(), &NARROW).forward(None, quiet()).await.unwrap();
        let (reads, others) = (connect(url), connect(url));
        let mut changing = None;
        reads
            .transaction(async |_| {
                reads.table("posts").count().await?;
                changing = Some(tokio::spawn(async move {
                    Migrator::new(db, &WIDER).forward(None, quiet()).await.unwrap()
                }));
                // The change asks for the table at least twice in this time.
                let until = tokio::time::Instant::now() + Duration::from_secs(4);
                while tokio::time::Instant::now() < until {
                    let read = tokio::time::timeout(Duration::from_secs(2), others.table("posts").count()).await;
                    read.expect("it waits for less than a second").unwrap();
                    assert!(!changing.as_ref().unwrap().is_finished());
                }
                Ok::<_, laravel::Error>(())
            })
            .await
            .unwrap();
        let plan = changing.unwrap().await.unwrap();
        assert_eq!(plan.migrations.len(), 1);
        others.table("posts").pluck::<Option<String>>("subtitle").await.unwrap();
    })
    .await;
}
