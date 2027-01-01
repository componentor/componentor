//! The tables of plugins (record 0018, Decisions 27 to 31). A plugin describes them, and the site makes them and does
//! everything in them. A plugin never writes SQL, and never learns what its tables are called.
//!
//! | Module | What it does |
//! |---|---|
//! | `asking` | what a plugin asks for, and what it changes |
//! | `space` | how much there is in them |
//! | `turns` | how much plugins do in them at once |
//! | `people` | what there is about a person |

mod asking;
pub mod people;
mod space;
mod turns;

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::time::Duration;

use componentor_plugin_package::{Column, ColumnKind, Table};
use futures_util::Stream;
use laravel::db::schema::Blueprint;
use laravel::db::{self, Builder, FromRow, Row, Selection, Value, col, values};
use laravel::str::{Uuid, uuid};
use serde_json::{Map, Value as Json, json};
use sha2::{Digest as _, Sha256};

pub use asking::{Beside, change, count, groups, person, rows, sum, write_beside};
pub use space::{is_nearly_full, limit, measure};

/// The names in the database of all these tables begin like this, and those of the site don't.
pub const BEGINS: &str = "plugin_";

fn hash(text: &str, digits: usize) -> String {
    let hash = Sha256::digest(text);
    let mut hash: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
    hash.truncate(digits);
    hash
}

/// A name in the database that nobody has had before. People can see whose it is, but only the register says so: a plugin
/// chooses what it's called, so its own name can never lead to the table of another.
fn new_name(slug: &str) -> String {
    let readable: String = slug
        .chars()
        .take(12)
        .map(|one| if one == '-' { '_' } else { one })
        .collect();
    format!("{BEGINS}{readable}_{}", uuid().simple())
}

/// Databases take 63 letters at most, and some want each name only once.
fn index_name(table: &str, is_unique: bool, columns: &[String]) -> String {
    let kind = if is_unique { "u" } else { "i" };
    format!("{table}_{}", hash(&format!("{kind} {}", columns.join(" ")), 8))
}

/// A table that is there.
#[derive(Debug, Clone)]
pub struct Made {
    /// What the plugin calls it.
    pub name: String,
    real_name: String,
    /// What it has from all the versions that were here.
    pub table: Table,
}

fn registry(slug: &str) -> Builder {
    db::table("package_tables").filter(col("slug").eq(slug))
}

/// The register: which tables a plugin has, what they're called in the database and what they have.
#[derive(FromRow)]
struct Registered {
    name: String,
    real_name: String,
    /// Empty until the table is there.
    description: String,
}

impl Registered {
    fn made(self) -> laravel::Result<Option<Made>> {
        if self.description.is_empty() {
            return Ok(None);
        }
        let table = serde_json::from_str(&self.description)?;
        Ok(Some(Made {
            name: self.name,
            real_name: self.real_name,
            table,
        }))
    }
}

async fn registered(slug: &str) -> laravel::Result<Vec<Registered>> {
    registry(slug).use_write_connection().order_by("name").get().await
}

/// Every table of a plugin.
pub async fn made(slug: &str) -> laravel::Result<Vec<Made>> {
    let all = registered(slug).await?.into_iter();
    all.filter_map(|one| one.made().transpose()).collect()
}

/// The name in the register for a table of this plugin, which gets one if it has none.
async fn claim(slug: &str, name: &str) -> laravel::Result<String> {
    let row = || registry(slug).filter(col("name").eq(name));
    if let Some(known) = row().use_write_connection().value("real_name").await? {
        return Ok(known);
    }
    // Of several copies of the site, the first one says what it's called.
    db::table("package_tables")
        .insert_or_ignore(values! { slug: slug, name: name, real_name: new_name(slug), description: "" })
        .await?;
    let known = row().use_write_connection().value("real_name").await?;
    known.ok_or_else(|| laravel::Error::msg(format!("the table `{name}` of `{slug}` got no name")))
}

/// What the tables of a plugin are called in the database.
pub type Names = BTreeMap<String, String>;

