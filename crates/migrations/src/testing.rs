//! What tests of migrations need: databases of their own, and a comparison of everything in them.
//!
//! These panic when something is wrong, as assertions do.

use std::collections::BTreeMap;
use std::future::poll_fn;
use std::pin::Pin;
use std::task::Poll;

use laravel::config::database::{ConnectionConfig, Database};
use laravel::db::{AssertSqlSafe, Connection, DatabaseManager, Driver, Row};
use laravel::str::uuid7;

use crate::kept;
use crate::migrator::{Direction, Migrator};
use crate::records::TABLE;
use crate::release::Release;
use crate::sequence::Sequence;

/// Run `test` with the URL of a new, empty database on the server in `DATABASE_URL`, or in a file
/// when that is unset or SQLite. The database is removed after it.
///
/// Laravel's own test databases undo everything when a test ends, which migrations on MySQL can't.
pub async fn with_database(test: impl AsyncFnOnce(&str)) {
    let server = std::env::var("DATABASE_URL").unwrap_or_default();
    let name = format!("migrations_{}", uuid7().simple());
    if server.is_empty() || server.starts_with("sqlite") {
        // In a folder of its own, because an app keeps more beside it.
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir(&folder).expect("the folder for temporary files can be written to");
        test(&format!("sqlite://{}/database.sqlite?mode=rwc", folder.display())).await;
        let _ = std::fs::remove_dir_all(folder);
        return;
    }
    let (address, _) = server.rsplit_once('/').expect("DATABASE_URL names a database");
    let (always_there, force) = if server.starts_with("postgres") {
        ("postgres", " WITH (FORCE)")
    } else {
        ("information_schema", "")
    };
    let admin = connect(&format!("{address}/{always_there}"));
    execute(&admin, format!("CREATE DATABASE {name}")).await;
    test(&format!("{address}/{name}")).await;
    execute(&admin, format!("DROP DATABASE {name}{force}")).await;
    admin.close().await;
}

