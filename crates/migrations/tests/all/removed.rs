//! What an upgrade removed is deleted after 90 days. Going back then says so, and only goes on when that
//! is accepted.

use crate::support::*;
use componentor_migrations::testing::{connect, execute, fill, pass_days, rows, schema, with_database};
use componentor_migrations::{Direction, Migration, Migrator, Plan, Releases, Sequence, Step, was_deleted};
use laravel::db::schema::Blueprint;
use laravel::db::{Connection, Driver};

const REMOVED: [&str; 2] = ["column posts.open", "table tags"];

/// A blog with rows from before `3_cleanup`, which removes a column and a table.
async fn upgraded(db: &Connection) -> Migrator<'static> {
    let migrator = Migrator::new(db.clone(), &BLOG);
    migrator.forward(Some(release("0.2.0")), quiet()).await.unwrap();
    let list = db.schema().has_table("migration_asides").await.unwrap();
    assert!(!list, "an ordinary upgrade makes no table for this");
    fill(db, 10).await;
    execute(db, "UPDATE posts SET open = NOT open".into()).await;
    migrator.forward(None, quiet()).await.unwrap();
    migrator
}

async fn upgraded_long_ago(db: &Connection) -> Migrator<'static> {
    let migrator = upgraded(db).await;
    pass_days(db, 90).await;
    assert_eq!(migrator.clean_up().await.unwrap().len(), 2);
    migrator
}

async fn what(migrator: &Migrator<'_>, by: Direction) -> Vec<String> {
    let mut found = migrator.set_aside().await.unwrap();
    found.retain(|set_aside| set_aside.by == by);
    let mut what: Vec<_> = found.into_iter().map(|set_aside| set_aside.what).collect();
    what.sort();
    what
}

fn lost(plan: &Plan) -> Vec<&str> {
    plan.lost().map(|(_, what)| what).collect()
}

async fn everything(db: &Connection) -> impl PartialEq + std::fmt::Debug + use<> {
    let steps = db.table("migration_steps").order_by("name").pluck::<i64>("finished");
    (schema(db).await, rows(db).await, steps.await.unwrap())
}

async fn count(db: &Connection, sql: &str) -> i64 {
    db.query(laravel::db::AssertSqlSafe(sql.to_owned()))
        .scalar::<i64>()
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn it_goes_after_90_days_and_not_before() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = upgraded(&db).await;
        assert_eq!(what(&migrator, Direction::Forward).await, REMOVED);
        assert_eq!(what(&migrator, Direction::Back).await, [""; 0]);
        let left = everything(&db).await;

        pass_days(&db, 89).await;
        assert_eq!(migrator.clean_up().await.unwrap(), [""; 0]);
        assert_eq!(what(&migrator, Direction::Forward).await, REMOVED);
        assert_eq!(lost(&migrator.plan_back(release("0.1.0")).await.unwrap()), [""; 0]);

        pass_days(&db, 1).await;
        let mut deleted = migrator.clean_up().await.unwrap();
        deleted.sort();
        assert_eq!(deleted, REMOVED);
        assert_eq!(migrator.set_aside().await.unwrap(), []);
        let tables = db.schema().tables().await.unwrap();
        assert!(
            tables.iter().all(|table| !table.name.starts_with("aside_")),
            "{tables:?}"
        );
        assert_eq!(everything(&db).await, left, "the rest is untouched");
        assert_eq!(migrator.clean_up().await.unwrap(), [""; 0]);
    })
    .await;
}

