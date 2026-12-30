//! A process can die between any two statements. MySQL and MariaDB keep what was done until then, so
//! these tests continue from every such place. The other databases never get there, but the rules are
//! the same, so the tests run on all of them.

use laravel::db::schema::Blueprint;

use super::*;
use crate::aside::Aside;
use crate::testing::{connect, fill, pass_days, rows, schema, with_database, with_databases};
use crate::{Migration, Releases, Step};

static SEQUENCE: Sequence = Sequence::new(
    "test",
    "0.2.0",
    &[
        Releases::new("0.1.0", &[], &[Migration::new("1_start.rs", start)]),
        Releases::new("0.2.0", &[], &[Migration::new("2_everything.rs", everything)]),
    ],
);

fn start(step: &mut Step) {
    step.add_table("posts", |table| {
        table.id();
        table.string("title").length(50);
        table.integer("position").default(0);
        table.jsonb("words");
        table.index("title");
    });
    step.add_table("old", old_table);
}

fn old_table(table: &mut Blueprint) {
    table.id();
    table.string("name").length(50).unique();
}

fn everything(step: &mut Step) {
    step.add_table("tags", |table| {
        table.id();
        table.string("name").length(50).unique();
        table.index(["id", "name"]);
    })
    .filled_by(first_tag);
    step.add_column("posts", "subtitle", |table| {
        table.string("subtitle").length(50).nullable();
    })
    .filled_by(subtitles);
    step.allow_deep_json("posts", "words");
    step.add_index("posts", "subtitle");
    step.remove_index("posts", "title");
    step.write(one_down, one_up);
    step.remove_column("posts", "title", |table| {
        table.string("title").length(50).default("");
    });
    step.remove_table("old", old_table);
}

async fn first_tag(db: &Connection) -> laravel::Result<()> {
    db.query("INSERT INTO tags (id, name) VALUES (1, 'news')")
        .insert()
        .await?;
    Ok(())
}

async fn subtitles(db: &Connection) -> laravel::Result<()> {
    db.query("UPDATE posts SET subtitle = title").update().await?;
    Ok(())
}

async fn one_down(db: &Connection) -> laravel::Result<()> {
    db.query("UPDATE posts SET position = position + 1").update().await?;
    Ok(())
}

async fn one_up(db: &Connection) -> laravel::Result<()> {
    db.query("UPDATE posts SET position = position - 1").update().await?;
    Ok(())
}

type Content = (
    BTreeMap<String, Vec<String>>,
    BTreeMap<String, Vec<Vec<Option<String>>>>,
);

async fn content(db: &Connection) -> Content {
    (schema(db).await, rows(db).await)
}

fn release(text: &str) -> Release {
    text.parse().unwrap()
}

/// Leave the last migration as a process leaves it that dies at the change `index` on its way in
/// `direction`: before the change, or after it but before writing that down.
async fn die_at(db: &Connection, index: usize, direction: Direction, after: bool) {
    let listed = SEQUENCE.find("2_everything").unwrap();
    let operations = listed.operations(&SEQUENCE);
    let forward = direction == Direction::Forward;
    let order: Vec<usize> = if forward {
        (0..index).collect()
    } else {
        (index + 1..operations.len()).rev().collect()
    };
    for done in order {
        operations[done].run(db, forward, false).await.unwrap();
    }
    let operation = &operations[index];
    // Rows are written together with the record, so there is no "after" for them.
    let underway = !operation.only_writes(forward);
    if underway && after {
        operation.run(db, forward, false).await.unwrap();
    }
    let record = Record {
        release: listed.release,
        usable_from: listed.usable_from,
        operations: count(operations.len()),
        finished: count(if underway || forward { index } else { index + 1 }),
        underway,
        is_written: !forward,
    };
    let records = Records {
        db,
        sequence: SEQUENCE.name,
    };
    records.save(listed.name, &record).await.unwrap();
}

