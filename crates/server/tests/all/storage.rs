//! The Laravel storage adapter, over the tables this server's migrations create. CI runs these on
//! PostgreSQL, MySQL, MariaDB and SQLite (record 0002, decision 19).

use std::pin::pin;
use std::time::Duration;

use componentor_core::access::{Caller, Through};
use componentor_core::content::{MayEdit, field_group, post, relation, term, user};
use componentor_core::operations::{Content, EntryEdit, Find, NewEntry};
use componentor_core::ports::{Seq, Storage};
use componentor_core::{ChangeSet, Id, Kind, Query, Record, Scalar};
use componentor_storage_conformance::{
    World, access, addresses, ai_tools, cases, design, fields, for_each_access_case, for_each_address_case,
    for_each_ai_tool_case, for_each_case, for_each_design_case, for_each_field_case, for_each_language_case,
    for_each_library_case, for_each_mark_case, for_each_menu_case, for_each_operation_case, for_each_picture_case,
    for_each_picture_tool_case, for_each_row_case, for_each_save_case, for_each_template_case, for_each_term_case,
    for_each_type_case, languages, library, marks, menus, operations, picture_tools, pictures, rows, saves, templates,
    terms, types,
};
use componentor_store_laravel::LaravelStore;
use futures_util::future::join_all;
use laravel::config::database::{ConnectionConfig, Database};
use laravel::db::{self, DatabaseManager, Driver, Values, col};
use laravel::testing::prelude::*;
use tokio::time::timeout;

/// A container that can only write to its storage has no folder for temporary files, and then some changes failed.
#[laravel::test]
async fn sqlite_needs_no_folder_for_temporary_files(_app: Application) {
    let connection = db::default_connection().unwrap();
    if connection.driver() == Driver::Sqlite {
        let in_memory = "SELECT count(*) FROM pragma_compile_options WHERE compile_options = 'TEMP_STORE=2'";
        assert_eq!(connection.query(in_memory).scalar::<i64>().await.unwrap(), Some(1));
    }
}

macro_rules! conformance {
    ($case:ident) => {
        #[laravel::test]
        async fn $case(_app: Application) {
            cases::$case(&LaravelStore::new()).await;
        }
    };
}

for_each_case!(conformance);

macro_rules! language_conformance {
    ($case:ident) => {
        #[laravel::test]
        async fn $case(_app: Application) {
            languages::$case(&LaravelStore::new()).await;
        }
    };
}

for_each_language_case!(language_conformance);

macro_rules! term_conformance {
    ($case:ident) => {
        #[laravel::test]
        async fn $case(_app: Application) {
            terms::$case(&LaravelStore::new()).await;
        }
    };
}

for_each_term_case!(term_conformance);

macro_rules! field_conformance {
    ($case:ident) => {
        #[laravel::test]
        async fn $case(_app: Application) {
            fields::$case(&LaravelStore::new()).await;
        }
    };
}

for_each_field_case!(field_conformance);

macro_rules! access_conformance {
    ($case:ident) => {
        #[laravel::test]
        async fn $case(_app: Application) {
            access::$case(&LaravelStore::new()).await;
        }
    };
}

for_each_access_case!(access_conformance);

macro_rules! operation_conformance {
    ($case:ident) => {
        #[laravel::test]
        async fn $case(_app: Application) {
            operations::$case(&LaravelStore::new()).await;
        }
    };
}

for_each_operation_case!(operation_conformance);

macro_rules! address_conformance {
    ($case:ident) => {
        #[laravel::test]
        async fn $case(_app: Application) {
            addresses::$case(&LaravelStore::new()).await;
        }
    };
}

for_each_address_case!(address_conformance);

macro_rules! save_conformance {
    ($case:ident) => {
        #[laravel::test]
        async fn $case(_app: Application) {
            saves::$case(&LaravelStore::new()).await;
        }
    };
}

for_each_save_case!(save_conformance);

macro_rules! row_conformance {
    ($case:ident) => {
        #[laravel::test]
        async fn $case(_app: Application) {
            rows::$case(&LaravelStore::new()).await;
        }
    };
}

for_each_row_case!(row_conformance);

macro_rules! type_conformance {
    ($case:ident) => {
        #[laravel::test]
        async fn $case(_app: Application) {
            types::$case(&LaravelStore::new()).await;
        }
    };
}

