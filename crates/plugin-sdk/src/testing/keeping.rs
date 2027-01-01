//! The tables of the stand-in. They do the same as `plugins/tables/asking.rs` in the server, and a test there asks both the
//! same questions.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;

use super::Row;
use crate::tables::{By, Change, Changes, Condition, Group, Groups, Is, Made, Rows, Set};

const MOST: usize = 200;
const MOST_TO_CHANGE: usize = 1_000;
const USUALLY: u32 = 20;
const MOST_PARTS: usize = 20;
const MOST_SUMS: usize = 10;

#[derive(Debug, Clone, Deserialize)]
pub struct Described {
    columns: BTreeMap<String, Column>,
    #[serde(default)]
    unique: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize)]
struct Column {
    kind: Kind,
    of: Option<String>,
    #[serde(default)]
    required: bool,
    #[serde(default)]
    person: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Kind {
    Text,
    LongText,
    Number,
    Switch,
    Time,
    Row,
}

/// All tables with their rows, the oldest first.
#[derive(Debug, Clone)]
pub struct Keeping {
    described: BTreeMap<String, Described>,
    rows: BTreeMap<String, Vec<Row>>,
    /// So many ids were given.
    ids: u64,
}

impl Described {
    fn kind(&self, name: &str) -> Result<Kind, String> {
        match self.columns.get(name) {
            Some(column) => Ok(column.kind),
            None if name == "id" => Ok(Kind::Row),
            None => Err(format!("there is no column `{}`", name.escape_debug())),
        }
    }

    fn check(&self, Condition(name, is, given): &Condition) -> Result<(), String> {
        let kind = self.kind(name)?;
        match is {
            Is::Empty => given.as_bool().map(|_| ()).ok_or("`empty` is true or false".to_owned()),
            Is::In => {
                let all = given.as_array().filter(|all| all.len() <= MOST);
                let all = all.filter(|all| !all.iter().any(Value::is_null));
                let all = all.ok_or("`in` needs a list that isn't too long")?;
                all.iter().try_for_each(|one| fits(kind, name, one).map(|_| ()))
            }
            Is::Begins => {
                let text = given.as_str().filter(|_| matches!(kind, Kind::Text | Kind::LongText));
                let text = text.filter(|text| text.len() <= 255 && !text.contains('\0'));
                text.map(|_| ()).ok_or("`begins` is for texts".to_owned())
            }
            _ if given.is_null() => Err("use `empty` for what is empty".to_owned()),
            _ => fits(kind, name, given).map(|_| ()),
        }
    }

    /// Which rows fit, after all conditions are checked.
    fn fitting(&self, rows: &Rows) -> Result<impl Fn(&Row) -> bool + use<>, String> {
        if rows.conditions.len() > MOST_PARTS {
            return Err("too many conditions".to_owned());
        }
        rows.conditions.iter().try_for_each(|one| self.check(one))?;
        let mut conditions = rows.conditions.clone();
        for Condition(name, is, given) in &mut conditions {
            match given {
                Value::Array(all) => all.iter_mut().for_each(|one| *one = self.as_kept(name, one)),
                Value::String(text) if *is == Is::Begins && self.is_a_person(name) => *text = text.to_lowercase(),
                one if *is != Is::Begins => *one = self.as_kept(name, one),
                _ => {}
            }
        }
        Ok(move |row: &Row| conditions.iter().all(|one| is_true(one, row)))
    }

    fn is_a_person(&self, name: &str) -> bool {
        self.columns.get(name).is_some_and(|column| column.person)
    }

    /// Who a row is about is kept in small letters.
    fn as_kept(&self, name: &str, given: &Value) -> Value {
        match given.as_str() {
            Some(who) if self.is_a_person(name) => who.trim().to_lowercase().into(),
            _ => given.clone(),
        }
    }

    /// What a row gets.
    fn values(&self, set: &Set, is_new: bool) -> Result<Row, String> {
        let mut values = Row::new();
        for (name, given) in &set.values {
            let column = self.columns.get(name);
            let column = column.ok_or_else(|| format!("there is no column `{}` to write", name.escape_debug()))?;
            if column.required && given.is_null() {
                return Err(format!("`{name}` can't be empty"));
            }
            values.insert(name.clone(), fits(column.kind, name, &self.as_kept(name, given))?);
        }
        let is_missing = |(name, column): &(&String, &Column)| column.required && !set.values.contains_key(*name);
        if is_new && let Some((name, _)) = self.columns.iter().find(is_missing) {
            return Err(format!("a new row must have `{name}`"));
        }
        for (name, number) in &set.add {
            let can = !is_new && number.is_i64() && !set.values.contains_key(name);
            if !can || self.kind(name) != Ok(Kind::Number) {
                return Err(format!("nothing can be added to `{}`", name.escape_debug()));
            }
        }
        if !is_new && set.values.is_empty() && set.add.is_empty() {
            return Err("a change must change something".to_owned());
        }
        Ok(values)
    }

