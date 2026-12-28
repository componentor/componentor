//! JSON with more than 31 levels on MariaDB, which checks the JSON columns that it makes with a function that gives up
//! there.

use laravel::db::{Connection, Driver};

use crate::aside::{execute, quote};

/// Take the check away. The column is text already, so its values stay as they are.
///
/// MariaDB copies the table and puts the copy in its place at the end, so this has happened whole or not at all. When it
/// has, there is nothing left to do.
pub async fn allow(db: &Connection, table: &str, column: &str) -> laravel::Result<()> {
    if !is_mariadb(db).await? || !has_check(db, table, column).await? {
        return Ok(());
    }
    let nullable = db
        .schema()
        .columns(table)
        .await?
        .into_iter()
        .find(|found| found.name == column)
        .is_some_and(|found| found.nullable);
    // What MariaDB itself makes of `JSON`, which can't have a default of ours.
    execute(
        db,
        format!(
            "ALTER TABLE {} MODIFY {} longtext CHARACTER SET utf8mb4 COLLATE utf8mb4_bin {}",
            quote(Driver::MariaDb, table),
            quote(Driver::MariaDb, column),
            if nullable { "NULL" } else { "NOT NULL" }
        ),
    )
    .await
}

/// Asked of the server itself, because the settings can call it MySQL: both speak the same language.
pub async fn is_mariadb(db: &Connection) -> laravel::Result<bool> {
    if !matches!(db.driver(), Driver::MySql | Driver::MariaDb) {
        return Ok(false);
    }
    let version: Option<String> = db.query("SELECT version()").scalar().await?;
    Ok(version.is_some_and(|version| version.contains("MariaDB")))
}

/// Whether MariaDB checks the column. It names such a check after the column.
async fn has_check(db: &Connection, table: &str, column: &str) -> laravel::Result<bool> {
    let found: Option<i64> = db
        .query(
            "SELECT count(*) FROM information_schema.check_constraints WHERE constraint_schema = database() \
             AND table_name = ? AND constraint_name = ?",
        )
        .bind(table)
        .bind(column)
        .scalar()
        .await?;
    Ok(found.is_some_and(|found| found > 0))
}