#[tokio::test]
async fn it_continues_from_wherever_a_process_died_in_either_direction() {
    let changes = SEQUENCE.find("2_everything").unwrap().operations(&SEQUENCE).len();
    // MariaDB remembers every column that a table ever had, so each place gets a new database.
    with_databases(changes, async |index, url| {
        continue_after_dying_at(&connect(url), index).await;
    })
    .await;
}

async fn continue_after_dying_at(db: &Connection, index: usize) {
    let migrator = Migrator::new(db.clone(), &SEQUENCE);
    let silent = &mut |_: &str| {};
    let first = release("0.1.0");
    migrator.forward(None, silent).await.unwrap();
    fill(db, 10).await;
    db.query("DELETE FROM tags WHERE id = 1").delete().await.unwrap();
    let newer = content(db).await;
    migrator.back(first, silent).await.unwrap();
    let older = content(db).await;
    assert_ne!(newer, older);

    for after in [false, true] {
        let place = format!("change {index}, after: {after}");
        die_at(db, index, Direction::Forward, after).await;
        let plan = migrator.forward(None, silent).await.expect(&place);
        assert!(plan.migrations[0].halfway, "{place}");
        assert_eq!(content(db).await, newer, "forward, then forward: {place}");

        die_at(db, index, Direction::Back, after).await;
        migrator.back(first, silent).await.expect(&place);
        assert_eq!(content(db).await, older, "back, then back: {place}");

        die_at(db, index, Direction::Forward, after).await;
        migrator.back(first, silent).await.expect(&place);
        assert_eq!(content(db).await, older, "forward, then back: {place}");

        migrator.forward(None, silent).await.expect(&place);
        die_at(db, index, Direction::Back, after).await;
        migrator.forward(None, silent).await.expect(&place);
        assert_eq!(content(db).await, newer, "back, then forward: {place}");

        migrator.back(first, silent).await.expect(&place);
        assert_eq!(content(db).await, older, "a clean way back: {place}");
    }
}

/// The same without the data that the upgrade removed. A run that continues needs the permission again,
/// for as long as there is something to lose.
#[tokio::test]
async fn it_continues_from_wherever_a_process_died_without_the_data() {
    let changes = SEQUENCE.find("2_everything").unwrap().operations(&SEQUENCE).len();
    with_databases(changes, async |index, url| {
        continue_without_the_data(&connect(url), index).await;
    })
    .await;
}

async fn continue_without_the_data(db: &Connection, index: usize) {
    let migrator = Migrator::new(db.clone(), &SEQUENCE);
    let silent = &mut |_: &str| {};
    let first = release("0.1.0");
    migrator.forward(Some(first), silent).await.unwrap();
    fill(db, 10).await;
    migrator.forward(None, silent).await.unwrap();
    let newer = schema(db).await;
    migrator.back(first, silent).await.unwrap();
    let older = schema(db).await;
    migrator.forward(None, silent).await.unwrap();

    for (after, forward) in [(false, false), (true, false), (false, true), (true, true)] {
        let place = format!("change {index}, after: {after}, then forward: {forward}");
        pass_days(db, 90).await;
        migrator.clean_up().await.unwrap();
        let everything = migrator.plan_back(first).await.unwrap();
        assert_eq!(
            everything.migrations[0].lost,
            ["table old", "column posts.title"],
            "{place}"
        );

        die_at(db, index, Direction::Back, after).await;
        if forward {
            migrator.forward(None, silent).await.expect(&place);
            assert_eq!(schema(db).await, newer, "{place}");
        }
        let plan = migrator.plan_back(first).await.unwrap();
        if plan.lost().next().is_some() {
            let before = content(db).await;
            assert!(migrator.back(first, silent).await.is_err(), "{place}");
            assert_eq!(content(db).await, before, "{place}");
        }
        // What the first plan showed is enough, wherever the run stopped.
        migrator
            .back_without_data(first, &everything, silent)
            .await
            .expect(&place);
        assert_eq!(schema(db).await, older, "{place}");
        let titles: Vec<String> = db.table("posts").pluck("title").await.unwrap();
        assert_eq!(titles, ["", ""], "{place}");
        assert!(!db.table("old").exists().await.unwrap(), "{place}");

        migrator.forward(None, silent).await.expect(&place);
        assert_eq!(schema(db).await, newer, "{place}");
        let left = migrator.set_aside().await.unwrap();
        assert_eq!(left.len(), 2, "both are set aside anew: {place}");
    }
}

