//! Where data waits that an older version has no place for.

use std::fmt;

use laravel::db::{AssertSqlSafe, Connection, Driver};

/// A table that holds what one change set aside: a whole table under another name, or the values of
/// one column with the keys of their rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Aside {
    pub name: String,
}

impl fmt::Display for Aside {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

impl Aside {
    /// Every version of the program must work out the same name, so this must never change.
    pub fn new(sequence: &str, migration: &str, change: usize, label: &str) -> Self {
        let owner = format!("{sequence}/{migration}/{change}");
        // 32-bit FNV-1a.
        let hash = owner.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
        });
        // PostgreSQL allows 63 bytes, and the names below add to it.
        let label: String = label.chars().filter(char::is_ascii).take(38).collect();
        Self {
            name: format!("aside_{hash:08x}_{label}"),
        }
    }

    /// The name of a copy that isn't complete.
    pub fn unfinished(&self) -> String {
        format!("{}_new", self.name)
    }

    /// Copy a column's values, unless a complete copy is here already. A copy gets its real name only
    /// when it's complete, so an interrupted one is never mistaken for the values.
    pub async fn keep_values(&self, db: &Connection, table: &str, column: &str) -> laravel::Result<()> {
        if exists(db, &self.name).await? {
            return Ok(());
        }
        let keys = keys(db, table).await?;
        let unfinished = self.unfinished();
        db.schema().drop_if_exists(&unfinished).await?;

        let quote = |name: &str| quote(db.driver(), name);
        let key_list = keys.iter().map(|key| quote(key)).collect::<Vec<_>>().join(", ");
        let copy = format!("SELECT {key_list}, {} FROM {}", quote(column), quote(table));
        let new = quote(&unfinished);
        if matches!(db.driver(), Driver::MySql | Driver::MariaDb) {
            // Some servers refuse a table without a primary key.
            execute(db, format!("CREATE TABLE {new} (PRIMARY KEY ({key_list})) {copy}")).await?;
        } else {
            execute(db, format!("CREATE TABLE {new} AS {copy}")).await?;
            let index = quote(&format!("{}_key", self.name));
            execute(db, format!("CREATE UNIQUE INDEX {index} ON {new} ({key_list})")).await?;
        }
        db.schema().rename(unfinished, &self.name).await
    }

    /// Put a column's values back, if any were set aside. Rows deleted since then stay deleted, and
    /// rows made since then keep what they have.
    pub async fn restore_values(&self, db: &Connection, table: &str, column: &str) -> laravel::Result<()> {
        if !exists(db, &self.name).await? {
            return Ok(());
        }
        let quote = |name: &str| quote(db.driver(), name);
        let (target, aside, column) = (quote(table), quote(&self.name), quote(column));
        let same_row = keys(db, table)
            .await?
            .iter()
            .map(|key| format!("{aside}.{0} = {target}.{0}", quote(key)))
            .collect::<Vec<_>>()
            .join(" AND ");
        let from = format!("FROM {aside} WHERE {same_row}");
        execute(
            db,
            format!("UPDATE {target} SET {column} = (SELECT {aside}.{column} {from}) WHERE EXISTS (SELECT 1 {from})"),
        )
        .await
    }
}

/// Whether a table has a name that [`Aside::new`] makes. Only such a table is ever deleted.
pub fn is_aside(table: &str) -> bool {
    let Some((hash, label)) = table.strip_prefix("aside_").and_then(|rest| rest.split_once('_')) else {
        return false;
    };
    let is_hash = |byte: u8| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte);
    hash.len() == 8 && hash.bytes().all(is_hash) && !label.is_empty()
}

/// The columns of a table's primary key.
async fn keys(db: &Connection, table: &str) -> laravel::Result<Vec<String>> {
    let indexes = db.schema().indexes(table).await?;
    indexes
        .into_iter()
        .find(|index| index.primary)
        .map(|index| index.columns)
        .ok_or_else(|| {
            laravel::Error::msg(format!(
                "`{table}` has no primary key, so the values of a column can't be set aside"
            ))
        })
}

pub(crate) async fn exists(db: &Connection, table: &str) -> laravel::Result<bool> {
    db.schema().has_table(table).await
}

pub(crate) async fn has_rows(db: &Connection, table: &str) -> laravel::Result<bool> {
    db.table(table).exists().await
}

pub(crate) async fn execute(db: &Connection, sql: String) -> laravel::Result<()> {
    db.query(AssertSqlSafe(sql)).statement().await?;
    Ok(())
}

pub(crate) fn quote(driver: Driver, name: &str) -> String {
    match driver {
        Driver::Postgres | Driver::Sqlite => format!("\"{}\"", name.replace('"', "\"\"")),
        Driver::MySql | Driver::MariaDb => format!("`{}`", name.replace('`', "``")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Data that an earlier release set aside is found by this name.
    #[test]
    fn the_name_never_changes() {
        let aside = Aside::new("site", "2026_12_21_100000_create_options_table", 0, "options");
        assert_eq!(aside.name, "aside_d6dd891b_options");
    }

    #[test]
    fn each_change_has_a_name_of_its_own_that_every_database_accepts() {
        let names = [
            Aside::new("site", "1_a", 0, "posts"),
            Aside::new("site", "1_a", 1, "posts"),
            Aside::new("site", "1_b", 0, "posts"),
            Aside::new("plugin", "1_a", 0, "posts"),
            Aside::new("site", "1_a", 2, &"long".repeat(50)),
        ];
        for (index, aside) in names.iter().enumerate() {
            assert!(aside.name.len() + "_new_pkey".len() <= 63, "{aside}");
            assert!(!names[..index].contains(aside), "{aside}");
        }
    }

    #[test]
    fn only_our_own_names_are_recognized() {
        for ours in [
            Aside::new("site", "1_a", 0, "posts"),
            Aside::new("site", "1_a", 2, &"long".repeat(50)),
        ] {
            assert!(is_aside(&ours.name) && is_aside(&ours.unfinished()), "{ours}");
        }
        for other in [
            "posts",
            "aside_",
            "aside_posts",
            "aside_d6dd891b",
            "aside_d6dd891b_",
            "aside_D6DD891B_options",
            "aside_d6dd891_options",
            "aside_d6dd891g_options",
            "my_aside_d6dd891b_options",
            "migration_asides",
        ] {
            assert!(!is_aside(other), "{other}");
        }
    }

    #[test]
    fn names_are_quoted() {
        assert_eq!(quote(Driver::Postgres, "a\"b"), "\"a\"\"b\"");
        assert_eq!(quote(Driver::Sqlite, "order"), "\"order\"");
        assert_eq!(quote(Driver::MySql, "a`b"), "`a``b`");
        assert_eq!(quote(Driver::MariaDb, "order"), "`order`");
    }
}
