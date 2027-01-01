//! What a plugin asks of its tables, and what it changes in them.

use std::collections::{BTreeMap, BTreeSet};

use componentor_accounts::people::TRIES;
use componentor_plugin_host::limits::LONGEST;
use componentor_plugin_package::{Column, ColumnKind, Table};
use componentor_plugin_sdk::tables::{self as sdk, Change, Changes, Condition, Is, Rows, Set};
use futures_util::TryStreamExt as _;
use laravel::db::{self, AssertSqlSafe, Builder, Driver, IntoExpr as _, Value, Values, col};
use laravel::str::{Uuid, uuid7};
use serde_json::{Map, Value as Json, json};

use super::space::{of_a_row, of_a_text};
use super::turns::HOLDS;
use super::{Read, as_kept, selections, value};
use crate::limits::{May, Room};
use crate::plugins::given;
use crate::plugins::questions::Answers;

/// So many rows, values in a list, and changes at once, at most.
const MOST: usize = 200;
/// So many rows, changed or deleted at once. The whole site waits meanwhile, so more is for several times.
const MOST_TO_CHANGE: usize = 1_000;
/// So many rows, when nobody says how many.
const USUALLY: u32 = 20;
/// So many columns added up at once.
const MOST_SUMS: usize = 10;
/// In minutes. No clock on earth is further from the world's.
const MOST_AHEAD: i32 = 14 * 60;
/// So many conditions, and columns to sort by.
const MOST_PARTS: usize = 20;

type Answer<T> = laravel::Result<Result<T, String>>;

/// Go on with what's right, and answer with what's wrong.
macro_rules! right {
    ($given:expr) => {
        match $given {
            Ok(right) => right,
            Err(wrong) => return Ok(Err(wrong)),
        }
    };
}

/// A table of this version of the plugin, and what the register says that it's called.
fn table<'a>(call: &'a Answers, name: &str) -> Result<(&'a Table, String), String> {
    let table = call.manifest.tables.get(name);
    let table = table.ok_or_else(|| format!("the plugin has no table `{}`", name.escape_debug()))?;
    call.sources.table(name);
    let real_name = call.tables.names.get(name).cloned();
    let real_name = real_name.ok_or_else(|| format!("the table `{name}` isn't there"))?;
    Ok((table, real_name))
}

fn kind(table: &Table, name: &str) -> Result<ColumnKind, String> {
    match table.columns.get(name) {
        Some(column) => Ok(column.kind),
        None if name == "id" => Ok(ColumnKind::Row),
        None => Err(format!("there is no column `{}`", name.escape_debug())),
    }
}

fn condition(table: &Table, Condition(name, is, given): &Condition) -> Result<db::Condition, String> {
    let kind = kind(table, name)?;
    let described = table.columns.get(name);
    let kept = |given: &Json| value(kind, name, &as_kept(described, given));
    let column = || col(name);
    match is {
        Is::Empty => {
            let yes = given.as_bool().ok_or("`empty` is true or false")?;
            return Ok(if yes {
                column().is_null()
            } else {
                column().is_not_null()
            });
        }
        Is::In => {
            let all = given
                .as_array()
                .filter(|all| all.len() <= MOST && !all.iter().any(Json::is_null));
            let all = all.ok_or("`in` needs a list that isn't too long")?;
            let all: Vec<Value<'static>> = all.iter().map(kept).collect::<Result<_, _>>()?;
            return Ok(column().is_in(all));
        }
        Is::Begins => {
            let text = given
                .as_str()
                .filter(|_| matches!(kind, ColumnKind::Text | ColumnKind::LongText));
            let text = text.filter(|text| text.len() <= 255 && !text.contains('\0'));
            let text = text.ok_or("`begins` is for texts")?;
            let text = match described {
                Some(column) if column.person => text.to_lowercase(),
                _ => text.to_owned(),
            };
            // One of these tells capitals from small letters everywhere, and the other knows the letters that have a meaning
            // in a pattern.
            let pattern = text.replace(['\\', '%', '_'], "_") + "%";
            return Ok(column().like_case_sensitive(pattern) & column().starts_with(text));
        }
        _ => {}
    }
    if given.is_null() {
        return Err("use `empty` for what is empty".to_owned());
    }
    let given = kept(given)?;
    Ok(match is {
        Is::Same => column().eq(given),
        Is::Other => column().ne(given),
        Is::Less => column().lt(given),
        Is::AtMost => column().le(given),
        Is::More => column().gt(given),
        Is::AtLeast | Is::In | Is::Begins | Is::Empty => column().ge(given),
    })
}