/// Run `test` once for each number below `count`, all at the same time, each with the URL of a
/// [database](with_database) of its own. For tests that repeat something that doesn't depend on the time
/// before: most of it is waiting for the server.
pub async fn with_databases(count: usize, test: impl AsyncFn(usize, &str)) {
    let test = &test;
    let mut running: Vec<Pin<Box<dyn Future<Output = ()> + '_>>> = Vec::new();
    for number in 0..count {
        running.push(Box::pin(with_database(async move |url| test(number, url).await)));
    }
    poll_fn(|context| {
        running.retain_mut(|one| one.as_mut().poll(context).is_pending());
        if running.is_empty() {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
}

/// Connections of their own to a database, which commit for real.
#[must_use]
pub fn connect(url: &str) -> Connection {
    // An app does this when it starts, and MySQL's encrypted connections need it.
    drop(
        laravel::Application::configure()
            .replace_env(laravel::config::Env::default())
            .create(),
    );
    DatabaseManager::new(&Database::default(), "/")
        .connect(ConnectionConfig::new(url))
        .expect("the URL is valid")
}

/// Run SQL that isn't a literal.
pub async fn execute(db: &Connection, sql: String) {
    let described = sql.clone();
    if let Err(error) = db.query(AssertSqlSafe(sql)).unprepared().await {
        panic!("{described}: {error:#}");
    }
}

/// The columns and indexes of every table, except the ones that keep track of migrations and what was
/// set aside.
pub async fn schema(db: &Connection) -> BTreeMap<String, Vec<String>> {
    let mut schema: BTreeMap<String, Vec<String>> = columns(db)
        .await
        .into_iter()
        .map(|(table, columns)| (table, columns.iter().map(|column| format!("{column:?}")).collect()))
        .collect();
    if is_mysql(db) {
        // All at once, because tests look at every table hundreds of times.
        let indexes = "select table_name as `table_name`, index_name as `name`, (min(non_unique) = 0) as `is_unique`, \
                       group_concat(column_name order by seq_in_index separator ',') as `columns` \
                       from information_schema.statistics where table_schema = database() \
                       group by table_name, index_name order by table_name, index_name";
        for row in db.query(indexes).select().await.expect("the indexes can be read") {
            if let Some(described) = schema.get_mut(&text(&row, "table_name")) {
                let is_unique: i64 = row.try_get("is_unique").expect("it's a number");
                let columns: Option<String> = row.try_get("columns").expect("it's text");
                described.push(format!(
                    "index {} of {columns:?}, unique: {is_unique}",
                    text(&row, "name")
                ));
            }
        }
    } else {
        for (table, described) in &mut schema {
            let indexes = db.schema().indexes(table.as_str()).await;
            let indexes = indexes.expect("the table's indexes can be read");
            described.extend(indexes.iter().map(|index| format!("{index:?}")));
        }
    }
    schema
}

/// Every row of every table that [`schema`] includes, as text.
pub async fn rows(db: &Connection) -> BTreeMap<String, Vec<Vec<Option<String>>>> {
    let tables = columns(db).await;
    let most = tables.values().map(Vec::len).max().unwrap_or_default();
    let quote = quote(db);
    // One query for all of them, because tests look at everything after each step. Each table gets as many columns as
    // the widest one has.
    let parts: Vec<_> = tables
        .iter()
        .map(|(table, columns)| {
            let values = (0..most).map(|index| {
                let Some(Column { name, .. }) = columns.get(index) else {
                    return match db.driver() {
                        Driver::Postgres => format!("NULL::text AS c{index}"),
                        Driver::Sqlite => format!("NULL AS c{index}"),
                        Driver::MySql | Driver::MariaDb => format!("CAST(NULL AS CHAR) AS c{index}"),
                    };
                };
                match db.driver() {
                    Driver::Postgres => format!("\"{name}\"::text AS c{index}"),
                    Driver::Sqlite => format!("nullif(quote(\"{name}\"), 'NULL') AS c{index}"),
                    Driver::MySql | Driver::MariaDb => format!("CAST(`{name}` AS CHAR) AS c{index}"),
                }
            });
            let values: Vec<_> = values.collect();
            format!(
                "SELECT '{table}' AS table_name, {} FROM {quote}{table}{quote}",
                values.join(", ")
            )
        })
        .collect();
    let mut all: BTreeMap<String, Vec<Vec<Option<String>>>> =
        tables.keys().map(|table| (table.clone(), Vec::new())).collect();
    if parts.is_empty() {
        return all;
    }
    let found = db.query(AssertSqlSafe(parts.join(" UNION ALL "))).select().await;
    for row in found.expect("the rows can be read") {
        let table = text(&row, "table_name");
        let values = (0..tables[&table].len())
            .map(|index| row.try_get(format!("c{index}").as_str()).expect("the value is text"))
            .collect();
        all.get_mut(&table).expect("it's one of the tables").push(values);
    }
    all.values_mut().for_each(|rows| rows.sort());
    all
}

/// Add two rows to every table that [`schema`] includes, made from the numbers `first` and the next, up
/// to 59. The second has NULL wherever it may.
///
/// Every value is written as text, which each database turns into the column's type.
pub async fn fill(db: &Connection, first: u8) {
    let quote = quote(db);
    for (table, columns) in columns(db).await {
        for number in [first, first + 1] {
            let (mut names, mut values) = (Vec::new(), Vec::new());
            for column in &columns {
                if number > first && column.nullable {
                    continue;
                }
                names.push(format!("{quote}{}{quote}", column.name));
                values.push(format!("'{}'", sample(&column.type_name, number)));
            }
            let (names, values) = (names.join(", "), values.join(", "));
            execute(
                db,
                format!("INSERT INTO {quote}{table}{quote} ({names}) VALUES ({values})"),
            )
            .await;
        }
    }
}

/// Check that every migration goes back and forward again without losing anything: from every release to the one before,
/// and from the latest to every earlier one. A program always goes back from its own release, so no other way is ever
/// taken. Going back leaves exactly the tables that the earlier release had. Then check that both ways also work after
/// what was set aside is deleted.
///
/// `db` must be empty.
pub async fn assert_goes_both_ways(db: &Connection, sequence: &Sequence) {
    let migrator = Migrator::new(db.clone(), sequence);
    let nothing: Release = "0.0.0".parse().expect("it's a release");
    let mut earlier = vec![(nothing, schema(db).await)];
    let mut releases: Vec<Release> = sequence.migrations().map(|migration| migration.release).collect();
    releases.dedup();
    let latest = releases.last().copied();
    let silent = &mut |_: &str| {};

    for (number, release) in (0..).zip(releases) {
        migrator
            .forward(Some(release), silent)
            .await
            .expect("the way forward works");
        fill(db, 10 + 2 * number).await;
        let (tables, content) = (schema(db).await, rows(db).await);
        let visits = if Some(release) == latest { earlier.len() } else { 1 };
        for (target, expected) in earlier.iter().rev().take(visits) {
            migrator.back(*target, silent).await.expect("the way back works");
            assert_eq!(
                schema(db).await,
                *expected,
                "the tables after going from {release} back to {target}"
            );

            migrator
                .forward(Some(release), silent)
                .await
                .expect("the way forward works again");
            assert_eq!(
                schema(db).await,
                tables,
                "the tables of {release} after a visit to {target}"
            );
            assert_eq!(
                rows(db).await,
                content,
                "the rows of {release} after a visit to {target}"
            );
        }
        earlier.push((release, tables));
    }

    // The upgrade also works when what was set aside is gone, from any earlier release.
    let (latest, tables) = earlier.pop().expect("there is at least the empty database");
    for (target, _) in earlier.iter().rev() {
        migrator.back(*target, silent).await.expect("the way back works");
        pass_days(db, kept::days(Direction::Back)).await;
        migrator.clean_up().await.expect("the clean-up works");
        let mut left = migrator.set_aside().await.expect("it can be read");
        left.retain(|set_aside| set_aside.by == Direction::Back);
        assert_eq!(left, [], "nothing is kept longer than its time");
        migrator
            .forward(Some(latest), silent)
            .await
            .expect("the way forward works without what was set aside");
        assert_eq!(
            schema(db).await,
            tables,
            "the tables of {latest} after a long visit to {target}"
        );
    }

    // Going back works without what an upgrade removed, if that is accepted.
    for (target, expected) in earlier.iter().rev() {
        pass_days(db, kept::days(Direction::Forward)).await;
        migrator.clean_up().await.expect("the clean-up works");
        assert_eq!(
            migrator.set_aside().await.expect("it can be read"),
            [],
            "nothing is kept longer than its time"
        );
        let plan = migrator.plan_back(*target).await.expect("the way back can be planned");
        if plan.lost().next().is_none() {
            continue;
        }
        assert!(
            migrator.back(*target, silent).await.is_err(),
            "nothing goes back to {target} without data by accident"
        );
        migrator
            .back_without_data(*target, &plan, silent)
            .await
            .expect("the way back works without what was removed");
        assert_eq!(
            schema(db).await,
            *expected,
            "the tables after going from {latest} back to {target} without what was removed"
        );
        migrator
            .forward(Some(latest), silent)
            .await
            .expect("the way forward works after that");
        assert_eq!(
            schema(db).await,
            tables,
            "the tables of {latest} after a visit to {target} without what was removed"
        );
    }
}

/// Make everything that is set aside this many days older.
pub async fn pass_days(db: &Connection, days: i64) {
    if db
        .schema()
        .has_table(kept::TABLE)
        .await
        .expect("the tables can be read")
    {
        let seconds = days * 24 * 60 * 60;
        execute(db, format!("UPDATE {} SET since = since - {seconds}", kept::TABLE)).await;
    }
}

#[derive(Debug)]
struct Column {
    name: String,
    type_name: String,
    nullable: bool,
    /// Its default, and the rest of what the database says about it.
    #[expect(dead_code, reason = "schemas are compared by how this looks as text")]
    more: String,
}

/// The columns of every table except the ones that keep track of migrations and what was set aside, in the order of
/// their names: a column that comes back is the last one in its table.
async fn columns(db: &Connection) -> BTreeMap<String, Vec<Column>> {
    let tables = db.schema().tables().await.expect("the tables can be read");
    let names = tables.into_iter().map(|table| table.name).filter(|name| {
        ![TABLE, kept::TABLE, "migrations", "refreshed_database"].contains(&name.as_str())
            && !name.starts_with("aside_")
    });
    let mut all: BTreeMap<String, Vec<Column>> = names.map(|name| (name, Vec::new())).collect();
    if is_mysql(db) {
        let columns = "select table_name as `table_name`, column_name as `name`, column_type as `type_name`, \
                       (is_nullable = 'YES') as `nullable`, \
                       concat_ws(', ', concat('default ', column_default), extra, column_comment) as `more` \
                       from information_schema.columns where table_schema = database()";
        for row in db.query(columns).select().await.expect("the columns can be read") {
            if let Some(columns) = all.get_mut(&text(&row, "table_name")) {
                columns.push(Column {
                    name: text(&row, "name"),
                    type_name: text(&row, "type_name"),
                    nullable: row.try_get::<i64>("nullable").expect("it's a number") != 0,
                    more: text(&row, "more"),
                });
            }
        }
    } else {
        for (table, columns) in &mut all {
            let found = db.schema().columns(table.as_str()).await;
            columns.extend(
                found
                    .expect("the columns can be read")
                    .into_iter()
                    .map(|column| Column {
                        more: format!("{:?}", (column.default, column.auto_increment, column.comment)),
                        name: column.name,
                        type_name: column.type_name,
                        nullable: column.nullable,
                    }),
            );
        }
    }
    all.values_mut()
        .for_each(|columns| columns.sort_by(|one, other| one.name.cmp(&other.name)));
    all
}

fn is_mysql(db: &Connection) -> bool {
    matches!(db.driver(), Driver::MySql | Driver::MariaDb)
}

fn text(row: &Row, column: &str) -> String {
    row.try_get(column).expect("it's text")
}

fn quote(db: &Connection) -> char {
    match db.driver() {
        Driver::Postgres | Driver::Sqlite => '"',
        Driver::MySql | Driver::MariaDb => '`',
    }
}

/// A value for a column of this type, as every database's own type names call it.
fn sample(type_name: &str, number: u8) -> String {
    let type_name = type_name.to_lowercase();
    let is = |names: &[&str]| names.iter().any(|name| type_name.contains(name));
    if is(&["bool", "tinyint(1)"]) {
        "1".into()
    } else if is(&["uuid", "char(36)"]) && !is(&["var"]) {
        format!("01970000-0000-7000-8000-0000000000{number:02}")
    } else if is(&["time", "date"]) {
        format!("2026-12-22 10:00:{number:02}.123456")
    } else if is(&["json", "longtext"]) {
        // MariaDB's JSON columns are `longtext`, and any text is fine for the others.
        format!("{{\"number\": {number}}}")
    } else if is(&["int", "numeric", "decimal", "double", "real", "float"]) {
        number.to_string()
    } else if is(&["blob", "bytea"]) {
        format!("bytes {number}")
    } else if is(&["char", "text"]) {
        // Also valid JSON, because that is how SQLite stores JSON columns.
        format!("\"text {number}\"")
    } else {
        panic!("teach `testing::fill` a value for the type `{type_name}`")
    }
}
