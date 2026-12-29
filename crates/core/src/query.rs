//! Queries: what to read, described without SQL (record 0002, decision 10).
//!
//! A [`Query`] names a [`Kind`], filters on columns or on fields of the field document, an
//! order over columns, and a keyset [`Cursor`] and limit for paging. Every adapter turns it into
//! its own database's query. Ordering always ends with the id, so pages never overlap or skip.

use std::collections::BTreeMap;

use crate::record::{Column, ColumnType, FIELDS, Kind, Record, Scalar, validate_field_name};
use crate::{Error, Id, Result};

/// The most records one page may hold.
pub const MAX_LIMIT: u32 = 1_000;

/// What a filter or order looks at.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Target {
    /// A column of the kind's table, including `id`, `version`, `created_at` and `updated_at`.
    Column(String),
    /// A field of the field document, by name.
    Field(String),
}

/// How a filter compares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Comparison {
    /// Equal.
    Eq,
    /// Not equal. Rows where the target is NULL don't match.
    Ne,
    /// Less than.
    Lt,
    /// Less than or equal.
    Le,
    /// Greater than.
    Gt,
    /// Greater than or equal.
    Ge,
}

/// One condition. A query matches the rows that meet all of its filters.
#[derive(Debug, Clone, PartialEq)]
pub enum Filter {
    /// Compare the target with a value.
    Compare {
        /// What to compare.
        target: Target,
        /// How to compare.
        comparison: Comparison,
        /// The value to compare with.
        value: Scalar,
    },
    /// The target equals one of the values.
    In {
        /// What to compare.
        target: Target,
        /// The values to match. An empty list matches nothing.
        values: Vec<Scalar>,
    },
    /// The target is NULL, or for a field, missing or JSON `null`.
    IsNull(Target),
    /// The target is not NULL.
    IsNotNull(Target),
    /// The entry has one of these terms. An empty list matches nothing.
    HasTerm(Vec<Id>),
    /// The text of the column may have `text` in it, whatever the case of the letters. In a JSON column it's the text of
    /// the document, so the names in it count too.
    ///
    /// Databases disagree about upper and lower case outside A to Z. So this only leaves out rows that surely
    /// don't have it, and whoever asks checks the rest.
    MayContain {
        /// A text or JSON column.
        column: String,
        /// What to look for.
        text: String,
    },
    /// The entry has a draft, and that draft meets the condition if there is one.
    HasDraft(Option<Box<Filter>>),
    /// At least one of these conditions is met. An empty list matches nothing.
    Any(Vec<Filter>),
}

/// One column to order by.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SortKey {
    /// The column. One that may be NULL can only be ordered by when a filter leaves those rows out.
    pub column: String,
    /// Largest first.
    pub descending: bool,
}

/// Where the next page starts: the order's values of the last record of the previous page,
/// ending with its id. Only meaningful for the query that produced it.
#[derive(Debug, Clone, PartialEq)]
pub struct Cursor(pub Vec<Scalar>);

/// A read of records of one kind.
#[derive(Debug, Clone, PartialEq)]
pub struct Query {
    /// The kind to read.
    pub kind: Kind,
    /// Conditions every record must meet.
    pub filters: Vec<Filter>,
    /// The order, before the id that always ends it.
    pub order: Vec<SortKey>,
    /// Start after this position.
    pub after: Option<Cursor>,
    /// The most records to return.
    pub limit: u32,
}

/// One page of results.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    /// The records, in order.
    pub records: Vec<Record>,
    /// The cursor of the next page, or `None` when this page is the last.
    pub next: Option<Cursor>,
}

/// Some columns of a record. It isn't a [`Record`], so that nobody can write back half of one.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The record's id.
    pub id: Id,
    /// The values of the columns that were asked for, by name.
    pub values: BTreeMap<String, Scalar>,
}

impl Row {
    /// The text in the column `name`, or none if it holds no text.
    #[must_use]
    pub fn text(&self, name: &str) -> Option<&str> {
        match self.values.get(name) {
            Some(Scalar::Text(text)) => Some(text),
            _ => None,
        }
    }