/// The rows that fit, without an order.
fn fitting(table: &Table, real_name: &str, rows: &Rows) -> Result<Builder, String> {
    if rows.conditions.len() > MOST_PARTS {
        return Err("too many conditions".to_owned());
    }
    rows.conditions
        .iter()
        .try_fold(db::table(real_name), |all, one| Ok(all.filter(condition(table, one)?)))
}

/// Which rows a change is about. All of them, so it can't say in which order.
fn to_change(table: &Table, real_name: &str, rows: &Rows) -> Result<Builder, String> {
    if !rows.sort.is_empty() || !rows.with.is_empty() || rows.limit.is_some() || rows.skip.is_some() {
        return Err("a change is for all rows that fit, and has only conditions".to_owned());
    }
    fitting(table, real_name, rows)
}

pub async fn rows(call: &Answers, rows: &Rows) -> Answer<Json> {
    let (table, name) = right!(self::table(call, &rows.table));
    let mut found = right!(fitting(table, &name, rows));
    if rows.sort.len() > MOST_PARTS {
        return Ok(Err("too many columns to sort by".to_owned()));
    }
    let is_postgres = db::default_connection()?.driver() == Driver::Postgres;
    for (name, highest_first) in &rows.sort {
        right!(kind(table, name));
        if is_postgres {
            // The others have what is empty before everything else.
            let empty = col(name).is_null().into_expr();
            found = found.order_by(if *highest_first { empty.asc() } else { empty.desc() });
        }
        let column = col(name);
        found = found.order_by(if *highest_first { column.desc() } else { column.asc() });
    }
    let limit = rows.limit.unwrap_or(USUALLY);
    if limit as usize > MOST {
        return Ok(Err(format!("at most {MOST} rows at once")));
    }
    let found = found
        .order_by("id")
        .limit(limit.into())
        .offset(rows.skip.unwrap_or(0).into());
    let _turn = call.tables.turns.to_ask(call).await;
    let mut room = LONGEST - 1_000;
    let mut all = right!(read(found.select(selections(table)), &mut room).await?);
    for column in &rows.with {
        let of = table.columns.get(column).and_then(|column| column.of.as_deref());
        let Some(of) = of else {
            return Ok(Err(format!(
                "`{}` isn't a column of the kind `row`",
                column.escape_debug()
            )));
        };
        let (other, name) = right!(self::table(call, of));
        let ids: BTreeSet<Uuid> = all
            .iter()
            .filter_map(|row| row[column].as_str()?.parse().ok())
            .collect();
        let others = db::table(name).filter(col("id").is_in(ids)).select(selections(other));
        let others = right!(read(others, &mut room).await?);
        let others: BTreeMap<_, _> = others.into_iter().map(|row| (row["id"].to_string(), row)).collect();
        for row in &mut all {
            // One that was deleted leaves nothing.
            let other = others.get(&row[column].to_string()).cloned();
            row.insert(column.clone(), other.map_or(Json::Null, Json::Object));
        }
    }
    Ok(Ok(json!(all)))
}