    /// Whether two rows have the same where only one can.
    fn is_taken(&self, rows: &[Row]) -> bool {
        self.unique.iter().any(|columns| {
            let mut all: Vec<_> = rows
                .iter()
                .map(|row| columns.iter().map(|name| &row[name]).collect::<Vec<_>>())
                .filter(|values| !values.iter().any(|value| value.is_null()))
                .map(|values| format!("{values:?}"))
                .collect();
            let many = all.len();
            all.sort_unstable();
            all.dedup();
            all.len() < many
        })
    }
}

/// The value as the site keeps it.
fn fits(kind: Kind, name: &str, given: &Value) -> Result<Value, String> {
    let is_text = |longest: usize| {
        let text = given.as_str();
        text.is_some_and(|text| text.chars().count() <= longest && !text.contains('\0'))
    };
    let fits = given.is_null()
        || match kind {
            Kind::Text => is_text(255),
            Kind::LongText => is_text(usize::MAX),
            Kind::Number | Kind::Time => given.is_i64(),
            Kind::Switch => given.is_boolean(),
            Kind::Row => given.as_str().is_some_and(crate::tables::can_be_id),
        };
    match given.as_str() {
        _ if !fits => Err(format!("the value for `{name}` can't be in this column")),
        Some(id) if kind == Kind::Row => Ok(id.to_ascii_lowercase().into()),
        _ => Ok(given.clone()),
    }
}

/// What is empty comes first.
fn compare(one: &Value, other: &Value) -> Ordering {
    match (one, other) {
        (Value::String(one), Value::String(other)) => one.cmp(other),
        (Value::Bool(one), Value::Bool(other)) => one.cmp(other),
        (Value::Number(one), Value::Number(other)) => one.as_i64().cmp(&other.as_i64()),
        // Nothing comes before everything else.
        _ => other.is_null().cmp(&one.is_null()),
    }
}

fn is_true(Condition(name, is, given): &Condition, row: &Row) -> bool {
    let here = &row[name];
    if *is == Is::Empty {
        return Some(here.is_null()) == given.as_bool();
    }
    // Nothing is the same as what is empty, and nothing is another.
    if here.is_null() {
        return false;
    }
    let order = || match (here, given) {
        (Value::String(here), Value::String(given)) if name == "id" => here.cmp(&given.to_ascii_lowercase()),
        _ => compare(here, given),
    };
    match is {
        Is::Same => order().is_eq(),
        Is::Other => order().is_ne(),
        Is::Less => order().is_lt(),
        Is::AtMost => order().is_le(),
        Is::More => order().is_gt(),
        Is::AtLeast => order().is_ge(),
        Is::In => given.as_array().is_some_and(|all| all.contains(here)),
        Is::Begins | Is::Empty => {
            let given = given.as_str().unwrap_or_default();
            here.as_str().is_some_and(|here| here.starts_with(given))
        }
    }
}

fn only_conditions(rows: &Rows) -> Result<(), String> {
    if !rows.sort.is_empty() || !rows.with.is_empty() || rows.limit.is_some() || rows.skip.is_some() {
        return Err("a change is for all rows that fit, and has only conditions".to_owned());
    }
    Ok(())
}

/// Why nothing was changed.
enum Stopped {
    Made(Made),
    Wrong(String),
}

impl From<String> for Stopped {
    fn from(why: String) -> Self {
        Self::Wrong(why)
    }
}

impl Keeping {
    pub fn new(described: BTreeMap<String, Described>) -> Self {
        let rows = described.keys().map(|name| (name.clone(), Vec::new())).collect();
        Self {
            described,
            rows,
            ids: 0,
        }
    }

    fn table(&self, name: &str) -> Result<(&Described, &Vec<Row>), String> {
        let table = self.described.get(name).zip(self.rows.get(name));
        table.ok_or_else(|| format!("the plugin has no table `{}`", name.escape_debug()))
    }

