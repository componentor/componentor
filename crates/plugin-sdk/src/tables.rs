//! The plugin's own tables, where it keeps what it must remember.
//!
//! `plugin.json` describes them, and the site makes them. Each row also has an `id`:
//!
//! ```json
//! "tables": {
//!   "things": {
//!     "columns": {
//!       "name": { "kind": "text", "required": true },
//!       "left": { "kind": "number" },
//!       "buyer": { "kind": "text", "person": true }
//!     },
//!     "unique": [["name"]]
//!   }
//! }
//! ```
//!
//! The kinds are `text` (up to 255 characters), `long-text`, `number`, `switch`, `time` in milliseconds since 1970, and `row`
//! with the table it's `of`. A column with `person` holds the email address or the user's id of the person that the row is
//! about, so that the site can find what there is about somebody. Give such a table and its columns a `name`, such as
//! `{ "en": "Orders", "nb": "Bestillinger" }`: that is what the owner of the site
//! reads there, in the order of `plugin.json`. A `long-text` that is a list of
//! pairs in JSON, `[["Size", "Large"]]`, is shown as such.
//!
//! A new version can add tables and columns. It can't change those that are there, and a new `unique` needs a new column.
//!
//! ```no_run
//! use componentor_plugin_sdk::tables::{Changes, col, table};
//!
//! # fn sell() -> Result<(), componentor_plugin_sdk::Error> {
//! // Both happen, or none of it.
//! let sold = Changes::new()
//!     .update(table("things").filter(col("name").is("bread")).filter(col("left").at_least(1)), |set| set.add("left", -1))
//!     .must_change(1)
//!     .insert("sales", |row| row.set("thing", "bread"))
//!     .make()?;
//! # Ok(()) }
//! ```

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{Error, ask};

/// How a column is compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Is {
    #[serde(rename = "=")]
    Same,
    #[serde(rename = "!=")]
    Other,
    #[serde(rename = "<")]
    Less,
    #[serde(rename = "<=")]
    AtMost,
    #[serde(rename = ">")]
    More,
    #[serde(rename = ">=")]
    AtLeast,
    /// One of a list.
    #[serde(rename = "in")]
    In,
    #[serde(rename = "begins")]
    Begins,
    /// `true` for the empty ones, and `false` for the others.
    #[serde(rename = "empty")]
    Empty,
}

/// `[column, how, value]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Condition(pub String, pub Is, pub Value);

/// A column, to make a [`Condition`] of.
#[derive(Debug, Clone)]
pub struct Col(String);

pub fn col(name: impl Into<String>) -> Col {
    Col(name.into())
}

