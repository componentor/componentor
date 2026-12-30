//! Two people saving at the same time, for real: every storage has connections of its own to a
//! database of its own, and commits (record 0004, decision 31).

use componentor_core::ports::{Applied, Storage as _};
use componentor_core::{ChangeSet, Error, Result};
use componentor_migrations::testing::connect;
use componentor_storage_conformance::access::Team;
use componentor_storage_conformance::pictures::PictureRaces;
use componentor_storage_conformance::races::Races;
use componentor_store_laravel::LaravelStore;
use futures_util::future::join_all;
use laravel::db::col;

use super::support::with_site;

/// Rounds after each other in one database, and how many databases do that at the same time.
const ROUNDS: usize = 4;
const DATABASES: usize = 5;

/// Runs a test in several databases at the same time, with the number and the URL of each.
async fn with_databases(test: impl AsyncFn(usize, &str)) {
    let test = &test;
    let all = (0..DATABASES).map(async |number| {
        with_site(async |url| test(number, url).await).await;
    });
    join_all(all).await;
}

/// Writes both at once, and returns the error of the one that lost. Exactly one must win.
async fn race(storages: &[LaravelStore; 2], pair: [ChangeSet; 2]) -> Error {
    let tasks = pair.into_iter().zip(storages.clone()).map(|(changes, storage)| {
        // Tasks of their own, on threads of their own.
        tokio::spawn(async move { storage.apply(&changes).await })
    });
    let mut results: Vec<Result<Applied>> = Vec::new();
    for task in tasks.collect::<Vec<_>>() {
        results.push(task.await.unwrap());
    }
    let won = results.iter().filter(|result| result.is_ok()).count();
    assert_eq!(won, 1, "{results:?}");
    results.into_iter().find_map(Result::err).unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn when_two_people_save_at_once_every_rule_holds() {
    with_databases(async |_, url| {
        let storage = LaravelStore::on(connect(url));
        let races = Races::start(&storage).await;
        let both = [LaravelStore::on(connect(url)), LaravelStore::on(connect(url))];

        for round in 0..ROUNDS {
            let lost = race(&both, races.same_slug(&format!("slug-{round}")).await).await;
            assert!(matches!(lost, Error::Duplicate { kind: "post", .. }), "{lost}");

            let lost = race(&both, races.same_slug_in_plain_writes(&format!("plain-{round}"))).await;
            assert!(matches!(lost, Error::Duplicate { kind: "post", .. }), "{lost}");

            let lost = race(&both, races.same_language(&format!("language-{round}")).await).await;
            assert!(matches!(lost, Error::Duplicate { kind: "post", .. }), "{lost}");

            for pair in [
                races.terms_under_each_other(&format!("term-{round}")).await,
                races.posts_under_each_other(&format!("post-{round}")).await,
                races.lists_of_terms(&format!("list-{round}")).await,
                races.delete_and_new_child(&format!("gone-{round}")).await,
                races.same_field(&format!("field_{round}")).await,
            ] {
                let lost = race(&both, pair).await;
                assert!(matches!(lost, Error::Conflict { .. }), "{lost}");
            }

            // The pairs start from the same rows, so each gets rows of its own.
            for pick in 0..3 {
                let pairs = races.languages_apart(&format!("apart-{round}-{pick}")).await;
                let pair = pairs.into_iter().nth(pick).unwrap();
                let lost = race(&both, pair).await;
                assert!(matches!(lost, Error::Conflict { .. }), "{lost}");
            }

            let lost = race(&both, races.restored(&format!("restored-{round}")).await).await;
            assert!(matches!(lost, Error::Duplicate { kind: "post", .. }), "{lost}");

            let (pair, group) = races.shared_field(&format!("shared-{round}")).await;
            let lost = race(&both, pair).await;
            assert!(matches!(lost, Error::Conflict { .. }), "{lost}");
            races.assert_one_price(group).await;

            let (pair, group) = races.shared_field_and_new_language(&format!("new-{round}")).await;
            let lost = race(&both, pair).await;
            assert!(matches!(lost, Error::Conflict { .. }), "{lost}");
            races.assert_one_price(group).await;
        }
    })
    .await;
}

/// Two administrators who take the role from each other, or remove each other, at the same moment. One of
/// them must be left, whatever either had read (record 0006, decision 25).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_site_keeps_an_administrator_when_two_remove_each_other() {
    with_databases(async |_, url| {
        let storage = LaravelStore::on(connect(url));
        let team = Team::start(&storage).await;
        let both = [LaravelStore::on(connect(url)), LaravelStore::on(connect(url))];
        for _ in 0..ROUNDS {
            // Each pair starts with two administrators, and leaves one.
            for pick in 0..3 {
                let pair = match pick {
                    0 => team.demoting_each_other().await,
                    1 => team.removing_each_other().await,
                    _ => team.both_step_down().await,
                };
                let lost = race(&both, pair).await;
                assert!(matches!(lost, Error::Conflict { .. }), "{lost}");
                assert_eq!(team.administrators().await, 1);
            }
        }
    })
    .await;
}