    pub fn everything(&self, table: &str) -> Result<&[Row], String> {
        self.table(table).map(|(_, rows)| rows.as_slice())
    }

    fn fitting(&self, rows: &Rows) -> Result<Vec<&Row>, String> {
        let (table, all) = self.table(&rows.table)?;
        let fits = table.fitting(rows)?;
        Ok(all.iter().filter(|row| fits(row)).collect())
    }

    pub fn rows(&self, rows: &Rows) -> Result<Vec<Value>, String> {
        let (table, _) = self.table(&rows.table)?;
        let mut found = self.fitting(rows)?;
        if rows.sort.len() > MOST_PARTS {
            return Err("too many columns to sort by".to_owned());
        }
        rows.sort
            .iter()
            .try_for_each(|(name, _)| table.kind(name).map(|_| ()))?;
        // Those that are the same stay in the order that they were made in.
        found.sort_by(|one, other| {
            let orders = rows.sort.iter().map(|(name, highest_first)| {
                let order = compare(&one[name], &other[name]);
                if *highest_first { order.reverse() } else { order }
            });
            orders.fold(Ordering::Equal, Ordering::then)
        });
        let limit = rows.limit.unwrap_or(USUALLY) as usize;
        if limit > MOST {
            return Err(format!("at most {MOST} rows at once"));
        }
        let skip = rows.skip.unwrap_or(0) as usize;
        let mut all: Vec<Row> = found.into_iter().skip(skip).take(limit).cloned().collect();
        for name in &rows.with {
            let of = table.columns.get(name).and_then(|column| column.of.as_ref());
            let of = of.ok_or_else(|| format!("`{}` isn't a column of the kind `row`", name.escape_debug()))?;
            let (_, others) = self.table(of)?;
            for row in &mut all {
                let other = others.iter().find(|other| other["id"] == row[name]);
                row.insert(name.clone(), other.cloned().map_or(Value::Null, Value::Object));
            }
        }
        Ok(all.into_iter().map(Value::Object).collect())
    }

    pub fn count(&self, rows: &Rows) -> Result<usize, String> {
        only_conditions(rows)?;
        Ok(self.fitting(rows)?.len())
    }

    pub fn sum(&self, rows: &Rows, column: &str) -> Result<i64, String> {
        only_conditions(rows)?;
        let found = self.fitting(rows)?;
        if self.table(&rows.table)?.0.kind(column)? != Kind::Number {
            return Err("only numbers can be added up".to_owned());
        }
        Ok(found.iter().filter_map(|row| row[column].as_i64()).sum())
    }

    pub fn person(&self, name: &str, id: &str, column: &str) -> Result<Option<String>, String> {
        let (table, rows) = self.table(name)?;
        if !table.columns.get(column).is_some_and(|column| column.person) {
            return Err(format!("`{}` isn't a column with a person", column.escape_debug()));
        }
        let row = rows.iter().find(|row| row["id"] == id);
        let row = row.ok_or("there is no such row")?;
        Ok(row[column].as_str().map(str::to_owned))
    }

    pub fn groups(&self, rows: &Rows, wanted: &Groups) -> Result<Vec<Group>, String> {
        only_conditions(&Rows {
            limit: None,
            ..rows.clone()
        })?;
        let (table, _) = self.table(&rows.table)?;
        let is_a_number = |name: &String| matches!(table.kind(name), Ok(Kind::Number));
        if wanted.sums.len() > MOST_SUMS || !wanted.sums.iter().all(is_a_number) {
            return Err("only numbers can be added up".to_owned());
        }
        match &wanted.by {
            By::Same(name) if table.kind(name)? == Kind::LongText => {
                return Err("a long text can't be what rows have in common".to_owned());
            }
            By::Every(name, length, _) if table.kind(name)? != Kind::Time || *length == 0 => {
                return Err("only times are in periods".to_owned());
            }
            _ => {}
        }
        let by = |row: &Row| match &wanted.by {
            By::Same(name) => row[name].clone(),
            By::Every(name, length, ahead) => {
                let (length, ahead) = (i64::from(*length) * 60_000, i64::from(*ahead) * 60_000);
                let began = |at: i64| (at + ahead).div_euclid(length) * length - ahead;
                row[name].as_i64().map(began).into()
            }
        };
        let mut all: Vec<Group> = Vec::new();
        for row in self.fitting(rows)? {
            let by = by(row);
            let at = all.iter().position(|one| one.by == by).unwrap_or(all.len());
            if at == all.len() {
                all.push(Group {
                    by,
                    count: 0,
                    sums: vec![0; wanted.sums.len()],
                });
            }
            all[at].count += 1;
            for (sum, name) in all[at].sums.iter_mut().zip(&wanted.sums) {
                *sum += row[name].as_i64().unwrap_or(0);
            }
        }
        all.sort_by(|one, other| compare(&one.by, &other.by));
        if wanted.highest_first {
            let highest = |one: &Group| {
                one.sums
                    .first()
                    .copied()
                    .unwrap_or_else(|| one.count.try_into().unwrap_or(i64::MAX))
            };
            all.sort_by_key(|one| std::cmp::Reverse(highest(one)));
        }
        all.truncate(rows.limit.map_or(MOST, |limit| limit as usize).min(MOST));
        Ok(all)
    }