/// Until it's deleted it comes back, however long ago that was. The next upgrade starts a time of its
/// own.
#[tokio::test]
async fn what_is_past_its_time_but_still_there_comes_back() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = upgraded(&db).await;
        let before = (schema(&db).await, rows(&db).await);
        pass_days(&db, 200).await;
        assert!(!was_deleted(&db, "table tags").await.unwrap(), "it's still set aside");
        migrator.back(release("0.2.0"), quiet()).await.unwrap();
        assert_eq!(count(&db, "SELECT COUNT(*) FROM tags").await, 3);
        assert!(!was_deleted(&db, "table tags").await.unwrap());
        migrator.forward(None, quiet()).await.unwrap();
        assert_eq!((schema(&db).await, rows(&db).await), before);
        assert_eq!(migrator.clean_up().await.unwrap(), [""; 0]);
        assert_eq!(what(&migrator, Direction::Forward).await, REMOVED);
    })
    .await;
}

#[tokio::test]
async fn going_back_without_the_data_is_refused_before_anything_changes() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = upgraded_long_ago(&db).await;
        let before = everything(&db).await;

        let plan = migrator.plan_back(release("0.1.0")).await.unwrap();
        assert_eq!(names(&plan), ["4_links", "3_cleanup", "2_subtitle"]);
        assert_eq!(plan.migrations[1].lost, ["table tags", "column posts.open"]);
        assert_eq!(lost(&plan).len(), 2);
        let of_status: Vec<_> = migrator
            .status()
            .await
            .unwrap()
            .into_iter()
            .map(|status| status.lost.len())
            .collect();
        assert_eq!(of_status, [0, 0, 0, 2, 0]);

        let error = migrator.back(release("0.1.0"), quiet()).await.unwrap_err().to_string();
        for part in [
            "table tags (removed by `3_cleanup`), column posts.open (removed by `3_cleanup`)",
            "Nothing was changed",
            "`--without-data`",
            "backup",
        ] {
            assert!(error.contains(part), "{error}");
        }
        assert_eq!(everything(&db).await, before);
        // What doesn't need the data isn't held up.
        migrator.back(release("0.3.0"), quiet()).await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn going_back_without_the_data_makes_it_anew_and_says_so() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = upgraded_long_ago(&db).await;
        let titles: Vec<String> = db.table("posts").order_by("id").pluck("title").await.unwrap();
        let plan = migrator.plan_back(release("0.2.0")).await.unwrap();

        let mut said = String::new();
        let back = migrator
            .back_without_data(release("0.2.0"), &plan, &mut |line| said.push_str(line))
            .await;
        assert_eq!(back.unwrap(), plan);

        assert!(
            said.contains("was deleted, so they come back without it: table tags, column posts.open."),
            "{said}"
        );
        assert_eq!(count(&db, "SELECT COUNT(*) FROM tags").await, 0);
        assert_eq!(
            count(&db, "SELECT COUNT(*) FROM posts WHERE open").await,
            2,
            "the default"
        );
        assert_eq!(
            db.table("posts").order_by("id").pluck::<String>("title").await.unwrap(),
            titles,
            "the rest is untouched"
        );
        assert!(was_deleted(&db, "table tags").await.unwrap());
        assert!(was_deleted(&db, "column posts.open").await.unwrap());
        assert!(!was_deleted(&db, "column posts.title").await.unwrap());

        // From here on it's ordinary data again, with a time of its own.
        execute(&db, "INSERT INTO tags (name) VALUES ('later')".into()).await;
        let again = migrator.plan_forward(None).await.unwrap();
        assert!(again.migrations.iter().all(|planned| planned.starts_over.is_empty()));
        migrator.forward(None, quiet()).await.unwrap();
        assert_eq!(migrator.clean_up().await.unwrap(), [""; 0]);
        assert_eq!(what(&migrator, Direction::Forward).await, REMOVED);
        migrator.back(release("0.2.0"), quiet()).await.unwrap();
        assert_eq!(count(&db, "SELECT COUNT(*) FROM tags").await, 1);
        assert!(!was_deleted(&db, "table tags").await.unwrap());
    })
    .await;
}

