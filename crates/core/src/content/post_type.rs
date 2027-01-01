//! The post types of a site: the two built-in ones, and those that are registered as data (record 0002,
//! decisions 4 and 6).

use serde_json::{Value as Json, json};

use super::type_draft::Making;
use super::{Reader, all, is_name, template};
use crate::ports::Storage;
use crate::record::{Kind, Scalar};
use crate::{Error, Id, Query, Record, Result};

/// The most content types of its own that a site has. Every page of the dashboard reads them.
pub const MOST: usize = 100;
/// The most characters in the name of one.
const LONGEST_NAME: usize = 20;
/// The most characters in what people call one.
const LONGEST_LABEL: usize = 60;

/// Where people make the entries of a type in the dashboard. This is the only place that says which type has which
/// (record 0005, "Pages are only built").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Editor {
    /// A text, written from the top: posts, and every type that a site adds.
    Writes,
    /// A page of elements, built by dragging, by keyboard or as code.
    Builds,
}

/// A post type, as far as its entries and their screens need to know it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostType {
    /// Its name, such as `page`.
    pub name: String,
    /// What people call its entries, such as `Recipes`. Empty for the built-in ones, whose names the dashboard
    /// has in every language.
    pub label: String,
    /// Whether its entries can be under each other.
    pub hierarchical: bool,
    /// Whether its entries are only shown inside other pages, in lists and where something points at them. Then they have no
    /// address.
    pub only_inside: bool,
    /// Whether it's only for programs. Then it has no screen of its own and its entries have no address.
    pub hidden: bool,
    /// Where its entries are made.
    pub editor: Editor,
}

/// The post types that every site has, whether their entries can be under each other, and where they are made.
pub const BUILT_IN: [(&str, bool, Editor); 2] = [("post", false, Editor::Writes), ("page", true, Editor::Builds)];

impl PostType {
    fn built_in((name, hierarchical, editor): (&str, bool, Editor)) -> Self {
        Self {
            name: name.to_owned(),
            label: String::new(),
            hierarchical,
            only_inside: false,
            hidden: false,
            editor,
        }
    }

    /// The type that a row describes.
    ///
    /// # Errors
    ///
    /// Returns an error when it isn't a valid post type.
    pub fn from_record(record: &Record) -> Result<Self> {
        let read = Reader::new(record, Kind::PostType)?;
        let name = read.text("name")?;
        let settings = read.json("settings").unwrap_or_default();
        let labels = read.json("labels").unwrap_or_default();
        Ok(Self {
            label: labels["plural"].as_str().unwrap_or(&name).to_owned(),
            hierarchical: settings["hierarchical"] == Json::Bool(true),
            only_inside: settings["only_inside"] == Json::Bool(true),
            // Until it's published for the first time, only those who make it see it.
            hidden: settings["hidden"] == Json::Bool(true) || settings["is_new"] == Json::Bool(true),
            editor: Editor::Writes,
            name,
        })
    }
}

/// What people call the entries of a type, as somebody wrote it.
///
/// # Errors
///
/// Returns [`Error::Invalid`] when it's empty or too long.
pub(crate) fn tidy_label(label: &str) -> Result<String> {
    let label = label.trim();
    if label.is_empty() || label.chars().count() > LONGEST_LABEL || label.chars().any(char::is_control) {
        return Err(Error::Invalid(format!(
            "`label` is what people call the entries, such as `Recipes`, in 1 to {LONGEST_LABEL} characters"
        )));
    }
    Ok(label.to_owned())
}

/// `record` as somebody made it. Everything else in it stays.
pub(crate) fn as_made(record: Record, making: &Making) -> Record {
    let object = |name: &str| match record.get(name) {
        Some(Scalar::Json(json)) if json.is_object() => json.clone(),
        _ => json!({}),
    };
    let (mut labels, mut settings) = (object("labels"), object("settings"));
    labels["plural"] = making.label.as_str().into();
    settings["hierarchical"] = making.hierarchical.into();
    settings["only_inside"] = making.only_inside.into();
    record
        .with("labels", Scalar::Json(labels))
        .with("settings", Scalar::Json(settings))
}

/// Whether a type can have this name at all. The site may have it for something else.
#[must_use]
pub fn can_be_called(name: &str) -> bool {
    is_name(name, LONGEST_NAME) && !name.ends_with('-')
}

/// The record of a new post type, made in the admin. Whether anything else has its name is up to the caller.
///
/// # Errors
///
/// Returns [`Error::Invalid`] when it can't have this name or label.
pub fn new_record(id: Id, name: &str, label: &str, hierarchical: bool) -> Result<Record> {
    if !can_be_called(name) {
        return Err(Error::Invalid(format!(
            "the name of a content type has at most {LONGEST_NAME} lowercase letters, digits, hyphens and \
             underscores, with a letter first, such as `recipe`"
        )));
    }
    let label = tidy_label(label)?;
    Ok(Record::new(Kind::PostType, id)
        .with("name", Scalar::Text(name.to_owned()))
        .with("labels", Scalar::Json(json!({ "plural": label })))
        .with("settings", Scalar::Json(json!({ "hierarchical": hierarchical })))
        .with("source", Scalar::Text("admin".into()))
        .with("schema_version", Scalar::Int(1)))
}

/// Every post type of the site: the built-in ones, its own by name, and last the hidden one of the [templates](super::template).
///
/// # Errors
///
/// Returns an error when storage fails or a stored row isn't a valid post type.
pub async fn list<S: Storage>(storage: &S) -> Result<Vec<PostType>> {
    let mut own = Vec::new();
    for record in all(storage, Query::new(Kind::PostType)).await? {
        let ty = PostType::from_record(&record)?;
        if !BUILT_IN.iter().any(|(name, ..)| *name == ty.name) {
            own.push(ty);
        }
    }
    own.sort_by(|one, other| one.name.cmp(&other.name));
    let built_in = BUILT_IN.into_iter().map(PostType::built_in);
    Ok(built_in.chain(own).chain([template::post_type()]).collect())
}

/// The post type called `name`.
///
/// # Errors
///
/// Returns [`Error::Invalid`] with the names there are when the site doesn't have it.
pub async fn find<S: Storage>(storage: &S, name: &str) -> Result<PostType> {
    if let Some(found) = BUILT_IN.into_iter().find(|(built_in, ..)| *built_in == name) {
        return Ok(PostType::built_in(found));
    }
    if name == template::TYPE {
        return Ok(template::post_type());
    }
    let types = list(storage).await?;
    if let Some(found) = types.iter().find(|ty| ty.name == name) {
        return Ok(found.clone());
    }
    let names: Vec<_> = types
        .iter()
        .filter(|ty| !ty.hidden)
        .map(|ty| ty.name.as_str())
        .collect();
    Err(Error::Invalid(format!(
        "this site has no content type {:?}. It has `{}`",
        name.chars().take(40).collect::<String>(),
        names.join("`, `")
    )))
}