/// MySQL and MariaDB add the indexes after the table, so a process can die with only some of them.
#[tokio::test]
async fn a_table_without_all_its_indexes_is_made_again() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = Migrator::new(db.clone(), &SEQUENCE);
        let silent = &mut |_: &str| {};
        migrator.forward(None, silent).await.unwrap();
        let whole = schema(&db).await;
        for forward in [true, false] {
            migrator.back(release("0.1.0"), silent).await.unwrap();
            db.schema()
                .drop(Aside::new("test", "2_everything", 0, "tags").name)
                .await
                .unwrap();
            db.schema()
                .create("tags", |table| {
                    table.id();
                    table.string("name").length(50);
                })
                .await
                .unwrap();
            let records = Records {
                db: &db,
                sequence: SEQUENCE.name,
            };
            let listed = SEQUENCE.find("2_everything").unwrap();
            let underway = Record {
                release: listed.release,
                usable_from: listed.usable_from,
                operations: count(listed.operations(&SEQUENCE).len()),
                finished: 0,
                underway: true,
                is_written: false,
            };
            records.save(listed.name, &underway).await.unwrap();

            if !forward {
                migrator.back(release("0.1.0"), silent).await.unwrap();
            }
            migrator.forward(None, silent).await.unwrap();

            assert_eq!(schema(&db).await, whole);
        }
    })
    .await;
}

/// The same on the way back, when the data that an upgrade removed is gone. Whichever way it continues, the
/// next way back finds a whole table.
#[tokio::test]
async fn a_removed_table_without_all_its_indexes_is_made_again() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = Migrator::new(db.clone(), &SEQUENCE);
        let silent = &mut |_: &str| {};
        let first = release("0.1.0");
        migrator.forward(None, silent).await.unwrap();
        migrator.back(first, silent).await.unwrap();
        let whole = schema(&db).await;
        let last = SEQUENCE.find("2_everything").unwrap().operations(&SEQUENCE).len() - 1;
        for forward in [false, true] {
            migrator.forward(None, silent).await.unwrap();
            pass_days(&db, 90).await;
            migrator.clean_up().await.unwrap();
            let plan = migrator.plan_back(first).await.unwrap();
            die_at(&db, last, Direction::Back, false).await;
            let lost = async || migrator.plan_back(first).await.unwrap().migrations[0].lost.clone();
            assert_eq!(lost().await, ["table old", "column posts.title"], "it isn't made yet");
            db.schema()
                .create("old", |table| {
                    table.id();
                    table.string("name").length(50);
                })
                .await
                .unwrap();
            assert_eq!(
                lost().await,
                ["column posts.title"],
                "it's made, and nothing more is lost"
            );

            if forward {
                migrator.forward(None, silent).await.unwrap();
            }
            migrator.back_without_data(first, &plan, silent).await.unwrap();

            assert_eq!(schema(&db).await, whole, "forward: {forward}");
        }
    })
    .await;
}

/// The values are copied before the column goes. A copy that isn't complete is made again.
#[tokio::test]
async fn an_unfinished_copy_of_a_column_is_not_trusted() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = Migrator::new(db.clone(), &SEQUENCE);
        let silent = &mut |_: &str| {};
        migrator.forward(None, silent).await.unwrap();
        fill(&db, 10).await;
        let whole = content(&db).await;
        let aside = Aside::new("test", "2_everything", 2, "posts_subtitle");
        db.query(laravel::db::AssertSqlSafe(format!(
            "CREATE TABLE {}_new AS SELECT id, subtitle FROM posts WHERE id < 0",
            aside.name
        )))
        .statement()
        .await
        .unwrap();

        migrator.back(release("0.1.0"), silent).await.unwrap();
        assert!(
            db.schema().has_table(&aside.name).await.unwrap(),
            "the test uses the right name"
        );
        migrator.forward(None, silent).await.unwrap();

        assert_eq!(content(&db).await, whole);
    })
    .await;
}