/// The permission is for what the plan showed. More may be deleted before the run begins.
#[tokio::test]
async fn only_what_was_accepted_may_be_lost() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = upgraded(&db).await;
        let earlier = migrator.plan_back(release("0.2.0")).await.unwrap();
        pass_days(&db, 90).await;
        migrator.clean_up().await.unwrap();
        let before = everything(&db).await;
        let mut part = migrator.plan_back(release("0.2.0")).await.unwrap();
        for planned in &mut part.migrations {
            planned.lost.retain(|what| what != "table tags");
        }
        for accepted in [&earlier, &part] {
            let run = migrator.back_without_data(release("0.2.0"), accepted, quiet());
            let error = run.await.unwrap_err().to_string();
            assert!(error.contains("table tags (removed by"), "{error}");
        }
        assert_eq!(everything(&db).await, before);
    })
    .await;
}

/// Whether the data is there decides, not what is written down.
#[tokio::test]
async fn data_that_is_missing_without_a_word_is_lost_too() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = upgraded(&db).await;
        for removed in migrator.set_aside().await.unwrap() {
            db.schema().drop(removed.table).await.unwrap();
        }
        db.schema().drop("migration_asides").await.unwrap();
        let plan = migrator.plan_back(release("0.2.0")).await.unwrap();
        assert_eq!(lost(&plan), ["table tags", "column posts.open"]);
        assert!(migrator.back(release("0.2.0"), quiet()).await.is_err());
        migrator
            .back_without_data(release("0.2.0"), &plan, quiet())
            .await
            .unwrap();
        assert!(was_deleted(&db, "table tags").await.unwrap());
    })
    .await;
}

/// A clean-up that stopped after deciding is finished first, so nobody gets a part of the data.
#[tokio::test]
async fn half_a_clean_up_is_finished_before_going_back() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = upgraded(&db).await;
        execute(&db, "UPDATE migration_asides SET deleted = 5".into()).await;
        assert_eq!(migrator.set_aside().await.unwrap(), []);
        let plan = migrator.plan_back(release("0.2.0")).await.unwrap();
        assert_eq!(lost(&plan).len(), 2);
        assert!(migrator.back(release("0.2.0"), quiet()).await.is_err());
        migrator
            .back_without_data(release("0.2.0"), &plan, quiet())
            .await
            .unwrap();
        assert_eq!(count(&db, "SELECT COUNT(*) FROM tags").await, 0);
    })
    .await;
}

/// A stopped program can leave the time of an earlier upgrade behind.
#[tokio::test]
async fn an_old_time_is_never_used_for_new_data() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = upgraded(&db).await;
        let old = migrator.set_aside().await.unwrap();
        migrator.back(release("0.2.0"), quiet()).await.unwrap();
        for old in old {
            let deleted = if old.what == "table tags" { "2" } else { "NULL" };
            execute(
                &db,
                format!(
                    "INSERT INTO migration_asides (name, sequence, migration, what, by_upgrade, since, days, deleted) \
                     VALUES ('{}', 'blog', '{}', '{}', {}, 1, 90, {deleted})",
                    old.table,
                    old.migration,
                    old.what,
                    if db.driver() == Driver::Postgres { "TRUE" } else { "1" }
                ),
            )
            .await;
        }
        migrator.forward(None, quiet()).await.unwrap();
        assert_eq!(migrator.clean_up().await.unwrap(), [""; 0]);
        assert_eq!(what(&migrator, Direction::Forward).await, REMOVED);
        migrator.back(release("0.2.0"), quiet()).await.unwrap();
    })
    .await;
}