    /// The id in the column `name`, if there is one.
    #[must_use]
    pub fn id_in(&self, name: &str) -> Option<Id> {
        match self.values.get(name) {
            Some(Scalar::Id(id)) => Some(*id),
            _ => None,
        }
    }
}

impl Query {
    /// Every record of `kind`, in id order, 100 at a time.
    #[must_use]
    pub const fn new(kind: Kind) -> Self {
        Self {
            kind,
            filters: Vec::new(),
            order: Vec::new(),
            after: None,
            limit: 100,
        }
    }

    /// Add the condition `filter`.
    #[must_use]
    pub fn filter(mut self, filter: Filter) -> Self {
        self.filters.push(filter);
        self
    }

    /// Only records whose column `name` equals `value`.
    #[must_use]
    pub fn column_eq(self, name: &str, value: Scalar) -> Self {
        self.filter(Filter::Compare {
            target: Target::Column(name.to_owned()),
            comparison: Comparison::Eq,
            value,
        })
    }

    /// Only records whose field `name` equals `value`.
    #[must_use]
    pub fn field_eq(self, name: &str, value: Scalar) -> Self {
        self.filter(Filter::Compare {
            target: Target::Field(name.to_owned()),
            comparison: Comparison::Eq,
            value,
        })
    }

    /// Order by `column`, after any order already given.
    #[must_use]
    pub fn order_by(mut self, column: &str, descending: bool) -> Self {
        self.order.push(SortKey {
            column: column.to_owned(),
            descending,
        });
        self
    }

    /// Start after `cursor`.
    #[must_use]
    pub fn after(mut self, cursor: Cursor) -> Self {
        self.after = Some(cursor);
        self
    }

    /// Return at most `limit` records.
    #[must_use]
    pub const fn limit(mut self, limit: u32) -> Self {
        self.limit = limit;
        self
    }

    /// The full order: the query's keys, then the id in the direction of the last of them, unless the id
    /// is already a key. An index is read in one direction, so MySQL and MariaDB would otherwise sort
    /// every row that matches to find the newest ten.
    #[must_use]
    pub fn full_order(&self) -> Vec<SortKey> {
        let mut order = self.order.clone();
        if !order.iter().any(|key| key.column == "id") {
            order.push(SortKey {
                column: "id".into(),
                descending: order.last().is_some_and(|key| key.descending),
            });
        }
        order
    }

    /// The cursor that starts after `record`.
    #[must_use]
    pub fn cursor_after(&self, record: &Record) -> Cursor {
        Cursor(
            self.full_order()
                .iter()
                .map(|key| common_or_value(record, &key.column))
                .collect(),
        )
    }

