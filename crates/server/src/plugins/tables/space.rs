//! How much there is in the tables of a plugin (record 0018, Decision 30).

use std::time::Duration;

use laravel::db::{self, AssertSqlSafe, Driver, col};
use tokio::sync::Mutex;
use tokio::time::Instant;

use componentor_plugin_package::{ColumnKind, Table};

use super::{Made, made};

/// So much each plugin gets, until the owner says otherwise. In bytes.
const MOST: i64 = 100 << 20;
/// It's measured again after so long, because the other copies of the site write too.
const GOOD_FOR: Duration = Duration::from_mins(5);
/// When there's no room left, it's looked at again this soon: the owner may have given it more.
const FULL_FOR: Duration = Duration::from_secs(10);
/// About what a row takes without its texts, its place in each index, and each number in it.
const A_ROW: i64 = 60;
const A_PLACE: i64 = 40;
const A_NUMBER: i64 = 8;

/// How often the value of a column is written: in the row, and in each index that it's in.
fn copies(table: &Table, name: &str) -> i64 {
    let indexes = table.unique.iter().chain(&table.index);
    1 + i64::try_from(indexes.filter(|one| one.iter().any(|column| column == name)).count()).unwrap_or(i64::MAX - 1)
}

/// What a row takes without its texts.
pub(super) fn of_a_row(table: &Table) -> i64 {
    let indexes = i64::try_from(table.unique.len() + table.index.len()).unwrap_or(i64::MAX / 100);
    let columns: i64 = table.columns.keys().map(|name| copies(table, name)).sum();
    A_ROW + indexes * A_PLACE + columns * A_NUMBER
}

/// What a text takes in this column.
pub(super) fn of_a_text(table: &Table, name: &str, text: &str) -> i64 {
    copies(table, name).saturating_mul(i64::try_from(text.len()).unwrap_or(i64::MAX))
}

/// What one plugin takes, as this copy of the site knows it.
#[derive(Debug, Default)]
pub struct Space(Mutex<Option<Known>>);

#[derive(Debug, Clone, Copy)]
struct Known {
    used: i64,
    limit: i64,
    at: Instant,
}

impl Space {
    /// Take room for so many bytes more. Says no when there isn't enough.
    pub(super) async fn take(&self, slug: &str, bytes: i64) -> laravel::Result<bool> {
        let mut known = self.0.lock().await;
        let fits = |known: &Known| known.used.saturating_add(bytes) <= known.limit;
        let mut now = Known::now(*known, slug, |known| if fits(known) { GOOD_FOR } else { FULL_FOR }).await?;
        let is_enough = fits(&now);
        if is_enough {
            now.used += bytes;
        }
        *known = Some(now);
        Ok(is_enough)
    }

    /// Whether somebody should give it more soon.
    pub(super) async fn is_nearly_full(&self, slug: &str) -> laravel::Result<bool> {
        let mut known = self.0.lock().await;
        let now = Known::now(*known, slug, |_| GOOD_FOR).await?;
        *known = Some(now);
        // Whoever has just given it more isn't told that it's full.
        Ok(is_nearly_full(now.used, limit(slug).await?))
    }
}

impl Known {
    /// What is known already, unless that is too old.
    async fn now(known: Option<Self>, slug: &str, good_for: impl Fn(&Self) -> Duration) -> laravel::Result<Self> {
        match known.filter(|known| known.at.elapsed() < good_for(known)) {
            Some(known) => Ok(known),
            None => Ok(Self {
                used: measure(&made(slug).await?).await?,
                limit: limit(slug).await?,
                at: Instant::now(),
            }),
        }
    }
}

/// Four fifths of what it may have. A plugin that is full can't take orders, so the owner hears of it well before.
#[must_use]
pub const fn is_nearly_full(used: i64, limit: i64) -> bool {
    used / 4 >= limit / 5
}

pub async fn limit(slug: &str) -> laravel::Result<i64> {
    let own: Option<Option<i64>> = crate::plugins::store::all_installed()
        .use_write_connection()
        .filter(col("slug").eq(slug))
        .value("space_limit")
        .await?;
    Ok(own.flatten().unwrap_or(MOST))
}

/// About how many bytes there are in these tables.
///
/// # Errors
///
/// Fails when the database does.
pub async fn measure(tables: &[Made]) -> laravel::Result<i64> {
    let db = db::default_connection()?;
    let (begin, end) = match db.driver() {
        Driver::MySql | Driver::MariaDb => ('`', '`'),
        _ => ('"', '"'),
    };
    let mut all = 0;
    for Made { real_name, table, .. } in tables {
        // These names are the site's own, or were checked when the plugin came: small letters, digits and `_`.
        let texts = table
            .columns
            .iter()
            .filter(|(_, one)| matches!(one.kind, ColumnKind::Text | ColumnKind::LongText));
        let texts: String = texts
            .map(|(name, _)| {
                let length = match db.driver() {
                    Driver::Sqlite => format!("LENGTH(CAST({begin}{name}{end} AS BLOB))"),
                    _ => format!("OCTET_LENGTH({begin}{name}{end})"),
                };
                format!(" + {} * COALESCE({length}, 0)", copies(table, name))
            })
            .collect();
        let sql = format!(
            "SELECT CAST(COALESCE(SUM({}{texts}), 0) AS {}) FROM {begin}{real_name}{end}",
            of_a_row(table),
            match db.driver() {
                Driver::MySql | Driver::MariaDb => "SIGNED",
                _ => "BIGINT",
            },
        );
        all += db.query(AssertSqlSafe(sql)).scalar::<i64>().await?.unwrap_or_default();
    }
    Ok(all)
}