/// As by a program from before times were written down.
#[tokio::test]
async fn without_a_time_it_counts_from_when_it_is_first_seen() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = upgraded(&db).await;
        db.schema().drop("migration_asides").await.unwrap();
        let found = migrator.set_aside().await.unwrap();
        assert_eq!(found.len(), 2);
        assert!(
            found
                .iter()
                .all(|set_aside| set_aside.until.is_none() && set_aside.by == Direction::Forward)
        );
        // An older program can't be sure whose they are.
        let older = Migrator::new(db.clone(), &BLOG_0_1);
        assert_eq!(older.clean_up().await.unwrap(), [""; 0]);
        assert_eq!(older.set_aside().await.unwrap(), []);

        assert_eq!(migrator.clean_up().await.unwrap(), [""; 0]);
        let found = migrator.set_aside().await.unwrap();
        assert!(found.iter().all(|set_aside| set_aside.until.is_some()));
        pass_days(&db, 89).await;
        assert_eq!(migrator.clean_up().await.unwrap(), [""; 0]);
        pass_days(&db, 1).await;
        // The older one goes by what is written down.
        assert_eq!(older.clean_up().await.unwrap().len(), 2);
        assert_eq!(lost(&migrator.plan_back(release("0.0.0")).await.unwrap()).len(), 2);
    })
    .await;
}

/// `2_rename` copies a column, and `3_drop` removes the old one a release later. The way back of the
/// copy reads the old column.
static RENAMED: Sequence = Sequence::new(
    "renamed",
    "0.3.0",
    &[
        Releases::new("0.1.0", &[], &[Migration::new("1_pages.rs", pages)]),
        Releases::new("0.2.0", &[], &[Migration::new("2_rename.rs", rename)]),
        Releases::new("0.3.0", &[], &[Migration::new("3_drop.rs", drop_old)]),
    ],
);

fn pages(step: &mut Step) {
    step.add_table("pages", |table| {
        table.big_integer("id").primary();
        table.string("name").length(50).default("");
        table.string("shown").length(50).default("");
    });
}

fn rename(step: &mut Step) {
    step.write(name_to_shown, shown_from_name);
}

fn drop_old(step: &mut Step) {
    step.remove_column("pages", "name", |table| {
        table.string("name").length(50).default("");
    });
}

async fn name_to_shown(db: &Connection) -> laravel::Result<()> {
    db.query("UPDATE pages SET shown = name").update().await?;
    Ok(())
}

async fn shown_from_name(db: &Connection) -> laravel::Result<()> {
    if was_deleted(db, "column pages.name").await? {
        return Ok(());
    }
    db.query("UPDATE pages SET shown = name").update().await?;
    Ok(())
}

/// Otherwise it would write the defaults over the only good values. It still knows when an earlier run
/// ended between the two.
#[tokio::test]
async fn a_function_for_the_way_back_can_ask_whether_the_data_is_there() {
    for in_between in [false, true] {
        with_database(async |url| {
            let db = connect(url);
            let migrator = Migrator::new(db.clone(), &RENAMED);
            migrator.forward(Some(release("0.1.0")), quiet()).await.unwrap();
            execute(&db, "INSERT INTO pages (id, name) VALUES (1, 'About us')".into()).await;
            migrator.forward(None, quiet()).await.unwrap();

            // With the data, it's an ordinary way back.
            let plan = migrator.plan_back(release("0.1.0")).await.unwrap();
            assert!(plan.migrations.iter().all(|planned| !planned.may_miss_data));
            execute(&db, "UPDATE pages SET shown = 'changed'".into()).await;
            migrator.back(release("0.1.0"), quiet()).await.unwrap();
            assert_eq!(shown(&db).await, ["About us"]);
            migrator.forward(None, quiet()).await.unwrap();

            pass_days(&db, 90).await;
            migrator.clean_up().await.unwrap();
            let mut plan = migrator.plan_back(release("0.1.0")).await.unwrap();
            let may_miss_data: Vec<_> = plan.migrations.iter().map(|planned| planned.may_miss_data).collect();
            assert_eq!(may_miss_data, [false, true]);
            if in_between {
                migrator
                    .back_without_data(release("0.2.0"), &plan, quiet())
                    .await
                    .unwrap();
                plan = migrator.plan_back(release("0.1.0")).await.unwrap();
                assert_eq!(lost(&plan), [""; 0]);
                assert!(plan.migrations[0].may_miss_data, "it's still missing");
            }
            migrator
                .back_without_data(release("0.1.0"), &plan, quiet())
                .await
                .unwrap();
            assert_eq!(shown(&db).await, ["About us"]);
        })
        .await;
    }
}

