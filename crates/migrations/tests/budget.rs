//! What all test suites together may ask of a database. Time says little on a busy machine, but the server
//! counts, and gets the same number however long it takes.

use componentor_migrations::testing::connect;
use laravel::db::AssertSqlSafe;

/// What is counted, the names that MySQL counts it under, and about twice what it was in December 2026.
const BUDGET: [(&str, &str, i64); 2] = [
    (
        "changes of tables, which are the slowest thing a test can do",
        "'Com_create_table', 'Com_alter_table', 'Com_drop_table', 'Com_rename_table'",
        // Raised from 22,000 when organizations came: 22,578. Their three tables are made in every test database, and
        // their races need seven more of those.
        30_000,
    ),
    // Raised from 550,000 when blocking, limits and the comparison of what comes back got their tests: 571,000. A
    // third of it is in the migrations' own tests, and a fifth in the 45 that run two copies of an app, which each
    // need a database. Raised from 650,000 when site names and what staff decide about them got theirs: 658,000.
    // Raised from 750,000 when organizations got theirs: 792,000. Raised from 900,000 when backups got theirs, 901,000,
    // of which only 4,400 is theirs, and pictures in pages, with two people who write and tidy at once: 920,000.
    // It was 940,000 before the tests looked at all tables at once and copied a migrated database, and 798,000 after.
    // The shop took it to 1,000,500. Then new rows of one table were sent together, and only an AI tool's request reads
    // whether they may publish: 940,000. Tests that need many earlier tries write them at once: 934,000. Tests of who
    // may say how many of a product there are: 946,000. Then looks, CSS and fonts came, where tests of one kind share a site, and
    // what they saved made room for them: 941,000.
    ("queries", "'Questions'", 1_000_000),
];

/// Runs last, on a MySQL server that was started for one run of the suites. The same tests run on every
/// database, so one server that counts is enough.
#[tokio::test]
#[ignore = "only means something after all the suites, on a new MySQL server"]
async fn the_suites_stay_within_their_budget() {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL is set");
    assert!(url.starts_with("mysql"), "only MySQL counts what this needs");
    let (address, _) = url.rsplit_once('/').expect("DATABASE_URL names a database");
    let db = connect(&format!("{address}/information_schema"));
    for (what, names, budget) in BUDGET {
        let rows = db
            .query(AssertSqlSafe(format!(
                "SHOW GLOBAL STATUS WHERE Variable_name IN ({names})"
            )))
            .select()
            .await
            .expect("the server says what it did");
        let counted: i64 = rows
            .iter()
            .map(|row| row.try_get::<String>("Value").expect("it's text"))
            .map(|value| value.parse::<i64>().expect("it's a number"))
            .sum();
        println!("{counted} {what}, of at most {budget}");
        assert!(
            counted > budget / 20,
            "only {counted} {what}: did the suites run on this server?"
        );
        assert!(
            counted <= budget,
            "The test suites are over their budget: {counted} {what}, and the budget is {budget}. Find the test \
             that builds a database or repeats something too often. If it needs all that, raise the budget here."
        );
    }
}