/// Read them one by one, and stop when it's more than fits in an answer.
async fn read(rows: Builder, room: &mut usize) -> Answer<Vec<Map<String, Json>>> {
    let (mut found, mut all) = (rows.cursor::<Read>(), Vec::new());
    while let Some(Read(row)) = found.try_next().await? {
        let takes = serde_json::to_string(&row)?.len() + 1;
        let Some(left) = room.checked_sub(takes) else {
            return Ok(Err(
                "these rows are more than fits in an answer. Ask for fewer".to_owned()
            ));
        };
        *room = left;
        all.push(row);
    }
    Ok(Ok(all))
}

/// Who is in this column of a row.
pub async fn person(call: &Answers, table: &str, row: &str, column: &str) -> Answer<Option<String>> {
    let (described, name) = right!(self::table(call, table));
    if !described.columns.get(column).is_some_and(|column| column.person) {
        return Ok(Err(format!("`{}` isn't a column with a person", column.escape_debug())));
    }
    if call.is_a_try {
        return Ok(Ok(None));
    }
    let Ok(id) = row.parse::<Uuid>() else {
        return Ok(Err("there is no such row".to_owned()));
    };
    let _turn = call.tables.turns.to_ask(call).await;
    let found: Option<Option<String>> = db::table(name.as_str()).filter(col("id").eq(id)).value(column).await?;
    Ok(found.ok_or_else(|| "there is no such row".to_owned()))
}

pub async fn count(call: &Answers, rows: &Rows) -> Answer<Json> {
    let (table, name) = right!(self::table(call, &rows.table));
    let found = right!(to_change(table, &name, rows));
    let _turn = call.tables.turns.to_ask(call).await;
    Ok(Ok(found.count().await?.into()))
}

pub async fn sum(call: &Answers, rows: &Rows, column: &str) -> Answer<Json> {
    let (table, name) = right!(self::table(call, &rows.table));
    let found = right!(to_change(table, &name, rows));
    if right!(kind(table, column)) != ColumnKind::Number {
        return Ok(Err("only numbers can be added up".to_owned()));
    }
    let _turn = call.tables.turns.to_ask(call).await;
    Ok(Ok(found.sum::<i64>(column).await?.unwrap_or(0).into()))
}

/// Rows that have something in common, counted and added up.
pub async fn groups(call: &Answers, rows: &Rows, wanted: &sdk::Groups) -> Answer<Json> {
    let (table, name) = right!(self::table(call, &rows.table));
    let only_conditions = Rows {
        limit: None,
        ..rows.clone()
    };
    let found = right!(to_change(table, &name, &only_conditions));
    if wanted.sums.len() > MOST_SUMS {
        return Ok(Err(format!("at most {MOST_SUMS} sums at once")));
    }
    for column in &wanted.sums {
        if right!(kind(table, column)) != ColumnKind::Number {
            return Ok(Err("only numbers can be added up".to_owned()));
        }
    }
    let limit = rows.limit.map_or(MOST, |limit| limit as usize).min(MOST);
    let (quote, whole) = match db::default_connection()?.driver() {
        Driver::MySql | Driver::MariaDb => ('`', "SIGNED"),
        _ => ('"', "BIGINT"),
    };
    // The names are checked above: small letters, digits and `_`. The rest are numbers.
    let raw = |sql: String| db::raw!(AssertSqlSafe(sql));
    let (by, letter) = match &wanted.by {
        sdk::By::Same(column) => {
            let letter = match right!(kind(table, column)) {
                ColumnKind::LongText => return Ok(Err("a long text can't be what rows have in common".to_owned())),
                ColumnKind::Text => 't',
                ColumnKind::Number | ColumnKind::Time => 'n',
                ColumnKind::Switch => 's',
                ColumnKind::Row => 'r',
            };
            (format!("{quote}{column}{quote}"), letter)
        }
        sdk::By::Every(column, length, ahead) => {
            if right!(kind(table, column)) != ColumnKind::Time || *length == 0 || ahead.abs() > MOST_AHEAD {
                return Ok(Err("only times are in periods".to_owned()));
            }
            let (length, ahead) = (i64::from(*length) * 60_000, i64::from(*ahead) * 60_000);
            let at = format!("({quote}{column}{quote} + ({ahead}))");
            // What is before 1970 has a rest below zero.
            let rest = format!("((({at} % {length}) + {length}) % {length})");
            (format!("({quote}{column}{quote} - {rest})"), 'n')
        }
    };
    let sum = |column: &String| format!("CAST(COALESCE(SUM({quote}{column}{quote}), 0) AS {whole})");
    let mut all = vec![
        raw(by.clone()).alias(format!("{letter}_by")),
        raw("COUNT(*)".to_owned()).alias("n_count"),
    ];
    let sums = wanted.sums.iter().enumerate();
    all.extend(sums.map(|(at, column)| raw(sum(column)).alias(format!("n_{at}"))));
    let mut found = found.group_by([raw(by.clone())]);
    if wanted.highest_first {
        let highest = wanted.sums.first().map_or_else(|| "COUNT(*)".to_owned(), sum);
        found = found.order_by(raw(highest).desc());
    }
    if db::default_connection()?.driver() == Driver::Postgres {
        // The others have what is empty before everything else.
        found = found.order_by(raw(format!("{by} IS NULL")).desc());
    }
    let found = found.order_by(raw(by).asc()).limit(u64::try_from(limit)?);
    let _turn = call.tables.turns.to_ask(call).await;
    let found = right!(read(found.select(all), &mut (LONGEST - 1_000)).await?);
    let group = |mut row: Map<String, Json>| {
        let sums = (0..wanted.sums.len()).filter_map(|at| row.remove(&at.to_string()));
        json!({ "sums": sums.collect::<Vec<_>>(), "by": row["by"], "count": row["count"] })
    };
    Ok(Ok(found.into_iter().map(group).collect()))
}

