//! Fields: the definitions people, plugins and AI tools make, and the check of every value against them
//! (record 0001, decisions 21 and 22, and record 0002, decision 7).
//!
//! - A [`Field`] is a definition, read from the JSON that a field group stores.
//! - A [`Location`] says which entries a field group is for.
//! - [`Fields`] holds all fields of one entry, and [checks](Fields::check) its values.
//!
//! [`rows`] is about the values inside others: where each one is, and what differs between two versions of them.
//!
//! Nothing here reads or writes storage. [`content`](crate::content) does, and calls this.

mod check;
#[cfg(test)]
mod check_tests;
mod date;
mod definition;
pub mod form;
#[cfg(test)]
mod form_tests;
mod location;
pub(crate) mod rich_text;
pub(crate) mod rows;
#[cfg(test)]
mod rows_tests;

pub use check::{Checked, Moment, Pointer, Problem};
pub(crate) use check::{MAX_PROBLEMS, shown as is_asked};
pub(crate) use definition::LAYOUT;
pub use definition::{
    CONTENT, Choice, Field, FieldType, Layout, MAIN_PICTURE, SEARCH_DESCRIPTION, SEARCH_HIDDEN, SEARCH_PICTURE,
    SEARCH_TITLE, ShowWhen, TYPES, Target,
};
pub use location::Location;
pub use rich_text::plain;
pub use rows::ROW_ID;

/// The fields that one entry has, from every field group that applies to it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Fields(pub Vec<Field>);

impl Fields {
    /// The field called `name`.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Field> {
        self.0.iter().find(|field| field.name == name)
    }

    /// The names of the fields that are the same in every language (record 0004, decision 9).
    pub fn shared(&self) -> impl Iterator<Item = &str> {
        self.0
            .iter()
            .filter(|field| field.same_in_every_language)
            .map(|field| field.name.as_str())
    }
}

/// What a JSON value is, in plain words.
pub(crate) fn describe(value: &serde_json::Value) -> &'static str {
    use serde_json::Value;
    match value {
        Value::Null => "nothing",
        Value::Bool(_) => "true or false",
        Value::Number(_) => "a number",
        Value::String(_) => "text",
        Value::Array(_) => "a list",
        Value::Object(_) => "an object",
    }
}