/// Make what this version needs and isn't there yet, before anybody uses it. The version that runs goes on meanwhile. Safe to
/// run twice, and from several copies of the site at once. Says why when the tables can't be like this.
pub(super) async fn make(slug: &str, tables: &BTreeMap<String, Table>) -> laravel::Result<Result<Names, String>> {
    let mut names = Names::new();
    if tables.is_empty() {
        return Ok(Ok(names));
    }
    let there = made(slug).await?;
    for (name, table) in tables {
        let old = there.iter().find(|one| one.name == *name);
        if let Some(old) = old {
            names.insert(name.clone(), old.real_name.clone());
        }
        let old = old.map(|one| &one.table);
        let mut whole = old.cloned().unwrap_or_default();
        if old.is_some()
            && let Err(why) = whole.grow(table)
        {
            return Ok(Err(format!("{name}: {why}")));
        }
        if old.is_none() {
            whole = table.clone();
        }
        if old == Some(&whole) {
            continue;
        }
        let real_name = claim(slug, name).await?;
        let mut tries = 0;
        while let Err(error) = make_one(&real_name, &whole).await {
            tries += 1;
            if tries == 10 {
                return Err(error);
            }
            // Another copy of the site may be making the same, and has a part of it by now.
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let row = registry(slug).filter(col("name").eq(name));
        row.update(values! { description: serde_json::to_string(&whole)? })
            .await?;
        names.insert(name.clone(), real_name);
    }
    Ok(Ok(names))
}

async fn make_one(real_name: &str, table: &Table) -> laravel::Result<()> {
    let db = db::default_connection()?;
    if !db.schema().has_table(real_name).await? {
        return db
            .schema()
            .create(real_name, |new| {
                new.charset("utf8mb4");
                new.collation("utf8mb4_bin");
                new.uuid("id").primary();
                for (name, column) in table.columns.iter() {
                    add_column(new, name, column);
                }
                add_indexes(new, real_name, table, &[]);
            })
            .await;
    }
    let columns = db.schema().columns(real_name).await?;
    let missing: Vec<_> = table
        .columns
        .iter()
        .filter(|(name, _)| !columns.iter().any(|column| column.name == **name))
        .collect();
    if !missing.is_empty() {
        db.schema()
            .alter(real_name, |old| {
                for (name, column) in &missing {
                    add_column(old, name, column);
                }
            })
            .await?;
    }
    let indexes: Vec<_> = db
        .schema()
        .indexes(real_name)
        .await?
        .into_iter()
        .map(|index| index.name)
        .collect();
    let needed = table.unique.iter().map(|one| index_name(real_name, true, one));
    let needed = needed.chain(table.index.iter().map(|one| index_name(real_name, false, one)));
    if needed.into_iter().any(|name| !indexes.contains(&name)) {
        db.schema()
            .alter(real_name, |old| add_indexes(old, real_name, table, &indexes))
            .await?;
    }
    Ok(())
}

/// Every column can be empty in the database, because the version before doesn't know the new ones. The site checks what a
/// plugin must fill in.
fn add_column(table: &mut Blueprint, name: &str, column: &Column) {
    match column.kind {
        ColumnKind::Text => table.string(name),
        ColumnKind::LongText => table.long_text(name),
        ColumnKind::Number | ColumnKind::Time => table.big_integer(name),
        ColumnKind::Switch => table.boolean(name),
        ColumnKind::Row => table.uuid(name),
    }
    .nullable();
}

fn add_indexes(new: &mut Blueprint, real_name: &str, table: &Table, there: &[String]) {
    for (is_unique, all) in [(true, &table.unique), (false, &table.index)] {
        for columns in all {
            let name = index_name(real_name, is_unique, columns);
            if there.contains(&name) {
                continue;
            }
            if is_unique {
                new.unique(columns).name(name);
            } else {
                new.index(columns).name(name);
            }
        }
    }
}

/// Delete them with everything in them.
pub(super) async fn drop_all(slug: &str) -> laravel::Result<()> {
    for Registered { name, real_name, .. } in registered(slug).await? {
        db::default_connection()?.schema().drop_if_exists(&real_name).await?;
        registry(slug).filter(col("name").eq(name)).delete().await?;
    }
    Ok(())
}

/// Everything in this table, the oldest first.
pub fn everything(made: &Made) -> impl Stream<Item = laravel::Result<Map<String, Json>>> + Send + use<> {
    use futures_util::StreamExt as _;
    let rows = db::table(made.real_name.as_str())
        .order_by("id")
        .select(selections(&made.table));
    rows.cursor::<Read>().map(|row| row.map(|row| row.0))
}

/// The columns of a row, whatever they are. The name of each begins with a letter that says what it is.
fn selections(table: &Table) -> Vec<Selection> {
    let letter = |kind| match kind {
        ColumnKind::Text | ColumnKind::LongText => 't',
        ColumnKind::Number | ColumnKind::Time => 'n',
        ColumnKind::Switch => 's',
        ColumnKind::Row => 'r',
    };
    let columns = table
        .columns
        .iter()
        .map(|(name, column)| (name.as_str(), letter(column.kind)));
    let all = [("id", 'r')].into_iter().chain(columns);
    all.map(|(name, letter)| col(name).alias(format!("{letter}_{name}")))
        .collect()
}

/// A row that was read with [`selections`].
struct Read(Map<String, Json>);

impl FromRow for Read {
    fn from_row(row: &Row) -> laravel::Result<Self> {
        let mut all = Map::new();
        for (at, name) in row.column_names().into_iter().enumerate() {
            let (letter, name) = name.split_once('_').unwrap_or_default();
            let value = match letter {
                "t" => json!(row.try_get::<Option<String>>(at)?),
                "n" => json!(number(row, at)?),
                "s" => json!(row.try_get::<Option<bool>>(at)?),
                _ => json!(row.try_get::<Option<Uuid>>(at)?.map(|id| id.to_string())),
            };
            all.insert(name.to_owned(), value);
        }
        Ok(Self(all))
    }
}

/// SQLite makes a decimal of a number that has grown too large, and the others refuse to add. A row with one can still be
/// read, or nobody could give a person what is in it.
fn number(row: &Row, at: usize) -> laravel::Result<Option<i64>> {
    #[expect(clippy::cast_possible_truncation, reason = "it's the largest number that fits")]
    row.try_get::<Option<i64>>(at)
        .or_else(|_| Ok(row.try_get::<Option<f64>>(at)?.map(|number| number as i64)))
}

/// The tables of a plugin that runs, as this copy of the site knows them.
#[derive(Debug, Default)]
pub struct Tables {
    /// Only from the register.
    names: Names,
    space: space::Space,
    turns: turns::Turns,
}

impl Tables {
    pub(super) fn new(names: Names) -> Self {
        Self {
            names,
            ..Self::default()
        }
    }

    /// Whether the plugin has little space left.
    ///
    /// # Errors
    ///
    /// Fails when the database does.
    pub async fn is_nearly_full(&self, slug: &str) -> laravel::Result<bool> {
        if self.names.is_empty() {
            return Ok(false);
        }
        self.space.is_nearly_full(slug).await
    }
}

/// Who a row is about is kept in small letters, and looked for in them. So whoever has the right address finds it, however
/// somebody has typed it.
fn small(who: &str) -> String {
    who.trim().to_lowercase()
}

/// What a column keeps of this.
fn as_kept<'a>(column: Option<&Column>, given: &'a Json) -> Cow<'a, Json> {
    match given.as_str() {
        Some(who) if column.is_some_and(|column| column.person) => Cow::Owned(small(who).into()),
        _ => Cow::Borrowed(given),
    }
}