/// Why nothing was changed.
#[derive(Debug)]
enum Stopped {
    Made(sdk::Made),
    Wrong(String),
}

impl std::fmt::Display for Stopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the changes of a plugin weren't made")
    }
}

impl std::error::Error for Stopped {}

/// A change that is checked, and only needs the database.
#[derive(Clone)]
enum Ready {
    Insert {
        table: String,
        id: Uuid,
        values: Values,
    },
    Update {
        rows: Builder,
        values: Values,
        /// How much the texts take that each of the rows gets.
        texts: i64,
        must: Option<u64>,
    },
    Delete {
        rows: Builder,
        must: Option<u64>,
    },
}

/// What the row gets, and how much its texts take.
fn values(table: &Table, set: &Set, is_new: bool) -> Result<(Values, i64), String> {
    let (mut values, mut texts) = (Values::new(), 0);
    for (name, given) in &set.values {
        let column = table
            .columns
            .get(name)
            .ok_or_else(|| format!("there is no column `{}` to write", name.escape_debug()))?;
        if column.required && given.is_null() {
            return Err(format!("`{name}` can't be empty"));
        }
        let given = as_kept(Some(column), given);
        texts += of_a_text(table, name, given.as_str().unwrap_or_default());
        values = values.set(name, value(column.kind, name, &given)?);
    }
    let is_missing = |(name, column): &(&String, &Column)| column.required && !set.values.contains_key(*name);
    if is_new && let Some((name, _)) = table.columns.iter().find(is_missing) {
        return Err(format!("a new row must have `{name}`"));
    }
    for (name, number) in &set.add {
        let number = number.as_i64().filter(|_| !is_new && !set.values.contains_key(name));
        let number = number.filter(|_| kind(table, name) == Ok(ColumnKind::Number));
        let number = number.ok_or_else(|| format!("nothing can be added to `{}`", name.escape_debug()))?;
        values = values.set(name, col(name) + number);
    }
    if !is_new && set.values.is_empty() && set.add.is_empty() {
        return Err("a change must change something".to_owned());
    }
    Ok((values, texts))
}