async fn shown(db: &Connection) -> Vec<String> {
    db.table("pages").pluck("shown").await.unwrap()
}

/// `remove_column` asks for a definition that is nullable or has a default. PostgreSQL and SQLite refuse
/// another, so the author's tests find it. MySQL and MariaDB fill in an empty value of their own.
#[tokio::test]
async fn a_required_column_without_a_default_is_never_half_made() {
    fn drop_required(step: &mut Step) {
        step.remove_column("pages", "name", |table| {
            table.string("name").length(50);
        });
    }
    static REQUIRED: Sequence = Sequence::new(
        "renamed",
        "0.2.0",
        &[
            Releases::new("0.1.0", &[], &[Migration::new("1_pages.rs", pages)]),
            Releases::new("0.2.0", &[], &[Migration::new("2_drop.rs", drop_required)]),
        ],
    );
    with_database(async |url| {
        let db = connect(url);
        let migrator = Migrator::new(db.clone(), &REQUIRED);
        migrator.forward(None, quiet()).await.unwrap();
        execute(&db, "INSERT INTO pages (id, shown) VALUES (1, 'About us')".into()).await;
        pass_days(&db, 90).await;
        migrator.clean_up().await.unwrap();
        let before = everything(&db).await;
        let plan = migrator.plan_back(release("0.1.0")).await.unwrap();
        let run = migrator.back_without_data(release("0.1.0"), &plan, quiet()).await;
        if matches!(db.driver(), Driver::MySql | Driver::MariaDb) {
            run.unwrap();
            assert_eq!(count(&db, "SELECT COUNT(*) FROM pages WHERE name = ''").await, 1);
        } else {
            let error = format!("{:#}", run.unwrap_err());
            assert!(error.contains("None of its changes were kept"), "{error}");
            assert_eq!(everything(&db).await, before);
        }
        migrator.forward(None, quiet()).await.unwrap();
        assert_eq!(shown(&db).await, ["About us"]);
    })
    .await;
}

/// The definition is the whole table, so an index that was added later belongs in it.
#[tokio::test]
async fn a_removed_table_comes_back_with_its_indexes() {
    fn table(table: &mut Blueprint) {
        table.id();
        table.string("name").length(50).unique();
        table.integer("rank").default(0);
        table.index("rank");
    }
    fn add(step: &mut Step) {
        step.add_table("things", |table| {
            table.id();
            table.string("name").length(50).unique();
        });
        step.add_column("things", "rank", |table| {
            table.integer("rank").default(0);
        });
        step.add_index("things", "rank");
    }
    fn remove(step: &mut Step) {
        step.remove_table("things", table);
    }
    static THINGS: Sequence = Sequence::new(
        "things",
        "0.2.0",
        &[
            Releases::new("0.1.0", &[], &[Migration::new("1_add.rs", add)]),
            Releases::new("0.2.0", &[], &[Migration::new("2_remove.rs", remove)]),
        ],
    );
    with_database(async |url| {
        componentor_migrations::testing::assert_goes_both_ways(&connect(url), &THINGS).await;
    })
    .await;
}