for_each_type_case!(type_conformance);

/// A slow connection and a second try can come to the site together.
#[laravel::test]
async fn copies_of_a_save_at_the_same_moment_are_one(_app: Application) {
    let storage = LaravelStore::new();
    let office = operations::Office::open(&storage).await;
    let ada = office.person("editor").await;
    let start = office.post(&ada, "Bread", &["one"]).await;
    let mut window = saves::Window::open(&office, &ada, start.id).await;
    let save = window.next(&[]);
    let new = serde_json::json!([{ "do": "insert", "at": { "end_of": null }, "block": { "type": "core/paragraph" } }]);
    let answers = join_all((0..4).map(|_| window.send(&office, &new, &save))).await;
    let answers: Vec<_> = answers.into_iter().map(Result::unwrap).collect();
    assert!(answers.iter().all(|one| one["inserted"] == answers[0]["inserted"]));
    let now = office.content().get(&ada, start.id).await.unwrap();
    assert_eq!(now.page.root().len(), 2);
}

macro_rules! mark_conformance {
    ($case:ident) => {
        #[laravel::test]
        async fn $case(_app: Application) {
            marks::$case(&LaravelStore::new()).await;
        }
    };
}

for_each_mark_case!(mark_conformance);

macro_rules! library_conformance {
    ($case:ident) => {
        #[laravel::test]
        async fn $case(_app: Application) {
            library::$case(&LaravelStore::new()).await;
        }
    };
}

for_each_library_case!(library_conformance);

macro_rules! menu_conformance {
    ($case:ident) => {
        #[laravel::test]
        async fn $case(_app: Application) {
            menus::$case(&LaravelStore::new()).await;
        }
    };
}

for_each_menu_case!(menu_conformance);

macro_rules! template_conformance {
    ($case:ident) => {
        #[laravel::test]
        async fn $case(_app: Application) {
            templates::$case(&LaravelStore::new()).await;
        }
    };
}

for_each_template_case!(template_conformance);

macro_rules! design_conformance {
    ($case:ident) => {
        #[laravel::test]
        async fn $case(_app: Application) {
            design::$case(&LaravelStore::new()).await;
        }
    };
}

for_each_design_case!(design_conformance);

macro_rules! picture_conformance {
    ($case:ident) => {
        #[laravel::test]
        async fn $case(_app: Application) {
            pictures::$case(&LaravelStore::new()).await;
        }
    };
}

for_each_picture_case!(picture_conformance);

macro_rules! picture_tool_conformance {
    ($case:ident) => {
        #[laravel::test]
        async fn $case(_app: Application) {
            picture_tools::$case(&LaravelStore::new()).await;
        }
    };
}

for_each_picture_tool_case!(picture_tool_conformance);

macro_rules! ai_tool_conformance {
    ($case:ident) => {
        #[laravel::test]
        async fn $case(_app: Application) {
            ai_tools::$case(&LaravelStore::new()).await;
        }
    };
}

for_each_ai_tool_case!(ai_tool_conformance);