fn prepare(call: &Answers, change: &Change, id: Uuid, bytes: &mut i64) -> Result<Ready, String> {
    let few = |must: Option<u64>| match must {
        Some(must) if must > MOST as u64 => Err(format!("`must` is at most {MOST}")),
        must => Ok(must),
    };
    Ok(match change {
        Change::Insert { table: name, set } => {
            let (table, name) = table(call, name)?;
            let (values, texts) = values(table, set, true)?;
            *bytes += of_a_row(table) + texts;
            Ready::Insert {
                table: name,
                id,
                values: values.set("id", id),
            }
        }
        Change::Update { rows, set, must } => {
            let (table, name) = table(call, &rows.table)?;
            let (values, texts) = values(table, set, false)?;
            Ready::Update {
                rows: to_change(table, &name, rows)?,
                values,
                texts,
                must: few(*must)?,
            }
        }
        Change::Delete { rows, must } => {
            let (table, name) = table(call, &rows.table)?;
            Ready::Delete {
                rows: to_change(table, &name, rows)?,
                must: few(*must)?,
            }
        }
    })
}

/// How much the rows can grow that these change: what they get is written to each that fits. New ones from the same changes can
/// fit too.
async fn growth(changes: &[Ready]) -> laravel::Result<i64> {
    let (mut bytes, mut new) = (0_i64, 0);
    for change in changes {
        match change {
            Ready::Insert { .. } => new += 1,
            Ready::Update { rows, texts, must, .. } if *texts > 0 => {
                let many = match must {
                    Some(must) => i64::try_from(*must)?,
                    // More are never changed.
                    None => i64::try_from(rows.clone().count().await?.min(MOST_TO_CHANGE as u64))?.saturating_add(new),
                };
                bytes = bytes.saturating_add(many.saturating_mul(*texts));
            }
            Ready::Update { .. } | Ready::Delete { .. } => {}
        }
    }
    Ok(bytes)
}

/// Only these rows, when they are as many as they must be and there are so many `left` to change. Nobody else changes them
/// meanwhile. MySQL doesn't say how many rows fit, only how many were different afterwards.
async fn exactly(at: usize, rows: Builder, must: Option<u64>, left: &mut usize) -> laravel::Result<Builder> {
    let most = must.unwrap_or(*left as u64);
    let ids: Vec<Uuid> = rows.clone().limit(most + 1).lock_for_update().pluck("id").await?;
    if must.is_some_and(|must| ids.len() as u64 != must) {
        return Err(Stopped::Made(sdk::Made::NotSoMany(at)).into());
    }
    let too_many = || format!("at most {MOST_TO_CHANGE} rows can be changed at once. Do it in several steps");
    *left = left.checked_sub(ids.len()).ok_or_else(|| Stopped::Wrong(too_many()))?;
    Ok(rows.filter(col("id").is_in(ids)))
}

/// Make all of these, and give the ids of the new rows.
async fn make(ready: &[Ready]) -> laravel::Result<Vec<String>> {
    let (mut ids, mut left) = (Vec::new(), MOST_TO_CHANGE);
    for (at, ready) in ready.iter().cloned().enumerate() {
        let done = match ready {
            Ready::Insert { table, id, values } => {
                ids.push(id.to_string());
                db::table(table).insert(values).await.map(|_| ())
            }
            Ready::Update { rows, values, must, .. } => {
                let rows = exactly(at, rows, must, &mut left).await?;
                rows.update(values).await.map(|_| ())
            }
            Ready::Delete { rows, must } => {
                let rows = exactly(at, rows, must, &mut left).await?;
                rows.delete().await.map(|_| ())
            }
        };
        match done {
            Err(error) if db::is_unique_violation(&error) => {
                return Err(Stopped::Made(sdk::Made::Taken(at)).into());
            }
            done => done?,
        }
    }
    Ok(ids)
}

/// Changes that are checked, and that there's room for.
struct Checked {
    ready: Vec<Ready>,
    /// What the site keeps of an answer that was made from these isn't right any more, whichever version it's from.
    touched: BTreeSet<String>,
}