    /// All of them, or none.
    pub fn change(&mut self, Changes(changes): &Changes) -> Result<Made, String> {
        if changes.is_empty() || changes.len() > MOST {
            return Err(format!("between 1 and {MOST} changes at once"));
        }
        // What is wrong with one is said before any is made.
        changes.iter().try_for_each(|change| self.check(change))?;
        let mut after = self.clone();
        let (mut ids, mut left) = (Vec::new(), MOST_TO_CHANGE);
        for (at, change) in changes.iter().enumerate() {
            match after.make(at, change, &mut left) {
                Ok(id) => ids.extend(id),
                Err(Stopped::Made(made)) => return Ok(made),
                Err(Stopped::Wrong(why)) => return Err(why),
            }
        }
        *self = after;
        Ok(Made::All(ids))
    }

    fn check(&self, change: &Change) -> Result<(), String> {
        let (table, _) = self.table(change.table())?;
        let (rows, must) = match change {
            Change::Insert { set, .. } => return table.values(set, true).map(|_| ()),
            Change::Update { rows, set, must } => {
                table.values(set, false)?;
                (rows, must)
            }
            Change::Delete { rows, must } => (rows, must),
        };
        only_conditions(rows)?;
        table.fitting(rows).map(|_| ())?;
        if must.is_some_and(|must| must > MOST as u64) {
            return Err(format!("`must` is at most {MOST}"));
        }
        Ok(())
    }

    /// Make one, and give the id of a new row.
    fn make(&mut self, at: usize, change: &Change, left: &mut usize) -> Result<Option<String>, Stopped> {
        let name = change.table();
        let (table, all) = self.table(name)?;
        let (table, mut all) = (table.clone(), all.clone());
        let mut must_be = |must: Option<u64>, are: usize| {
            if must.is_some_and(|must| must != are as u64) {
                return Err(Stopped::Made(Made::NotSoMany(at)));
            }
            let too_many = || format!("at most {MOST_TO_CHANGE} rows can be changed at once. Do it in several steps");
            *left = left.checked_sub(are).ok_or_else(too_many)?;
            Ok(())
        };
        let mut new = None;
        match change {
            Change::Insert { set, .. } => {
                self.ids += 1;
                let id = format!("01980000-0000-7000-8000-{:012x}", self.ids);
                let mut row: Row = table.columns.keys().map(|name| (name.clone(), Value::Null)).collect();
                row.extend(table.values(set, true)?);
                row.insert("id".to_owned(), id.clone().into());
                all.push(row);
                new = Some(id);
            }
            Change::Update { rows, set, must } => {
                let (fits, values) = (table.fitting(rows)?, table.values(set, false)?);
                let mut found: Vec<_> = all.iter_mut().filter(|row| fits(row)).collect();
                must_be(*must, found.len())?;
                for row in &mut found {
                    row.extend(values.clone());
                    for (name, number) in &set.add {
                        if let (Some(here), Some(number)) = (row[name].as_i64(), number.as_i64()) {
                            let sum = here.checked_add(number).ok_or("the site couldn't answer".to_owned())?;
                            row.insert(name.clone(), sum.into());
                        }
                    }
                }
            }
            Change::Delete { rows, must } => {
                let fits = table.fitting(rows)?;
                must_be(*must, all.iter().filter(|row| fits(row)).count())?;
                all.retain(|row| !fits(row));
            }
        }
        if table.is_taken(&all) {
            return Err(Stopped::Made(Made::Taken(at)));
        }
        self.rows.insert(name.to_owned(), all);
        Ok(new)
    }
}