/// A core call is `Send` with the native adapter, which request handlers need, although the port
/// itself promises no such thing, because browser futures aren't (record 0002, decision 10).
/// This only has to compile.
#[test]
fn core_calls_are_send_on_the_server() {
    fn assert_send<T: Send>(_: T) {}

    async fn handler(id: Id, changes: ChangeSet) -> componentor_core::Result<bool> {
        let storage = LaravelStore::new();
        storage.apply(&changes).await?;
        if let Some((post, before)) = post::load(&storage, id).await? {
            let world = World::default();
            let mut builder = world.builder();
            post::save(&storage, &mut builder, &MayEdit::EveryLanguage, &before, &post, None).await?;
        }
        let world = World::default();
        let mut builder = world.builder();
        if let Some((term, before)) = term::load(&storage, id).await? {
            term::save(&storage, &mut builder, &MayEdit::EveryLanguage, &before, &term, None).await?;
            term::set(&storage, &mut builder, &MayEdit::EveryLanguage, &before, &[id]).await?;
            term::delete(&storage, &mut builder, &MayEdit::EveryLanguage, &before).await?;
        }
        if let Some((group, before)) = field_group::load(&storage, id).await? {
            field_group::save(&storage, &mut builder, &before, &group).await?;
        }
        for user in storage.query(&Query::new(Kind::User)).await?.records {
            user::save(&storage, &mut builder, &user, user.clone()).await?;
        }
        let content = Content::new(&storage, &world);
        let caller = Caller {
            user: id,
            through: Through::Dashboard,
        };
        let entry = content.create(&caller, &NewEntry::default()).await?;
        let edited = content
            .edit(&caller, id, entry.version, &[EntryEdit::Title("x".into())])
            .await?;
        content.preview(&caller, id).await?;
        content.publish(&caller, id, edited.entry.version).await?;
        content.discard(&caller, id, edited.entry.version).await?;
        content.unpublish(&caller, id).await?;
        content.trash(&caller, id).await?;
        content.restore(&caller, id).await?;
        content.delete(&caller, id).await?;
        content.list(&caller, &Find::default()).await?;
        content.history(&caller, id).await?;
        content.compare(&caller, id, entry.version, entry.version).await?;
        content.undo(&caller, id, id).await?;
        content.undo_session(&caller, id).await?;
        Ok(relation::pointing_at(&storage, Kind::Post, id).await?.is_empty())
    }

    let world = World::default();
    assert_send(handler(world.id(), world.changes(|_| Ok(()))));
}

fn role(world: &World, name: String) -> Record {
    Record::new(Kind::Role, world.id())
        .with("name", Scalar::Text(name))
        .with("label", Scalar::Text("Role".into()))
}

/// A pool of connections of its own to the test's database, which commit for real.
async fn committing_connection() -> laravel::Result<db::Connection> {
    let connection = db::default_connection()?;
    // The test runs on a copy of the configured database, under another name.
    let name = match connection.driver() {
        Driver::Postgres => "SELECT current_database()::text",
        _ => "SELECT database()",
    };
    let name = connection.query(name).select_as::<String>().await?.remove(0);
    let url = std::env::var("DATABASE_URL")?;
    let (server, _) = url.rsplit_once('/').expect("DATABASE_URL names a database");
    DatabaseManager::new(&Database::default(), "/").connect(ConnectionConfig::new(format!("{server}/{name}")))
}

/// Undo what a test committed through `connection`, so that the next one starts clean.
async fn clean_up(connection: &db::Connection) -> laravel::Result<()> {
    for table in ["changes", "revisions", "roles"] {
        connection.table(table).delete().await?;
    }
    connection
        .table("change_log_head")
        .update(Values::new().set("seq", 0))
        .await?;
    Ok(())
}

/// A changeset can't reach the log while an earlier one, already in line, hasn't committed.
/// Otherwise a reader that asks for "everything after the last position I saw" would see the later
/// one, move past the earlier one, and never return to it. Auto-increment has that flaw.
///
/// This needs real commits, so it works outside the test's own transaction and cleans up after
/// itself. SQLite allows one writer at a time, so it can't have the problem.
#[laravel::test]
async fn a_change_never_appears_before_an_earlier_uncommitted_one(_app: Application) -> laravel::Result<()> {
    if db::default_connection()?.driver() == Driver::Sqlite {
        return Ok(());
    }
    let (first, second) = (committing_connection().await?, committing_connection().await?);
    let follower = LaravelStore::on(second.clone());
    let world = World::default();
    let insert = |name: &str| world.changes(|builder| builder.insert(role(&world, name.into())).map(|_| ()));
    let (earlier, later) = (insert("earlier"), insert("later"));

    let later_storage = LaravelStore::on(second.clone());
    let mut applying_later = pin!(later_storage.apply(&later));
    let (overtook, seen_early) = first
        .transaction(async |_| {
            LaravelStore::on(first.clone()).apply(&earlier).await?;
            // It should wait for this transaction. Without the lock it takes a few milliseconds.
            let overtook = timeout(Duration::from_secs(1), &mut applying_later).await.is_ok();
            Ok((overtook, follower.changes_after(Seq::START, 10).await?))
        })
        .await?;
    let applied = if overtook { None } else { Some(applying_later.await) };
    let log = follower.changes_after(Seq::START, 10).await;
    clean_up(&first).await?;

    assert!(!overtook, "the later changeset committed first");
    assert_eq!(seen_early, []);
    assert_eq!(applied.transpose()?.map(|applied| applied.seqs), Some(vec![Seq(2)]));
    let ids: Vec<_> = log?.iter().map(|change| (change.seq, change.event.id)).collect();
    assert_eq!(ids, [(Seq(1), earlier.events[0].id), (Seq(2), later.events[0].id)]);

    Ok(())
}

