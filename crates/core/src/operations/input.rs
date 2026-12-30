//! What callers send, read from JSON. The API and the AI tools read it with the same code, so an error says
//! the same everywhere.

use serde_json::{Map, Value as Json};

use crate::content::fields::CONTENT;
use crate::page::{Edit, numbered, read_list};
use crate::schema::Field;
use crate::schema::rows::{self, RowPlace};
use crate::{Error, Id, LanguageTag, Result};

/// An entry to make.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NewEntry {
    /// The post type.
    pub post_type: String,
    /// The language. The site's main one when nobody says.
    pub language: Option<LanguageTag>,
    /// The entry it's a translation of. Without `content`, the new one starts with a copy of its page, whose
    /// elements keep their ids (record 0005, decision 6).
    pub translation_of: Option<Id>,
    /// The title.
    pub title: String,
    /// The slug.
    pub slug: String,
    /// The parent.
    pub parent: Option<Id>,
    /// Field values besides the page.
    pub fields: Map<String, Json>,
    /// The page. The ids of new elements may be left out.
    pub content: Option<Json>,
}

/// A content type to make.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NewType {
    /// Its name in addresses and code, such as `recipe`.
    pub name: String,
    /// What people call its entries, such as `Recipes`.
    pub label: String,
    /// Whether its entries can be under each other.
    pub hierarchical: bool,
    /// Its fields, besides the title and the page that every entry has.
    pub fields: Vec<Field>,
}

impl NewType {
    /// Read a content type to make.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when something is unknown or of the wrong sort.
    pub fn from_json(json: &Json) -> Result<Self> {
        let object = json
            .as_object()
            .ok_or_else(|| Error::Invalid("a new content type must be an object".into()))?;
        only(object, &["name", "label", "hierarchical", "fields"], "a content type")?;
        Ok(Self {
            name: text(object, "name")?.unwrap_or_default(),
            label: text(object, "label")?.unwrap_or_default(),
            hierarchical: match object.get("hierarchical") {
                None | Some(Json::Null) => false,
                Some(Json::Bool(yes)) => *yes,
                Some(_) => return Err(Error::Invalid("`hierarchical` must be true or false".into())),
            },
            fields: match object.get("fields") {
                None | Some(Json::Null) => Vec::new(),
                Some(fields) => Field::read_new(fields)?,
            },
        })
    }
}

/// One change to a working copy.
#[derive(Debug, Clone, PartialEq)]
pub enum EntryEdit {
    /// Another title.
    Title(String),
    /// Another slug.
    Slug(String),
    /// Another parent, or none.
    Parent(Option<Id>),
    /// Another value at a place in the fields, such as `price` or `ingredients.#k3v9x2m7qa.grams`. `null` empties it.
    Field(String, Json),
    /// A row that comes, goes or moves.
    Row(RowEdit),
    /// A change to the page.
    Page(Edit),
}

/// One change to the rows of a repeater, flexible content or a gallery. Rows are named by their places.
#[derive(Debug, Clone, PartialEq)]
pub enum RowEdit {
    /// A new row with these values.
    Add(Map<String, Json>, RowPlace),
    /// Another place for a row, with everything in it.
    Move(String, RowPlace),
    /// Take a row away.
    Remove(String),
    /// A copy of a row, right after it if nobody says where.
    Duplicate(String, Option<RowPlace>),
}

/// Read where a row goes.
fn row_place(json: &Json) -> Result<RowPlace> {
    let says = || {
        Error::Invalid(
            "`at` must be one of `{\"before\": row}`, `{\"after\": row}`, `{\"start_of\": field}` and `{\"end_of\": field}`"
                .into(),
        )
    };
    let at = json.as_object().filter(|at| at.len() == 1).ok_or_else(says)?;
    let (how, place) = at.iter().next().ok_or_else(says)?;
    let place = place.as_str().ok_or_else(says)?.to_owned();
    if rows::field_of(&place) == CONTENT {
        return Err(not_a_field());
    }
    match how.as_str() {
        "before" => Ok(RowPlace::Before(place)),
        "after" => Ok(RowPlace::After(place)),
        "start_of" => Ok(RowPlace::StartOf(place)),
        "end_of" => Ok(RowPlace::EndOf(place)),
        _ => Err(says()),
    }
}

pub(super) fn only(json: &Map<String, Json>, known: &[&str], what: &str) -> Result<()> {
    match json.keys().find(|key| !known.contains(&key.as_str())) {
        None => Ok(()),
        Some(key) => Err(Error::Invalid(format!(
            "{what} has no `{}`. It has `{}`",
            key.chars().take(60).collect::<String>(),
            known.join("`, `")
        ))),
    }
}