    /// Check the query against its kind: targets exist, values fit their columns, ordered columns
    /// are never NULL, the cursor matches the order, and the limit is between 1 and
    /// [`MAX_LIMIT`].
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] describing the first problem.
    pub fn validate(&self) -> Result<()> {
        if !(1..=MAX_LIMIT).contains(&self.limit) {
            return Err(Error::Invalid(format!(
                "a query's limit must be between 1 and {MAX_LIMIT}"
            )));
        }
        self.filters.iter().try_for_each(|filter| self.check_filter(filter))?;
        let order = self.full_order();
        for key in &order {
            let column = self
                .kind
                .column(&key.column)
                .ok_or_else(|| self.no_column(&key.column))?;
            if (column.nullable && !self.leaves_out_null(&key.column)) || column.ty == ColumnType::Json {
                return Err(Error::Invalid(format!(
                    "a {} can't be ordered by `{}`, which may be NULL or is JSON",
                    self.kind, key.column
                )));
            }
        }
        if let Some(Cursor(values)) = &self.after {
            if values.len() != order.len() {
                return Err(Error::Invalid("the cursor doesn't match the query's order".into()));
            }
            for (key, value) in order.iter().zip(values) {
                self.check_value(&Target::Column(key.column.clone()), value)?;
            }
        }
        Ok(())
    }

    /// The kind's own columns that are called `names`, and when it was changed.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when the kind has no such column.
    pub fn columns(&self, names: &[&str]) -> Result<Vec<&'static Column>> {
        let own = self.kind.columns();
        let find = |name: &&str| match *name {
            "updated_at" => self.kind.column(name),
            _ => own.iter().find(|column| column.name == *name),
        };
        names
            .iter()
            .map(|name| find(name).ok_or_else(|| self.no_column(name)))
            .collect()
    }

    fn check_filter(&self, filter: &Filter) -> Result<()> {
        match filter {
            Filter::Compare { target, value, .. } => self.check_value(target, value),
            Filter::In { target, values } => values.iter().try_for_each(|value| self.check_value(target, value)),
            Filter::IsNull(target) | Filter::IsNotNull(target) => self.check_target(target),
            Filter::HasTerm(_) if self.kind.has_terms() => Ok(()),
            Filter::HasTerm(_) => Err(Error::Invalid(format!("a {} has no terms", self.kind))),
            Filter::MayContain { column, .. } => match self.kind.column(column) {
                Some(found) if matches!(found.ty, ColumnType::Text | ColumnType::Json) => Ok(()),
                Some(_) => Err(Error::Invalid(format!("`{column}` of a {} isn't text", self.kind))),
                None => Err(self.no_column(column)),
            },
            Filter::HasDraft(_) if self.kind != Kind::Post => {
                Err(Error::Invalid(format!("a {} has no draft", self.kind)))
            }
            Filter::HasDraft(None) => Ok(()),
            Filter::HasDraft(Some(filter)) => Self::new(Kind::Draft).check_filter(filter),
            Filter::Any(filters) => filters.iter().try_for_each(|filter| self.check_filter(filter)),
        }
    }

    /// Whether a filter leaves out the rows where `column` is NULL. Every comparison does.
    fn leaves_out_null(&self, column: &str) -> bool {
        self.filters.iter().any(|filter| match filter {
            Filter::Compare { target, .. } | Filter::In { target, .. } | Filter::IsNotNull(target) => {
                *target == Target::Column(column.to_owned())
            }
            _ => false,
        })
    }

    fn check_target(&self, target: &Target) -> Result<()> {
        match target {
            Target::Column(name) => self.kind.column(name).map(|_| ()).ok_or_else(|| self.no_column(name)),
            Target::Field(name) => {
                if !self.kind.has_fields() {
                    return Err(Error::Invalid(format!("a {} has no `{FIELDS}`", self.kind)));
                }
                validate_field_name(name)
            }
        }
    }

    fn check_value(&self, target: &Target, value: &Scalar) -> Result<()> {
        self.check_target(target)?;
        match target {
            Target::Column(name) => {
                let column = self.kind.column(name).ok_or_else(|| self.no_column(name))?;
                if matches!(value, Scalar::Null) || !value.fits(column) {
                    return Err(Error::Invalid(format!(
                        "`{name}` of a {} can't be compared with {value:?}",
                        self.kind
                    )));
                }
            }
            Target::Field(name) => {
                if !matches!(value, Scalar::Bool(_) | Scalar::Int(_) | Scalar::Text(_)) {
                    return Err(Error::Invalid(format!(
                        "the field `{name}` can only be compared with a boolean, number or text"
                    )));
                }
            }
        }
        Ok(())
    }

    fn no_column(&self, name: &str) -> Error {
        Error::Invalid(format!("a {} has no column `{name}`", self.kind))
    }
}

/// The value of a column of `record`, including the columns every record has.
fn common_or_value(record: &Record, column: &str) -> Scalar {
    match column {
        "id" => Scalar::Id(record.id),
        "version" => Scalar::Int(i64::try_from(record.version).unwrap_or(i64::MAX)),
        "created_at" => Scalar::Timestamp(record.created_at),
        "updated_at" => Scalar::Timestamp(record.updated_at),
        "clocks" => Scalar::Json(record.clocks_json()),
        name => record.get(name).cloned().unwrap_or(Scalar::Null),
    }
}

#[cfg(test)]
mod tests {
    use super::{Cursor, Filter, Query, Target};
    use crate::record::{Kind, Record, Scalar};
    use crate::{Id, Timestamp};