/// Changesets from many connections at once all succeed, without gaps in the log, and exactly one
/// of the writers that race to update the same row wins. SQLite allows one writer at a time.
#[laravel::test]
async fn concurrent_writers_all_get_through_and_one_wins_a_race(_app: Application) -> laravel::Result<()> {
    const WRITERS: u64 = 4;
    const CHANGESETS: usize = 10;
    const ROLES: usize = 3;

    if db::default_connection()?.driver() == Driver::Sqlite {
        return Ok(());
    }
    let connection = committing_connection().await?;
    let storage = LaravelStore::on(connection.clone());

    let written = join_all((1..=WRITERS).map(|node| {
        let storage = storage.clone();
        async move {
            let world = World::new(node);
            for index in 0..CHANGESETS {
                let changes = world.changes(|builder| {
                    for part in 0..ROLES {
                        builder.insert(role(&world, format!("{node}-{index}-{part}")))?;
                    }
                    Ok(())
                });
                storage.apply(&changes).await?;
            }
            Ok::<_, componentor_core::Error>(())
        }
    }))
    .await;
    let log = storage.changes_after(Seq::START, 1_000).await;

    let world = World::new(99);
    let old = world.insert(&storage, role(&world, "contested".into())).await;
    let racing = join_all((0..WRITERS).map(|index| {
        let new = old.clone().with("label", Scalar::Text(format!("Writer {index}")));
        let changes = world.changes(|builder| builder.update(&old, new).map(|_| ()));
        let storage = storage.clone();
        async move { storage.apply(&changes).await }
    }))
    .await;
    clean_up(&connection).await?;

    written.into_iter().collect::<Result<Vec<_>, _>>()?;
    let positions: Vec<_> = log?.iter().map(|change| change.seq).collect();
    let expected: Vec<_> = (1..=i64::try_from(WRITERS)? * i64::try_from(CHANGESETS * ROLES)?)
        .map(Seq)
        .collect();
    assert_eq!(positions, expected);
    let (won, lost): (Vec<_>, Vec<_>) = racing.into_iter().partition(Result::is_ok);
    assert_eq!(won.len(), 1);
    assert!(
        lost.iter()
            .all(|result| matches!(result, Err(componentor_core::Error::Conflict { .. }))),
        "{lost:?}"
    );

    Ok(())
}

/// A handle that never joins a transaction would write half a changeset when something fails, so
/// the adapter refuses it.
#[laravel::test]
async fn a_changeset_is_refused_when_it_cannot_be_atomic(_app: Application) -> laravel::Result<()> {
    if db::default_connection()?.driver() == Driver::Sqlite {
        // The test's own transaction holds the only writer.
        return Ok(());
    }
    let storage = LaravelStore::on(db::default_connection()?.outside_transaction());
    let world = World::default();
    let new = role(&world, "editor".into());
    let id = new.id;

    let refused = storage
        .apply(&world.changes(|builder| builder.insert(new).map(|_| ())))
        .await;

    let message = refused.expect_err("the handle is refused").to_string();
    assert!(message.contains("outside transactions"), "{message}");
    assert_eq!(LaravelStore::new().load(Kind::Role, id).await?, None);

    Ok(())
}

/// A database that fails is reported as the storage port failing, with what the database said, and
/// never as a missing row or a conflict, which callers would act on.
#[laravel::test]
async fn a_failing_database_is_not_mistaken_for_an_answer(_app: Application) -> laravel::Result<()> {
    let world = World::default();
    let changes = world.changes(|builder| builder.insert(role(&world, "editor".into())).map(|_| ()));
    // A database without tables.
    let mut config = ConnectionConfig::new("sqlite::memory:");
    config.max_connections = 1;
    let storage = LaravelStore::on(DatabaseManager::new(&Database::default(), "/").connect(config)?);

    let failures = [
        storage.load(Kind::Role, world.id()).await.map(|_| ()),
        storage.query(&Query::new(Kind::Role)).await.map(|_| ()),
        storage.revisions(Kind::Role, world.id()).await.map(|_| ()),
        storage.changes_after(Seq::START, 10).await.map(|_| ()),
        storage.apply(&changes).await.map(|_| ()),
    ];

    for failure in failures {
        let message = match failure {
            Err(componentor_core::Error::Port {
                port: "storage",
                message,
            }) => message,
            other => panic!("expected a failed port, got {other:?}"),
        };
        assert!(message.contains("no such table"), "{message}");
    }

    Ok(())
}

