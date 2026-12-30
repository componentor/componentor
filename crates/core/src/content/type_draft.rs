//! What people work on while they make a content type (record 0015, decisions 34 and 35).
//!
//! It's in the settings of the type's own row, so the draft has the history of the type. What is live is in the field group and
//! in the row itself, as for a type that was made in one go. Posts and pages get a row when somebody begins to change their
//! fields, which has the draft and nothing else.

use serde_json::{Map, Value as Json, json};

use super::Reader;
use crate::record::{Kind, Record, Scalar};
use crate::schema::form::{FIELDS, Form};
use crate::{Error, Result, Timestamp};

/// The most fields that are remembered after somebody took them away. Their values stay in the entries whatever this says.
const MOST_REMOVED: usize = 50;

/// What a type is called and what it has.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Making {
    /// What people call its entries.
    pub label: String,
    /// Whether they can be under each other.
    pub hierarchical: bool,
    /// Whether they are only shown inside other pages, and have none of their own.
    pub only_inside: bool,
    /// Its fields.
    pub form: Form,
}

/// A field that was published once and isn't any more. Entries still have its values.
#[derive(Debug, Clone, PartialEq)]
pub struct Removed {
    /// The names on the way to it.
    pub path: String,
    /// It, as it was.
    pub field: Json,
    /// When it was taken off.
    pub at: Timestamp,
}

/// A type while people work on it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TypeDraft {
    /// Whether it was never published. Nobody can make entries of it yet.
    pub is_new: bool,
    /// Whether there is a draft, which says something else than what is live.
    pub is_draft: bool,
    /// The draft, or what was published last. `None` when nobody has worked on it here.
    pub making: Option<Making>,
    /// The fields as they were published last, while there is a draft. They have the ids that they have in the draft.
    pub live: Option<Form>,
    /// The version of the field group when it was published last.
    pub of: i64,
    /// What was live before that, to take it back.
    pub before: Option<Making>,
    /// What was taken away, the last first.
    pub removed: Vec<Removed>,
}

impl Making {
    fn to_json(&self) -> Json {
        json!({ "label": self.label, "hierarchical": self.hierarchical, "only_inside": self.only_inside,
                "fields": self.form.to_stored() })
    }

    fn from_json(json: &Json) -> Result<Self> {
        Ok(Self {
            label: json["label"].as_str().unwrap_or_default().to_owned(),
            hierarchical: json["hierarchical"] == Json::Bool(true),
            only_inside: json["only_inside"] == Json::Bool(true),
            form: Form::from_stored(&json[FIELDS])?,
        })
    }

    /// All of it as values with rows, to compare two of them.
    #[must_use]
    pub fn to_values(&self) -> Map<String, Json> {
        let mut values = self.form.rows().clone();
        values.insert("label".into(), self.label.clone().into());
        values.insert("hierarchical".into(), self.hierarchical.into());
        values.insert("only_inside".into(), self.only_inside.into());
        values
    }

    /// The other way around.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when a field is wrong.
    pub fn from_values(values: Map<String, Json>) -> Result<Self> {
        Self::from_json(&Json::Object(values))
    }
}

impl TypeDraft {
    /// Read it from the row of a type.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when it isn't valid.
    pub fn from_record(record: &Record) -> Result<Self> {
        let settings = Reader::new(record, Kind::PostType)?.json("settings")?;
        let making = |json: &Json| json.is_object().then(|| Making::from_json(json)).transpose();
        let removed = settings["removed"].as_array().into_iter().flatten().filter_map(|one| {
            Some(Removed {
                path: one["path"].as_str()?.to_owned(),
                field: one["field"].clone(),
                at: Timestamp::from_unix_millis(one["at"].as_i64()?),
            })
        });
        Ok(Self {
            is_new: settings["is_new"] == Json::Bool(true),
            is_draft: settings["is_draft"] == Json::Bool(true),
            making: making(&settings["making"])?,
            live: settings.get("live").map(Form::from_stored).transpose()?,
            of: settings["of"].as_i64().unwrap_or_default(),
            before: making(&settings["before"])?,
            removed: removed.collect(),
        })
    }

    /// Write it into the row of a type. The other settings stay.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when the row has no settings.
    pub fn write_into(&self, record: Record) -> Result<Record> {
        let mut settings = match record.get("settings") {
            Some(Scalar::Json(Json::Object(settings))) => settings.clone(),
            _ => return Err(Error::Invalid("a content type has no settings".into())),
        };
        let mut set = |key: &str, value: Option<Json>| match value {
            Some(value) => drop(settings.insert(key.to_owned(), value)),
            None => drop(settings.remove(key)),
        };
        set("is_new", self.is_new.then_some(Json::Bool(true)));
        set("is_draft", self.is_draft.then_some(Json::Bool(true)));
        set("making", self.making.as_ref().map(Making::to_json));
        set("live", self.live.as_ref().map(Form::to_stored));
        set("of", (self.of != 0).then(|| self.of.into()));
        set("before", self.before.as_ref().map(Making::to_json));
        let removed: Vec<Json> = self
            .removed
            .iter()
            .take(MOST_REMOVED)
            .map(|one| json!({ "path": one.path, "field": one.field, "at": one.at.unix_millis() }))
            .collect();
        set("removed", (!removed.is_empty()).then(|| removed.into()));
        Ok(record.with("settings", Scalar::Json(settings.into())))
    }
}