    #[test]
    fn the_order_always_ends_with_the_id() {
        let query = Query::new(Kind::Post).order_by("menu_order", true);
        let columns: Vec<_> = query.full_order().into_iter().map(|key| key.column).collect();

        assert_eq!(columns, ["menu_order", "id"]);
    }

    #[test]
    fn valid_queries_pass() {
        Query::new(Kind::Post)
            .column_eq("status", Scalar::Text("publish".into()))
            .field_eq("price", Scalar::Int(129))
            .order_by("created_at", true)
            .limit(20)
            .validate()
            .unwrap();
        Query::new(Kind::Post)
            .filter(Filter::IsNotNull(Target::Column("published_at".into())))
            .filter(Filter::HasTerm(vec![]))
            .order_by("published_at", true)
            .validate()
            .unwrap();
    }

    #[test]
    fn bad_queries_are_refused() {
        let bad = [
            Query::new(Kind::Post).column_eq("nope", Scalar::Int(1)),
            Query::new(Kind::Post).column_eq("menu_order", Scalar::Text("1".into())),
            Query::new(Kind::Post).column_eq("title", Scalar::Null),
            Query::new(Kind::Post).field_eq("Bad", Scalar::Int(1)),
            Query::new(Kind::Role).field_eq("price", Scalar::Int(1)),
            Query::new(Kind::Post).field_eq("price", Scalar::Null),
            Query::new(Kind::Post).field_eq("price", Scalar::Json(serde_json::json!([1]))),
            Query::new(Kind::Post).filter(Filter::IsNull(Target::Column("nope".into()))),
            Query::new(Kind::Post).filter(Filter::In {
                target: Target::Column("menu_order".into()),
                values: vec![Scalar::Int(1), Scalar::Text("2".into())],
            }),
            Query::new(Kind::Post).order_by("nope", false),
            Query::new(Kind::Post).order_by("published_at", false),
            Query::new(Kind::Post).order_by("fields", false),
            Query::new(Kind::User).filter(Filter::HasTerm(vec![])),
            Query::new(Kind::Post)
                .filter(Filter::IsNotNull(Target::Column("parent_id".into())))
                .order_by("published_at", false),
            Query::new(Kind::Post).limit(0),
            Query::new(Kind::Post).limit(1_001),
            Query::new(Kind::Post).after(Cursor(vec![])),
            Query::new(Kind::Post).after(Cursor(vec![Scalar::Int(1)])),
        ];
        for query in bad {
            assert!(query.validate().is_err(), "{query:?}");
        }
    }

    #[test]
    fn an_order_that_names_the_id_keeps_its_direction() {
        let order = Query::new(Kind::Post).order_by("id", true).full_order();

        assert_eq!(order.len(), 1);
        assert!(order[0].descending);

        // The id follows the key before it, so that an index serves the whole order.
        let descending = |query: Query| query.full_order().last().unwrap().descending;
        assert!(descending(Query::new(Kind::Post).order_by("published_at", true)));
        assert!(!descending(Query::new(Kind::Post).order_by("published_at", false)));
        assert!(!descending(Query::new(Kind::Post)));
    }

    #[test]
    fn a_cursor_holds_what_the_order_compares() {
        let id = Id::v7(Timestamp::from_unix_millis(1), [1; 10]).unwrap();
        let mut record = Record::new(Kind::Role, id).with("name", Scalar::Text("editor".into()));
        record.version = 4;
        record.created_at = Timestamp::from_unix_millis(10);
        record.updated_at = Timestamp::from_unix_millis(20);
        let query = ["name", "version", "created_at", "updated_at"]
            .into_iter()
            .fold(Query::new(Kind::Role), |query, column| query.order_by(column, false));

        let cursor = query.cursor_after(&record);

        assert_eq!(
            cursor.0,
            [
                Scalar::Text("editor".into()),
                Scalar::Int(4),
                Scalar::Timestamp(record.created_at),
                Scalar::Timestamp(record.updated_at),
                Scalar::Id(id),
            ]
        );
        query.after(cursor).validate().unwrap();
    }
}