/// Rows that something else damaged are refused instead of read as something they aren't.
#[laravel::test]
async fn damaged_rows_are_refused(_app: Application) -> laravel::Result<()> {
    let storage = LaravelStore::new();
    let world = World::default();
    let record = world.insert(&storage, role(&world, "editor".into())).await;

    db::table("changes")
        .update(Values::new().set("fields", json!({})))
        .await?;
    let changes = storage.changes_after(Seq::START, 10).await;
    assert!(
        matches!(changes, Err(componentor_core::Error::Invalid(_))),
        "{changes:?}"
    );

    db::table("revisions")
        .update(Values::new().set("operation", "replace"))
        .await?;
    let revisions = storage.revisions(Kind::Role, record.id).await;
    assert!(
        matches!(revisions, Err(componentor_core::Error::Invalid(_))),
        "{revisions:?}"
    );

    db::table("roles")
        .update(Values::new().set("clocks", json!([])))
        .await?;
    let loaded = storage.load(Kind::Role, record.id).await;
    assert!(matches!(loaded, Err(componentor_core::Error::Invalid(_))), "{loaded:?}");

    Ok(())
}

/// Without the row that hands out positions, a change could get none, so nothing is written.
#[laravel::test]
async fn nothing_is_written_when_the_change_log_has_lost_its_head(_app: Application) -> laravel::Result<()> {
    let storage = LaravelStore::new();
    let world = World::default();
    let new = role(&world, "editor".into());
    let id = new.id;
    db::table("change_log_head").delete().await?;

    let refused = storage
        .apply(&world.changes(|builder| builder.insert(new).map(|_| ())))
        .await;

    let message = refused.expect_err("there is no head").to_string();
    assert!(message.contains("change_log_head"), "{message}");
    assert_eq!(storage.load(Kind::Role, id).await?, None);

    Ok(())
}

/// The way searchable fields will be indexed: a stored generated column over a JSON path, with a
/// normal index (record 0002, decision 8).
///
/// The table is temporary, because creating a normal one would commit the test on MySQL.
#[laravel::test]
async fn a_json_path_can_be_a_stored_generated_column_with_an_index(_app: Application) -> laravel::Result<()> {
    let connection = db::default_connection()?;
    let postgres = connection.driver() == Driver::Postgres;
    connection
        .schema()
        .create("searchable", |table| {
            table.temporary();
            table.integer("id").primary();
            table.jsonb("fields");
            table.string("q_color").nullable().stored_as(col("fields->color"));
            let minutes = table.big_integer("q_minutes").nullable();
            if postgres {
                // A path reads as text, and only PostgreSQL insists on the cast.
                minutes.stored_as(db::raw!("(fields->>'minutes')::bigint"));
            } else {
                minutes.stored_as(col("fields->minutes"));
            }
            table.index("q_color");
            table.index("q_minutes");
        })
        .await?;
    let table = connection.table("searchable");
    for (id, fields) in [
        (1, json!({ "color": "red", "minutes": 9 })),
        (2, json!({ "color": "blue", "minutes": 129 })),
        (3, json!({})),
    ] {
        table.insert(Values::new().set("id", id).set("fields", fields)).await?;
    }

    let found = |condition: db::Condition| table.clone().filter(condition).order_by("id").pluck::<i64>("id");
    assert_eq!(found(col("q_color").eq("red")).await?, [1]);
    assert_eq!(found(col("q_minutes").gt(10)).await?, [2]);
    assert_eq!(found(col("q_minutes").is_null()).await?, [3]);

    table
        .clone()
        .filter(col("id").eq(1))
        .update(Values::new().set("fields", json!({ "color": "green", "minutes": 500 })))
        .await?;
    assert_eq!(found(col("q_minutes").gt(10)).await?, [1, 2], "it follows the document");

    Ok(())
}