/// A run that doesn't touch a half-finished migration must not report success.
#[tokio::test]
async fn a_migration_that_stopped_halfway_is_never_passed_over() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = Migrator::new(db.clone(), &SEQUENCE);
        let silent = &mut |_: &str| {};
        migrator.forward(Some(release("0.1.0")), silent).await.unwrap();
        die_at(&db, 3, Direction::Forward, true).await;

        for result in [
            migrator.forward(Some(release("0.1.0")), silent).await,
            migrator.back(release("0.2.0"), silent).await,
        ] {
            let error = result.unwrap_err().to_string();
            assert!(error.contains("`2_everything` stopped halfway"), "{error}");
            assert!(error.contains("version 0.2.0 or newer"), "{error}");
        }
        let State::Halfway { finished: 3, of } = migrator.status().await.unwrap()[1].state else {
            panic!("the status doesn't show it");
        };
        assert!(of > 3);
        migrator.forward(None, silent).await.unwrap();
    })
    .await;
}

/// Continuing with other changes than it began with would leave a mixture.
#[tokio::test]
async fn a_migration_that_was_changed_while_halfway_is_refused() {
    fn shorter(step: &mut Step) {
        step.add_index("posts", "position");
    }
    static CHANGED: Sequence = Sequence::new(
        "test",
        "0.2.0",
        &[
            Releases::new("0.1.0", &[], &[Migration::new("1_start.rs", start)]),
            Releases::new("0.2.0", &[], &[Migration::new("2_everything.rs", shorter)]),
        ],
    );
    with_database(async |url| {
        let db = connect(url);
        let silent = &mut |_: &str| {};
        Migrator::new(db.clone(), &SEQUENCE)
            .forward(Some(release("0.1.0")), silent)
            .await
            .unwrap();
        die_at(&db, 2, Direction::Forward, true).await;

        let error = Migrator::new(db.clone(), &CHANGED)
            .forward(None, silent)
            .await
            .unwrap_err();

        assert!(format!("{error:#}").contains("changed after it began"), "{error:#}");
    })
    .await;
}

/// Counts how often an upgrade was finished, which ends the protection of the first copy.
#[derive(Debug, Default)]
struct Counts(std::sync::atomic::AtomicUsize);

impl crate::KeepCopy for Counts {
    fn needs_word<'a>(&'a self, _: &'a Connection) -> crate::Working<'a, Option<String>> {
        Box::pin(async { Ok(None) })
    }

    fn make<'a>(
        &'a self,
        _: &'a Connection,
        _: Option<Release>,
        _: &'a mut (dyn FnMut(&str) + Send),
    ) -> crate::Working<'a, ()> {
        Box::pin(async { Ok(()) })
    }

    fn finished<'a>(&'a self, _: &'a Connection) -> crate::Working<'a, ()> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Box::pin(async { Ok(()) })
    }
}