/// Many copies clean up while others upgrade and go back. Nobody gets half of the data, and whoever goes
/// back without it has accepted that.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn copies_clean_up_at_once_while_others_go_back() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = upgraded(&db).await;
        for round in 0..6 {
            let old = round % 2 == 0;
            // A tag to recognize, set aside a moment ago or 90 days ago.
            migrator.back(release("0.2.0"), quiet()).await.unwrap();
            execute(&db, "DELETE FROM tags".into()).await;
            execute(&db, "INSERT INTO tags (name) VALUES ('kept')".into()).await;
            execute(&db, "UPDATE posts SET open = NOT open WHERE open".into()).await;
            migrator.forward(None, quiet()).await.unwrap();
            if old {
                pass_days(&db, 90).await;
            }
            let cleaners: Vec<_> = (0..4)
                .map(|_| {
                    let migrator = Migrator::new(connect(url), &BLOG);
                    tokio::spawn(async move { migrator.clean_up().await.unwrap().len() })
                })
                .collect();
            let goers: Vec<_> = (0..3)
                .map(|_| {
                    let migrator = Migrator::new(connect(url), &BLOG);
                    tokio::spawn(async move { migrator.back(release("0.2.0"), quiet()).await })
                })
                .collect();
            let (mut deleted, mut refused, mut undone) = (0, 0, 0);
            for cleaner in cleaners {
                deleted += cleaner.await.unwrap();
            }
            for goer in goers {
                match goer.await.unwrap() {
                    Ok(plan) => undone += plan.migrations.len(),
                    Err(error) => {
                        assert!(error.to_string().contains("Nothing was changed"), "{error:#}");
                        refused += 1;
                    }
                }
            }
            let place = format!("round {round}: {deleted} deleted, {refused} refused, {undone} undone");
            if deleted == 0 {
                assert_eq!((refused, undone), (0, 2), "{place}");
                assert_eq!(
                    count(&db, "SELECT COUNT(*) FROM tags WHERE name = 'kept'").await,
                    1,
                    "{place}"
                );
                assert_eq!(count(&db, "SELECT COUNT(*) FROM posts WHERE open").await, 0, "{place}");
            } else {
                assert!(old, "{place}");
                assert_eq!((deleted, refused, undone), (2, 3, 0), "{place}");
                let plan = migrator.plan_back(release("0.2.0")).await.unwrap();
                let goers: Vec<_> = (0..3)
                    .map(|_| {
                        let (migrator, plan) = (Migrator::new(connect(url), &BLOG), plan.clone());
                        tokio::spawn(async move {
                            let run = migrator.back_without_data(release("0.2.0"), &plan, quiet());
                            run.await.unwrap().migrations.len()
                        })
                    })
                    .collect();
                let mut undone = 0;
                for goer in goers {
                    undone += goer.await.unwrap();
                }
                assert_eq!(undone, 2, "one does it, and the others find nothing left: {place}");
                assert_eq!(count(&db, "SELECT COUNT(*) FROM tags").await, 0, "{place}");
            }
            migrator.forward(None, quiet()).await.unwrap();
        }
    })
    .await;
}

/// If the time came after the data moved, a program that stopped between the two would leave an older
/// time, and the clean-up would delete new data too soon. The other databases do both or neither.
#[tokio::test]
async fn the_time_is_written_before_the_data_moves() {
    fn notes(step: &mut Step) {
        step.add_table("notes", |table| {
            table.string("text").length(50).default("");
            table.string("color").length(50).default("");
        });
    }
    // The values can't be copied, because the table has no primary key.
    fn drop_text(step: &mut Step) {
        step.remove_column("notes", "text", |table| {
            table.string("text").length(50).default("");
        });
    }
    static NOTES: Sequence = Sequence::new(
        "notes",
        "0.2.0",
        &[
            Releases::new("0.1.0", &[], &[Migration::new("1_notes.rs", notes)]),
            Releases::new("0.2.0", &[], &[Migration::new("2_drop.rs", drop_text)]),
        ],
    );
    with_database(async |url| {
        let db = connect(url);
        let migrator = Migrator::new(db.clone(), &NOTES);
        let error = format!("{:#}", migrator.forward(None, quiet()).await.unwrap_err());
        assert!(error.contains("no primary key"), "{error}");
        let tables = db.schema().tables().await.unwrap();
        assert!(
            tables.iter().all(|table| !table.name.starts_with("aside_")),
            "{tables:?}"
        );
        if matches!(db.driver(), Driver::MySql | Driver::MariaDb) {
            let noted = "SELECT COUNT(*) FROM migration_asides WHERE what = 'column notes.text'";
            assert_eq!(count(&db, noted).await, 1);
        }
    })
    .await;
}