/// Someone tidies the library while someone else writes and publishes. A page never comes to point at a picture that is
/// gone, and never says something else than the index (record 0009, decisions 7, 8 and 25).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pages_and_pictures_agree_when_two_people_change_them_at_once() {
    with_databases(async |number, url| {
        let storage = LaravelStore::on(connect(url));
        let races = PictureRaces::start(&storage).await;
        let (one, other) = (LaravelStore::on(connect(url)), LaravelStore::on(connect(url)));
        let later = async |first: bool| {
            // Which one starts first differs, so that either can be in the middle of the other.
            for _ in 0..if first { number * 20 } else { 0 } {
                tokio::task::yield_now().await;
            }
        };
        for round in 0..ROUNDS {
            let content = u8::try_from(round * 4).unwrap();
            let pair = races.pair(content, false).await;
            races.trash(&storage, &pair).await.unwrap();
            let (placed, deleted) = tokio::join!(
                async {
                    later(round % 2 == 0).await;
                    races.place(&one, &pair).await
                },
                races.delete(&other, &pair),
            );
            deleted.unwrap();
            assert_eq!(races.check(&pair).await, placed.is_ok(), "{placed:?}");
            assert!(matches!(placed, Ok(()) | Err(Error::Fields(_))), "{placed:?}");

            let pair = races.pair(content + 1, true).await;
            let (published, replaced) = tokio::join!(races.publish(&one, &pair), async {
                later(round % 2 == 1).await;
                races.replace(&other, &pair, content + 2).await
            },);
            published.and(replaced).unwrap();
            assert!(races.check(&pair).await);
            assert!(races.visitors_see(&pair).await.is_some());

            let pair = races.pair(content + 3, true).await;
            let (published, thrown) = tokio::join!(races.publish(&one, &pair), races.trash(&other, &pair));
            published.and(thrown).unwrap();
            assert!(races.check(&pair).await);
            assert_eq!(races.visitors_see(&pair).await, None);
        }
    })
    .await;
}

/// A changeset inside a transaction that has read already. MySQL and MariaDB go on showing it the
/// database as it was then, but the rules are about what is there now.
#[tokio::test]
async fn rules_hold_inside_a_transaction_that_began_earlier() {
    with_site(async |url| {
        if url.starts_with("sqlite") {
            return; // The transaction would keep the other from writing at all.
        }
        let db = connect(url);
        let storage = LaravelStore::on(db.clone());
        let races = Races::start(&storage).await;
        let [first, second] = races.same_slug_in_plain_writes("hello");
        let other = LaravelStore::on(connect(url));

        let result: laravel::Result<()> = db
            .transaction(async |_| {
                db.table("posts").count().await?;
                other.apply(&first).await?;
                storage.apply(&second).await?;
                Ok(())
            })
            .await;
        let error = result.unwrap_err();
        match error.downcast_ref() {
            Some(Error::Duplicate { kind: "post", .. }) => {}
            // MariaDB refuses to write in a transaction that began before the other's. Whoever began it has to
            // learn that starting over helps.
            Some(Error::Conflict { kind: "change log", .. }) => {}
            _ => panic!("{error:#}"),
        }
        let posts = db.table("posts").filter(col("slug").eq("hello")).count().await.unwrap();
        assert_eq!(posts, 1);
    })
    .await;
}

/// A new version of the site changes a table while this one still answers, after a transaction here has begun. MySQL doesn't read
/// the table in that one any more, and says that starting over helps.
#[tokio::test]
async fn a_save_starts_over_when_a_table_changes_under_it() {
    with_site(async |url| {
        if url.starts_with("sqlite") {
            return; // The transaction would keep the other from writing at all.
        }
        let db = connect(url);
        let storage = LaravelStore::on(db.clone());
        let [first, _] = Races::start(&storage).await.same_slug("hello").await;
        let other = connect(url);

        let result: laravel::Result<()> = db
            .transaction(async |_| {
                // From here on, it sees the database as it was now.
                db.table("setup").count().await?;
                other
                    .query("ALTER TABLE posts ADD COLUMN only_later INTEGER NULL")
                    .statement()
                    .await?;
                storage.apply(&first).await?;
                Ok(())
            })
            .await;
        if let Err(error) = result {
            assert!(
                matches!(error.downcast_ref(), Some(Error::Conflict { kind: "change log", .. })),
                "{error:#}"
            );
            storage.apply(&first).await.unwrap();
        }
        let posts = db.table("posts").filter(col("slug").eq("hello")).count().await.unwrap();
        assert_eq!(posts, 1);
    })
    .await;
}
