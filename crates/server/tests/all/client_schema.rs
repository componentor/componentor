//! The SQLite schema that ships with the browser, desktop and mobile builds must match the
//! migrations (record 0002, decisions 9 and 19).
//!
//! After changing a migration, regenerate it on SQLite:
//!
//! ```shell
//! UPDATE_CLIENT_SCHEMA=1 DATABASE_URL='sqlite://storage/app/testing.sqlite?mode=rwc' \
//!     cargo test -p componentor-server --test all client_schema
//! ```

use std::path::Path;

use componentor_storage_conformance::cases;
use componentor_store_laravel::LaravelStore;
use laravel::config::database::{ConnectionConfig, Database};
use laravel::db::{self, AssertSqlSafe, Connection, DatabaseManager, Driver};
use laravel::testing::prelude::*;

const HEADER: &str = "-- The site tables, for client builds on SQLite. Generated from database/migrations by\n\
                      -- tests/all/client_schema.rs. Don't edit it.\n\n";

/// The rows that migrations insert.
const ROWS: &str = "INSERT INTO change_log_head (id, seq) VALUES (1, 0);\n";

/// The tables that no client has: how people and AI tools get in to this server and how
/// much they do there, what this server sends to componentor.com, what waits for a newer version, and those that keep track of
/// migrations and tests.
const ONLY_HERE: [&str; 36] = [
    "amounts",
    "audit_log",
    "changes_for_later",
    "connected_clients",
    "connection_tokens",
    "connections",
    "contact",
    "installed_packages",
    "links",
    "migration_steps",
    "migrations",
    "outgoing_emails",
    "package_copies",
    "package_keys",
    "package_late",
    "package_parts",
    "package_places",
    "package_sets",
    "package_settings",
    "package_tables",
    "package_times",
    "package_given",
    "package_stamps",
    "package_versions",
    "passkeys",
    "passwords",
    "people",
    "rate_limits",
    "recovery_codes",
    "refreshed_database",
    "refusals",
    "second_steps",
    "revisions_for_later",
    "sessions",
    "setup",
    "updates",
];

/// Every table and index that a client needs.
async fn dump(connection: &Connection) -> laravel::Result<String> {
    let statements = connection
        .query(AssertSqlSafe(format!(
            "SELECT sql FROM sqlite_master \
             WHERE sql IS NOT NULL AND tbl_name NOT IN ('{}') AND name NOT LIKE 'sqlite_%' \
             ORDER BY tbl_name, type DESC, name",
            ONLY_HERE.join("', '")
        )))
        .select_as::<String>()
        .await?;
    let schema: String = statements.iter().map(|sql| format!("{sql};\n")).collect();
    Ok(format!("{HEADER}{schema}{ROWS}"))
}

#[laravel::test]
async fn the_client_schema_matches_the_migrations(_app: Application) -> laravel::Result<()> {
    let connection = db::default_connection()?;
    if connection.driver() != Driver::Sqlite {
        return Ok(());
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("database/client/sqlite-schema.sql");
    let migrated = dump(&connection).await?;
    if std::env::var_os("UPDATE_CLIENT_SCHEMA").is_some() {
        std::fs::write(&path, &migrated)?;
    }

    let shipped = std::fs::read_to_string(&path)?;

    assert_eq!(shipped, migrated, "run the command at the top of this file");

    Ok(())
}

/// A client that starts from the shipped file has a working database.
#[laravel::test]
async fn storage_works_on_the_client_schema(_app: Application) -> laravel::Result<()> {
    let mut config = ConnectionConfig::new("sqlite::memory:");
    // Every connection to `:memory:` opens a database of its own.
    config.max_connections = 1;
    let connection = DatabaseManager::new(&Database::default(), "/").connect(config)?;
    connection
        .query(include_str!("../../database/client/sqlite-schema.sql"))
        .unprepared()
        .await?;

    cases::every_kind_round_trips(&LaravelStore::on(connection)).await;

    Ok(())
}