async fn check(call: &Answers, Changes(changes): &Changes) -> Answer<Checked> {
    if changes.is_empty() || changes.len() > MOST {
        return Ok(Err(format!("between 1 and {MOST} changes at once")));
    }
    let mut bytes = 0;
    // Rows of the same moment are in the order that the plugin made them in.
    let mut ids: Vec<_> = changes.iter().map(|_| uuid7()).collect();
    ids.sort_unstable();
    let ready = changes.iter().zip(ids);
    let ready = ready.map(|(change, id)| prepare(call, change, id, &mut bytes));
    let ready: Vec<Ready> = right!(ready.collect());
    bytes = bytes.saturating_add(growth(&ready).await?);
    let writes = changes.iter().any(|change| !matches!(change, Change::Delete { .. }));
    if writes && !call.tables.space.take(&call.manifest.slug, bytes).await? {
        return Ok(Err(
            "the plugin has no space left. An administrator can give it more".to_owned()
        ));
    }
    if writes && !laravel::resolve::<Room>().await?.is_there(May::Nothing).await? {
        return Ok(Err("the disk that the site is on is almost full".to_owned()));
    }
    let touched = changes.iter().map(|change| change.table().to_owned()).collect();
    Ok(Ok(Checked { ready, touched }))
}

/// Make them, in a transaction that has begun.
async fn write(call: &Answers, Checked { ready, touched }: &Checked) -> laravel::Result<sdk::Made> {
    let all = async {
        let ids = make(ready).await?;
        for table in touched {
            given::has_changed(&call.manifest.slug, &given::of_table(table)).await?;
        }
        Ok::<_, laravel::Error>(sdk::Made::All(ids))
    };
    let why = "these changes take too long. Do it in several steps, and with an index";
    let made = tokio::time::timeout(HOLDS, all).await;
    made.unwrap_or_else(|_| Err(Stopped::Wrong(why.to_owned()).into()))
}

/// What the plugin keeps about an entry, in the transaction that writes the entry. When its rows aren't as they were, somebody
/// else was faster, and all of it must be worked out again.
pub async fn write_beside(call: &Answers, changes: &Changes) -> laravel::Result<Result<(), Beside>> {
    if changes.0.is_empty() {
        return Ok(Ok(()));
    }
    let checked = match check(call, changes).await? {
        Ok(checked) => checked,
        Err(why) => return Ok(Err(Beside::Wrong(why))),
    };
    match write(call, &checked).await {
        Ok(_) => Ok(Ok(())),
        Err(error) => match error.downcast_ref::<Stopped>() {
            Some(Stopped::Made(_)) => Ok(Err(Beside::Moved)),
            Some(Stopped::Wrong(why)) => Ok(Err(Beside::Wrong(why.clone()))),
            None => Err(error),
        },
    }
}

/// Why it can't be written with an entry.
#[derive(Debug)]
pub enum Beside {
    /// The rows are others than the plugin saw.
    Moved,
    /// The plugin has made a mistake, or has no space left.
    Wrong(String),
}

pub async fn change(call: &Answers, changes: Changes) -> Answer<Json> {
    let checked = right!(check(call, &changes).await?);
    let is_a_try = call.is_a_try;
    let _turn = call.tables.turns.to_change(call).await;
    let made = db::transaction_with_attempts(TRIES, async |_| {
        let made = write(call, &checked).await?;
        if is_a_try {
            Err(Stopped::Made(made).into())
        } else {
            Ok(made)
        }
    })
    .await;
    match made {
        Ok(made) => Ok(Ok(serde_json::to_value(made)?)),
        Err(error) => match error.downcast_ref::<Stopped>() {
            Some(Stopped::Made(made)) => Ok(Ok(serde_json::to_value(made)?)),
            Some(Stopped::Wrong(why)) => Ok(Err(why.clone())),
            None => Err(error),
        },
    }
}