macro_rules! conditions {
    ($($(#[$about:meta])* $name:ident: $is:ident;)*) => {$(
        $(#[$about])*
        #[must_use]
        pub fn $name(self, value: impl Into<Value>) -> Condition {
            Condition(self.0, Is::$is, value.into())
        }
    )*};
}

impl Col {
    conditions! {
        is: Same;
        /// An empty one is neither this nor another.
        is_not: Other;
        less_than: Less;
        at_most: AtMost;
        more_than: More;
        at_least: AtLeast;
        /// One of these. At most 200.
        is_in: In;
        begins_with: Begins;
    }

    #[must_use]
    pub fn is_empty(self, yes: bool) -> Condition {
        Condition(self.0, Is::Empty, yes.into())
    }

    /// For the `id` of a table, and what somebody else has given, such as in an address. The site says no to what can't be an
    /// id. Here that's a row that isn't there.
    #[must_use]
    pub fn is_id(self, given: &str) -> Condition {
        if can_be_id(given) {
            self.is(given)
        } else {
            self.is_empty(true)
        }
    }
}

/// Such as `01980000-0000-7000-8000-000000000000`.
pub(crate) fn can_be_id(text: &str) -> bool {
    text.len() == 36
        && text.char_indices().all(|(at, one)| match at {
            8 | 13 | 18 | 23 => one == '-',
            _ => one.is_ascii_hexdigit(),
        })
}

/// Some rows of a table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rows {
    pub table: String,
    /// All of them must be true.
    #[serde(default, rename = "where")]
    pub conditions: Vec<Condition>,
    /// Columns, each with whether the highest comes first. Then the oldest rows come first.
    #[serde(default)]
    pub sort: Vec<(String, bool)>,
    /// 20 otherwise, and at most 200.
    #[serde(default)]
    pub limit: Option<u32>,
    #[serde(default)]
    pub skip: Option<u32>,
    /// Columns of the kind `row`: each gets the row itself in the place of its id.
    #[serde(default)]
    pub with: Vec<String>,
}

pub fn table(name: impl Into<String>) -> Rows {
    Rows {
        table: name.into(),
        conditions: Vec::new(),
        sort: Vec::new(),
        limit: None,
        skip: None,
        with: Vec::new(),
    }
}

impl Rows {
    #[must_use]
    pub fn filter(mut self, condition: Condition) -> Self {
        self.conditions.push(condition);
        self
    }

    #[must_use]
    pub fn sort(mut self, column: &str) -> Self {
        self.sort.push((column.to_owned(), false));
        self
    }

    #[must_use]
    pub fn sort_down(mut self, column: &str) -> Self {
        self.sort.push((column.to_owned(), true));
        self
    }

    #[must_use]
    pub const fn limit(mut self, limit: u32) -> Self {
        self.limit = Some(limit);
        self
    }

    #[must_use]
    pub const fn skip(mut self, skip: u32) -> Self {
        self.skip = Some(skip);
        self
    }

    /// Get the row that this column names along with each.
    #[must_use]
    pub fn with(mut self, column: &str) -> Self {
        self.with.push(column.to_owned());
        self
    }

    /// The rows, as whatever they can be read as. Each has its `id`.
    ///
    /// # Errors
    ///
    /// When there is no such table or column, or a row can't be read as this.
    pub fn get<Row: DeserializeOwned>(&self) -> Result<Vec<Row>, Error> {
        ask(&json!({ "ask": "rows", "rows": self }))
    }

    /// # Errors
    ///
    /// As [`Rows::get`].
    pub fn first<Row: DeserializeOwned>(self) -> Result<Option<Row>, Error> {
        Ok(self.limit(1).get()?.into_iter().next())
    }

    /// How many there are.
    ///
    /// # Errors
    ///
    /// As [`Rows::get`].
    pub fn count(&self) -> Result<u64, Error> {
        ask(&json!({ "ask": "count", "rows": self }))
    }

    /// The numbers in a column together.
    ///
    /// # Errors
    ///
    /// As [`Rows::get`].
    pub fn sum(&self, column: &str) -> Result<i64, Error> {
        ask(&json!({ "ask": "sum", "rows": self, "column": column }))
    }

    /// The numbers in some columns together, for each day, state or product. At most 200 groups, or as many as [`Rows::limit`]
    /// says. One without rows isn't there.
    ///
    /// ```no_run
    /// use componentor_plugin_sdk::tables::{By, col, table};
    ///
    /// # fn report(from: i64) -> Result<(), componentor_plugin_sdk::Error> {
    /// let sold = table("orders").filter(col("at").at_least(from));
    /// for day in sold.groups(By::day("at", 60), &["total", "tax"])? {
    ///     let (when, orders, total) = (day.by, day.count, day.sums[0]);
    /// }
    /// # Ok(()) }
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Rows::get`].
    pub fn groups(&self, by: By, sums: &[&str]) -> Result<Vec<Group>, Error> {
        self.grouped(by, sums, false)
    }

    /// The same, with the highest first sum first, such as what was sold the most.
    ///
    /// # Errors
    ///
    /// As [`Rows::get`].
    pub fn highest(&self, by: By, sums: &[&str]) -> Result<Vec<Group>, Error> {
        self.grouped(by, sums, true)
    }

    fn grouped(&self, by: By, sums: &[&str], highest_first: bool) -> Result<Vec<Group>, Error> {
        let groups = Groups {
            by,
            sums: sums.iter().map(|&column| column.to_owned()).collect(),
            highest_first,
        };
        ask(&json!({ "ask": "groups", "rows": self, "groups": groups }))
    }
}

/// What rows have in common when they're counted and added up together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum By {
    /// The same in this column, such as a state or a product.
    Same(String),
    /// A time in the same period of so many minutes. The number after it is how many minutes the clock is ahead of the world's,
    /// so that a day begins at midnight where people are.
    Every(String, u32, i32),
}

impl By {
    #[must_use]
    pub fn same(column: &str) -> Self {
        Self::Same(column.to_owned())
    }

    /// The same day, on a clock that is so many minutes ahead of the world's.
    #[must_use]
    pub fn day(column: &str, ahead: i32) -> Self {
        Self::Every(column.to_owned(), 24 * 60, ahead)
    }
}

/// Which groups to make, and in which order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Groups {
    pub by: By,
    /// The columns to add up.
    #[serde(default)]
    pub sums: Vec<String>,
    /// Those with the highest first sum come first, or with the most rows when nothing is added up. Otherwise it's from the
    /// lowest `by` to the highest.
    #[serde(default)]
    pub highest_first: bool,
}

/// Some rows that have something in common.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    /// What it is. For a period, when it began.
    pub by: Value,
    pub count: u64,
    /// In the order that they were asked for.
    pub sums: Vec<i64>,
}

/// What a row gets.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Set {
    #[serde(default)]
    pub values: Map<String, Value>,
    /// Numbers that are added to what is there. Only for rows that are there.
    #[serde(default)]
    pub add: Map<String, Value>,
}

impl Set {
    /// `Value::Null` empties it.
    #[must_use]
    pub fn set(mut self, column: &str, value: impl Into<Value>) -> Self {
        self.values.insert(column.to_owned(), value.into());
        self
    }

    /// An empty one stays empty.
    #[must_use]
    pub fn add(mut self, column: &str, number: i64) -> Self {
        self.add.insert(column.to_owned(), number.into());
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum Change {
    Insert { table: String, set: Set },
    Update { rows: Rows, set: Set, must: Option<u64> },
    Delete { rows: Rows, must: Option<u64> },
}

impl Change {
    /// The one that it's in.
    #[must_use]
    pub fn table(&self) -> &str {
        match self {
            Self::Insert { table, .. } => table,
            Self::Update { rows, .. } | Self::Delete { rows, .. } => &rows.table,
        }
    }
}

/// Several changes that are made together: all of them, or none. At most 200, for at most 1,000 rows that are there already.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Changes(pub Vec<Change>);

/// What came of [`Changes`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Made {
    /// All of them, with the ids of the new rows.
    All(Vec<String>),
    /// None, because this one, counted from 0, changed another number of rows than it must.
    NotSoMany(usize),
    /// None, because this one would have made two rows with the same values where there can be only one.
    Taken(usize),
}

impl Made {
    #[must_use]
    pub const fn is_all(&self) -> bool {
        matches!(self, Self::All(_))
    }
}

impl Changes {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn insert(mut self, table: &str, row: impl FnOnce(Set) -> Set) -> Self {
        let set = row(Set::default());
        self.0.push(Change::Insert {
            table: table.to_owned(),
            set,
        });
        self
    }

    /// Change every row that fits.
    #[must_use]
    pub fn update(mut self, rows: Rows, set: impl FnOnce(Set) -> Set) -> Self {
        let set = set(Set::default());
        self.0.push(Change::Update { rows, set, must: None });
        self
    }

    /// Delete every row that fits.
    #[must_use]
    pub fn delete(mut self, rows: Rows) -> Self {
        self.0.push(Change::Delete { rows, must: None });
        self
    }

    /// Nothing of all this happens unless the last change is made to exactly so many rows.
    #[must_use]
    pub fn must_change(mut self, number: u64) -> Self {
        if let Some(Change::Update { must, .. } | Change::Delete { must, .. }) = self.0.last_mut() {
            *must = Some(number);
        }
        self
    }

    /// Make them.
    ///
    /// # Errors
    ///
    /// When a table or a value isn't right, or the plugin has no space left. Nothing is changed then.
    pub fn make(self) -> Result<Made, Error> {
        ask(&json!({ "ask": "change", "changes": self }))
    }
}

/// Make these changes once for each number, such as that of something that has [happened](crate::hooks::Happened). The site
/// can tell the same thing twice. `table` needs a column `number` that is `unique`, and the number is written there in the
/// same step. Says whether it was the first time.
///
/// # Errors
///
/// As [`Changes::make`]. Also when one of the changes couldn't be made for another reason than the number.
pub fn once(table: &str, number: i64, changes: Changes) -> Result<bool, Error> {
    let mut all = Changes::new().insert(table, |row| row.set("number", number));
    all.0.extend(changes.0);
    match all.make()? {
        Made::All(_) => Ok(true),
        Made::Taken(0) => Ok(false),
        other => Err(Error::new(format!("the changes couldn't be made: {other:?}"))),
    }
}