pub(super) fn text(json: &Map<String, Json>, key: &str) -> Result<Option<String>> {
    match json.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(Error::Invalid(format!("`{key}` must be text"))),
    }
}

impl NewEntry {
    /// Read an entry to make, of the type `post_type`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when something is unknown or of the wrong sort.
    pub fn from_json(post_type: &str, json: &Json) -> Result<Self> {
        let object = json
            .as_object()
            .ok_or_else(|| Error::Invalid("a new entry must be an object".into()))?;
        only(
            object,
            &[
                "language",
                "translation_of",
                "title",
                "slug",
                "parent",
                "fields",
                "content",
            ],
            "a new entry",
        )?;
        let fields = match object.get("fields") {
            None | Some(Json::Null) => Map::new(),
            Some(Json::Object(fields)) if fields.contains_key(CONTENT) => return Err(not_a_field()),
            Some(Json::Object(fields)) => fields.clone(),
            Some(_) => return Err(Error::Invalid("`fields` must be an object".into())),
        };
        Ok(Self {
            post_type: post_type.to_owned(),
            language: text(object, "language")?.map(|tag| tag.parse()).transpose()?,
            translation_of: text(object, "translation_of")?.map(|id| id.parse()).transpose()?,
            title: text(object, "title")?.unwrap_or_default(),
            slug: text(object, "slug")?.unwrap_or_default(),
            parent: text(object, "parent")?.map(|id| id.parse()).transpose()?,
            fields,
            content: object.get("content").filter(|content| !content.is_null()).cloned(),
        })
    }
}

fn not_a_field() -> Error {
    Error::Invalid(format!(
        "`{CONTENT}` isn't changed as a field. Edit its elements one by one, so that nobody else's changes are lost"
    ))
}

impl EntryEdit {
    /// The names of the edits besides the ones of a page.
    pub const NAMES: [&'static str; 8] = [
        "set_title",
        "set_slug",
        "set_parent",
        "set_field",
        "add_row",
        "move_row",
        "remove_row",
        "duplicate_row",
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
        if let Some(edit) = Edit::from_json(json)? {
            return Ok(Self::Page(edit));
        }
        let name = json.get("do").and_then(Json::as_str).unwrap_or_default();
        let needs = |key: &str| Error::Invalid(format!("the edit `{name}` needs `{key}`"));
        let what = format!("the edit `{name}`");
        let row = || text(json, "row")?.ok_or_else(|| needs("row"));
        let at = || json.get("at").filter(|at| !at.is_null()).map(row_place).transpose();
        match name {
            "set_title" => {
                only(json, &["do", "title"], &what)?;
                Ok(Self::Title(text(json, "title")?.ok_or_else(|| needs("title"))?))
            }
            "set_slug" => {
                only(json, &["do", "slug"], &what)?;
                Ok(Self::Slug(text(json, "slug")?.ok_or_else(|| needs("slug"))?))
            }
            "set_parent" => {
                only(json, &["do", "parent"], &what)?;
                if !json.contains_key("parent") {
                    return Err(needs("parent"));
                }
                Ok(Self::Parent(text(json, "parent")?.map(|id| id.parse()).transpose()?))
            }
            "set_field" => {
                only(json, &["do", "field", "value"], &what)?;
                let field = text(json, "field")?.ok_or_else(|| needs("field"))?;
                if rows::field_of(&field) == CONTENT {
                    return Err(not_a_field());
                }
                let value = json.get("value").ok_or_else(|| needs("value"))?;
                Ok(Self::Field(field, value.clone()))
            }
            "add_row" => {
                only(json, &["do", "row", "at"], &what)?;
                let row = json.get("row").and_then(Json::as_object).ok_or_else(|| needs("row"))?;
                Ok(Self::Row(RowEdit::Add(row.clone(), at()?.ok_or_else(|| needs("at"))?)))
            }
            "move_row" => {
                only(json, &["do", "row", "at"], &what)?;
                Ok(Self::Row(RowEdit::Move(row()?, at()?.ok_or_else(|| needs("at"))?)))
            }
            "remove_row" => {
                only(json, &["do", "row"], &what)?;
                Ok(Self::Row(RowEdit::Remove(row()?)))
            }
            "duplicate_row" => {
                only(json, &["do", "row", "at"], &what)?;
                Ok(Self::Row(RowEdit::Duplicate(row()?, at()?)))
            }
            _ => Err(Error::Invalid(format!(
                "{:?} isn't an edit. `do` is one of `{}`, `{}`",
                name.chars().take(40).collect::<String>(),
                Edit::NAMES.join("`, `"),
                Self::NAMES.join("`, `")
            ))),
        }
    }
}