/// What a plugin gives for a column, as the database takes it.
fn value(kind: ColumnKind, name: &str, given: &Json) -> Result<Value<'static>, String> {
    let wrong = || format!("the value for `{name}` can't be in this column");
    let is_empty = given.is_null();
    let text = |longest: usize| match given.as_str() {
        // PostgreSQL has no zero in a text.
        Some(text) if text.chars().count() <= longest && !text.contains('\0') => Ok(Some(text.to_owned())),
        None if is_empty => Ok(None),
        _ => Err(wrong()),
    };
    Ok(match kind {
        ColumnKind::Text => text(255)?.into(),
        ColumnKind::LongText => text(usize::MAX)?.into(),
        ColumnKind::Number | ColumnKind::Time if is_empty || given.is_i64() => given.as_i64().into(),
        ColumnKind::Switch if is_empty || given.is_boolean() => given.as_bool().into(),
        ColumnKind::Row => {
            let id = text(36)?.map(|id| id.parse::<Uuid>()).transpose();
            id.map_err(|_| wrong())?.into()
        }
        _ => return Err(wrong()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_fit_in_every_database() {
        let long = "a-very-long-name-of-a-plugin-that-goes-on-and-on-until-the-end";
        let table = new_name(long);
        assert!(table.starts_with("plugin_a_very_long__"), "{table}");
        let columns = ["a".to_owned(), "b".to_owned()];
        assert!(index_name(&table, true, &columns).len() <= 63);
        assert_ne!(index_name(&table, true, &columns), index_name(&table, false, &columns));
        assert_ne!(new_name(long), new_name(long));
    }
}