/// An upgrade of two migrations fails at the second. Then somebody starts the older version again, which can use the
/// database and knows nothing of all that.
#[tokio::test]
async fn an_older_program_never_finishes_an_upgrade_that_it_doesnt_know() {
    fn broken(step: &mut Step) {
        step.write(fails, fails);
    }
    async fn fails(_: &Connection) -> laravel::Result<()> {
        Err(laravel::Error::msg("not today"))
    }
    fn more(step: &mut Step) {
        step.add_index("posts", "position");
    }
    const START: Migration = Migration::new("1_start.rs", start);
    const MORE: Migration = Migration::new("2_more.rs", more);
    static OLD: Sequence = Sequence::new("test", "0.1.0", &[Releases::new("0.1.0", &[], &[START])]);
    static NEW: Sequence = Sequence::new(
        "test",
        "0.2.0",
        &[
            Releases::new("0.1.0", &[], &[START]),
            Releases::new("0.2.0", &["0.1.0"], &[MORE, Migration::new("3_broken.rs", broken)]),
        ],
    );
    static FIXED: Sequence = Sequence::new(
        "test",
        "0.2.1",
        &[
            Releases::new("0.1.0", &[], &[START]),
            Releases::new("0.2.0", &["0.1.0"], &[MORE, Migration::new("3_broken.rs", harmless)]),
        ],
    );
    /// An older version that has something to do itself.
    static OLD_WITH_MORE: Sequence = Sequence::new(
        "test",
        "0.1.1",
        &[
            Releases::new("0.1.0", &[], &[START]),
            Releases::new("0.1.1", &["0.1.0"], &[Migration::new("1_x.rs", harmless)]),
        ],
    );
    fn harmless(step: &mut Step) {
        step.write(one_down, one_up);
    }
    with_database(async |url| {
        let db = connect(url);
        let silent = &mut |_: &str| {};
        let counts = Counts::default();
        let finished = || counts.0.load(std::sync::atomic::Ordering::Relaxed);
        let program = |sequence| Migrator::new(db.clone(), sequence).keeping(&counts, false);
        program(&OLD).forward(None, silent).await.unwrap();
        assert_eq!(finished(), 1);
        program(&OLD).forward(None, silent).await.unwrap();
        assert_eq!(finished(), 1, "nothing ran");
        for _ in 0..2 {
            assert!(program(&NEW).forward(None, silent).await.is_err());
            program(&OLD).forward(None, silent).await.unwrap();
            assert_eq!(finished(), 1, "the upgrade isn't over");
        }
        program(&OLD_WITH_MORE).forward(None, silent).await.unwrap();
        assert_eq!(finished(), 1, "something ran, and the upgrade still isn't over");
        db.table(crate::records::TABLE)
            .filter(laravel::db::col("name").eq("1_x"))
            .delete()
            .await
            .unwrap();
        program(&FIXED).forward(None, silent).await.unwrap();
        assert_eq!(finished(), 2);
    })
    .await;
}

/// MariaDB makes a check of its own for each JSON column, and that refuses what is deep.
#[tokio::test]
async fn a_column_takes_deep_json_afterwards_and_loses_nothing() {
    with_database(async |url| {
        let db = connect(url);
        let migrator = Migrator::new(db.clone(), &SEQUENCE);
        let silent = &mut |_: &str| {};
        let first = release("0.1.0");
        migrator.forward(Some(first), silent).await.unwrap();
        fill(&db, 10).await;
        let words = async || {
            let rows = db
                .query("SELECT CAST(words AS CHAR(300)) AS words FROM posts ORDER BY id")
                .select()
                .await;
            let rows = rows.unwrap();
            rows.iter()
                .map(|row| row.try_get::<String>("words").unwrap())
                .collect::<Vec<_>>()
        };
        let before = words().await;
        assert_eq!(before.len(), 2);
        let deep = |id: u8| {
            let words = format!("{}{}", "[".repeat(100), "]".repeat(100));
            format!("INSERT INTO posts (id, title, position, words) VALUES ({id}, 'deep', 0, '{words}')")
        };
        let refused = db.query(laravel::db::AssertSqlSafe(deep(20))).insert().await.is_err();
        assert_eq!(refused, crate::deep_json::is_mariadb(&db).await.unwrap());

        migrator.forward(None, silent).await.unwrap();
        assert_eq!(words().await[..2], before);
        let insert = deep(21).replace("title, ", "").replace("'deep', ", "");
        crate::testing::execute(&db, insert).await;
        let after = words().await;
        // The older version has it too, and the next upgrade finds nothing left to do.
        migrator.back(first, silent).await.unwrap();
        assert_eq!(words().await, after);
        migrator.forward(None, silent).await.unwrap();
        assert_eq!(words().await, after);
    })
    .await;
}
