//! Reads what callers send. A field is named by its id, or by its name with those on the way to it, such as `days.title`.

use serde_json::{Map, Value as Json};

use crate::operations::input::{only, text};
use crate::page::{numbered, read_list};
use crate::schema::form::At;
use crate::{Error, Result};

/// One change to the draft of a content type.
#[derive(Debug, Clone, PartialEq)]
pub enum TypeEdit {
    /// What people call its entries, and whether they can be under each other.
    Set {
        /// Another label.
        label: Option<String>,
        /// Whether they can.
        hierarchical: Option<bool>,
        /// Whether they have no pages of their own.
        only_inside: Option<bool>,
    },
    /// A new field, or a kind of row in flexible content.
    Add(Json, At),
    /// Another place for a field.
    Move(String, At),
    /// Take a field away.
    Remove(String),
    /// A copy of a field, right after it if nobody says where.
    Duplicate(String, Option<At>),
    /// Other settings for a field.
    Change {
        /// The field.
        field: String,
        /// The settings, and `null` for those to take away.
        set: Map<String, Json>,
        /// What the caller saw of them, to be told what it writes over.
        seen: Option<Map<String, Json>>,
    },
    /// Put a field back that was taken off, by its name. Entries still have its values.
    BringBack(String),
}

fn place(json: &Json) -> Result<At> {
    let says = || {
        Error::Invalid(
            "`at` must be one of `{\"before\": field}`, `{\"after\": field}`, `{\"start_of\": field}` and \
             `{\"end_of\": field}`, with `null` for a field that isn't in another"
                .into(),
        )
    };
    let at = json.as_object().filter(|at| at.len() == 1).ok_or_else(says)?;
    let (how, place) = at.iter().next().ok_or_else(says)?;
    let name = place.as_str().map(str::to_owned).filter(|name| !name.is_empty());
    if name.is_none() && !place.is_null() && place != "" {
        return Err(says());
    }
    match (how.as_str(), name) {
        ("before", Some(name)) => Ok(At::Before(name)),
        ("after", Some(name)) => Ok(At::After(name)),
        ("start_of", name) => Ok(At::StartOf(name)),
        ("end_of", name) => Ok(At::EndOf(name)),
        _ => Err(says()),
    }
}

impl TypeEdit {
    /// The names of the edits.
    pub const NAMES: [&'static str; 7] = [
        "set_type",
        "add_field",
        "move_field",
        "remove_field",
        "duplicate_field",
        "change_field",
        "bring_back",
    ];

    /// Read a list of edits.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] for the first one that is wrong, with its number.
    pub fn list_from_json(json: &Json) -> Result<Vec<Self>> {
        let list = read_list(json)?;
        let count = list.len();
        list.into_iter()
            .enumerate()
            .map(|(index, edit)| Self::from_json(edit).map_err(|error| numbered(index + 1, count, error)))
            .collect()
    }

    fn from_json(json: &Map<String, Json>) -> Result<Self> {
        let name = json.get("do").and_then(Json::as_str).unwrap_or_default();
        let what = format!("the edit `{name}`");
        let needs = |key: &str| Error::Invalid(format!("{what} needs `{key}`"));
        let field = || text(json, "field")?.ok_or_else(|| needs("field"));
        let at = || json.get("at").filter(|at| !at.is_null()).map(place).transpose();
        let object = |key: &str| match json.get(key) {
            None | Some(Json::Null) => Ok(None),
            Some(Json::Object(object)) => Ok(Some(object.clone())),
            Some(_) => Err(Error::Invalid(format!("`{key}` must be an object"))),
        };
        match name {
            "set_type" => {
                only(json, &["do", "label", "hierarchical", "only_inside"], &what)?;
                let yes = |key: &str| match json.get(key) {
                    None | Some(Json::Null) => Ok(None),
                    Some(Json::Bool(yes)) => Ok(Some(*yes)),
                    Some(_) => Err(Error::Invalid(format!("`{key}` must be true or false"))),
                };
                Ok(Self::Set {
                    label: text(json, "label")?,
                    hierarchical: yes("hierarchical")?,
                    only_inside: yes("only_inside")?,
                })
            }
            "add_field" => {
                only(json, &["do", "field", "at"], &what)?;
                let field = object("field")?.ok_or_else(|| needs("field"))?;
                Ok(Self::Add(field.into(), at()?.unwrap_or(At::EndOf(None))))
            }
            "move_field" => {
                only(json, &["do", "field", "at"], &what)?;
                Ok(Self::Move(field()?, at()?.ok_or_else(|| needs("at"))?))
            }
            "remove_field" => {
                only(json, &["do", "field"], &what)?;
                Ok(Self::Remove(field()?))
            }
            "duplicate_field" => {
                only(json, &["do", "field", "at"], &what)?;
                Ok(Self::Duplicate(field()?, at()?))
            }
            "change_field" => {
                only(json, &["do", "field", "set", "seen"], &what)?;
                Ok(Self::Change {
                    field: field()?,
                    set: object("set")?.ok_or_else(|| needs("set"))?,
                    seen: object("seen")?,
                })
            }
            "bring_back" => {
                only(json, &["do", "field"], &what)?;
                Ok(Self::BringBack(field()?))
            }
            _ => Err(Error::Invalid(format!(
                "{:?} isn't an edit of a content type. `do` is one of `{}`",
                name.chars().take(40).collect::<String>(),
                Self::NAMES.join("`, `")
            ))),
        }
    }
}
