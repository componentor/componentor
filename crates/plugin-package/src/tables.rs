//! The tables of a plugin, which are described and not written in SQL (record 0018, Decisions 27, 29 and 31).
//!
//! **A table only ever gets more.** The version before goes on while a new one comes, and somebody can go back. So a column
//! never changes, and what a new version doesn't have stays in the database until the plugin is deleted.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::manifest::{Text, is_key, wrong};
use crate::{InOrder, Wrong};

const MOST_TABLES: usize = 30;
const MOST_COLUMNS: usize = 60;
const MOST_INDEXES: usize = 10;
/// What fits in an index on every database.
const MOST_IN_AN_INDEX: usize = 3;
/// So that the names in the database aren't too long.
const LONGEST_NAME: usize = 24;

/// One table. Each row also has an `id`, which the site gives it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    /// What people call it, on the page for personal data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<Text>,
    /// In the order that people see them on the page for personal data.
    pub columns: InOrder<Column>,
    /// Columns that no two rows have the same values in. Empty ones don't count.
    #[serde(default)]
    pub unique: Vec<Vec<String>>,
    /// Columns that are often looked for.
    #[serde(default)]
    pub index: Vec<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Column {
    /// What people call it, on the page for personal data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<Text>,
    pub kind: ColumnKind,
    /// For a [`ColumnKind::Row`]: the table that the row is in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<String>,
    /// A new row must have it.
    #[serde(default)]
    pub required: bool,
    /// It says who the row is about: an email address, or the id of a user of the site.
    #[serde(default)]
    pub person: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ColumnKind {
    /// Up to 255 characters.
    Text,
    LongText,
    /// A whole one. Write money in its smallest unit.
    Number,
    Switch,
    /// In milliseconds since 1970.
    Time,
    /// The `id` of a row in one of the plugin's tables.
    Row,
}

impl Table {
    fn check(&self, name: &str, all: &BTreeMap<String, Self>) -> Result<(), Wrong> {
        let no = |why: &str| wrong(format!("the table `{}` {why}", name.escape_debug()));
        if !is_name(name) {
            return Err(no("must have a short name, with only small letters, digits and _"));
        }
        if !(1..=MOST_COLUMNS).contains(&self.columns.len()) {
            return Err(no("has no columns, or too many"));
        }
        for (name, column) in self.columns.iter() {
            if !is_name(name) || name == "id" {
                return Err(no("has a column whose name can't be used"));
            }
            let of = column.of.as_ref();
            if (column.kind == ColumnKind::Row) != of.is_some() || of.is_some_and(|of| !all.contains_key(of)) {
                return Err(no("has a column that must say which table it's `of`"));
            }
            if column.person && column.kind != ColumnKind::Text {
                return Err(no("has a `person` that isn't a text"));
            }
        }
        if self.unique.len() + self.index.len() > MOST_INDEXES {
            return Err(no("has too many indexes"));
        }
        for index in self.unique.iter().chain(&self.index) {
            let fits = |name: &String| {
                self.columns
                    .get(name)
                    .is_some_and(|one| one.kind != ColumnKind::LongText)
            };
            if !(1..=MOST_IN_AN_INDEX).contains(&index.len()) || !index.iter().all(fits) {
                return Err(no("has an index on columns that it can't be on"));
            }
        }
        Ok(())
    }

    /// Take in what another version of the same table has, a newer or an older one.
    ///
    /// # Errors
    ///
    /// Fails when one of the two versions couldn't go on with it.
    pub fn grow(&mut self, other: &Self) -> Result<(), String> {
        if other.name.is_some() {
            self.name.clone_from(&other.name);
        }
        for unique in &other.unique {
            // Otherwise the version before would suddenly not be able to write what it always wrote.
            let has_a_new_one = unique.iter().any(|name| !self.columns.contains_key(name));
            if !self.unique.contains(unique) && !has_a_new_one {
                let names = unique.join(", ");
                return Err(format!(
                    "{names} can't become `unique` now. One of the columns must be a new one"
                ));
            }
        }
        for (name, column) in other.columns.iter() {
            let old = self.columns.get(name);
            // Whom a row is about can't change either, or the rows that are there couldn't be found for that person any more.
            let is_what = |column: &Column| (column.kind, column.of.clone(), column.person);
            if old.is_some_and(|old| is_what(old) != is_what(column)) {
                return Err(format!(
                    "the column `{name}` was of another kind before. Use another name"
                ));
            }
        }
        self.columns.grow(&other.columns);
        for (all, others) in [(&mut self.unique, &other.unique), (&mut self.index, &other.index)] {
            let new: Vec<_> = others.iter().filter(|one| !all.contains(one)).cloned().collect();
            all.extend(new);
        }
        Ok(())
    }
}

fn is_name(name: &str) -> bool {
    is_key(name) && name.len() <= LONGEST_NAME
}

pub(crate) fn check(tables: &BTreeMap<String, Table>) -> Result<(), Wrong> {
    if tables.len() > MOST_TABLES {
        return Err(wrong("it has too many tables"));
    }
    tables.iter().try_for_each(|(name, table)| table.check(name, tables))
}
