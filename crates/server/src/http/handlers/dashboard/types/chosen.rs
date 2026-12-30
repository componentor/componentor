//! The settings of the field that somebody has chosen: its name, its help and whether it's required, and the rest under one more
//! press.

use componentor_core::content::{post_type, taxonomy};
use componentor_core::operations::types::TypeDetails;
use componentor_core::schema::form::FIELDS;
use componentor_core::schema::{Field, FieldType, MAIN_PICTURE};
use fluent_bundle::FluentArgs;
use serde::Serialize;
use serde_json::{Map, Value as Json, json};

use super::super::content::{Desk, name_of};
use super::super::visit::Visit;
use super::kinds::{self, Group};
use super::one::{answer, label_in};

/// The settings that the page shows as they are.
const SETTINGS: [&str; 11] = [
    "label",
    "help",
    "required",
    "multiple",
    "max_length",
    "min",
    "max",
    "whole",
    "add_label",
    "default",
    "same_in_every_language",
];

/// What it is, as the template needs it.
#[derive(Debug, Serialize)]
#[allow(clippy::struct_excessive_bools)] // Each is something else that the page shows or doesn't.
pub struct Chosen {
    id: String,
    name: String,
    /// The names on the way to it, the last one its own.
    code: String,
    /// The kind of field. Empty for a kind of row.
    kind: &'static str,
    kind_name: String,
    icon: &'static str,
    /// Its settings as they are kept, and nothing for those that it hasn't.
    row: Map<String, Json>,
    /// The same without what is inside it, for the script.
    as_json: String,
    is_live: bool,
    /// The fields and kinds of row in it.
    has_inside: bool,
    /// What it can be instead, as JSON of the settings that differ. None once it's live.
    others: Vec<Choice>,
    /// The choices of a select.
    choices: Vec<OneChoice>,
    /// What a relation can point at.
    only: Vec<Choice>,
    /// When it's shown: one for every answer to another field beside it.
    when: Vec<When>,
    when_any: bool,
    may_be_same: bool,
    is_main_picture: bool,
    may_be_main_picture: bool,
}

/// Something in a list that one chooses from.
#[derive(Debug, Serialize)]
struct Choice {
    value: String,
    label: String,
    is_chosen: bool,
}

#[derive(Debug, Serialize)]
struct OneChoice {
    value: String,
    label: String,
}

/// The answers to a field that can show another.
#[derive(Debug, Serialize)]
struct When {
    label: String,
    answers: Vec<Choice>,
}

impl Chosen {
    /// `None` when it isn't there, because somebody took it away.
    pub async fn of(
        visit: &Visit,
        desk: &Desk,
        details: &TypeDetails,
        all: &[Group],
        id: &str,
        has_languages: bool,
    ) -> laravel::Result<Option<Self>> {
        let Ok((path, row)) = details.form.get(id) else {
            return Ok(None);
        };
        // A kind that nobody chooses, such as from a newer version, only has the settings that every field has.
        let (kind, icon) = kinds::of(row).unwrap_or(("", ""));
        let kind_of = |id: &str| all.iter().flat_map(|group| &group.kinds).find(|one| one.id == id);
        let is_live = details.live.contains_key(id);
        let is_top = !path.contains('.');
        let has = |key: &str| {
            row.get(key)
                .and_then(Json::as_array)
                .is_some_and(|list| !list.is_empty())
        };
        let has_inside = has(FIELDS) || has("layouts");
        let mut others = Vec::new();
        // What is in it would go.
        if !is_live && !has_inside && !kind.is_empty() {
            let there = all.iter().flat_map(|group| &group.kinds);
            for one in there.filter(|one| one.is_offered || one.id == kind) {
                others.push(Choice {
                    value: one.settings(),
                    label: one.name.clone(),
                    is_chosen: one.id == kind,
                });
            }
        }
        let choices = row.get("choices").and_then(Json::as_array).into_iter().flatten();
        let text = |json: &Json, key: &str| json[key].as_str().unwrap_or_default().to_owned();
        let choices = choices.map(|one| OneChoice {
            value: text(one, "value"),
            label: text(one, "label"),
        });
        let beside = beside(details, &path)?;
        let when_now = row.get("show_when").cloned().unwrap_or(Json::Null);
        let mut when = Vec::new();
        for field in beside
            .iter()
            .filter(|field| !path.ends_with(&format!(".{}", field.name)) && field.name != path)
        {
            when.extend(answers(visit, field, &when_now)?);
        }
        let when_any = when
            .iter()
            .any(|when: &When| when.answers.iter().any(|answer| answer.is_chosen));
        let is_main_picture = is_top && path == MAIN_PICTURE;
        let has_main = details.form.get(MAIN_PICTURE).is_ok();
        Ok(Some(Self {
            name: label_in(visit, row)?,
            code: path.rsplit('.').next().unwrap_or(&path).to_owned(),
            kind_name: match kind_of(kind) {
                Some(kind) => kind.name.clone(),
                None => visit.text("type-kind-of-row")?,
            },
            is_live,
            has_inside,
            others,
            choices: choices.collect(),
            only: only(visit, desk, row).await?,
            when,
            when_any,
            may_be_same: is_top && has_languages && !kind.is_empty(),
            is_main_picture,
            may_be_main_picture: is_top && kind == "image" && !is_live && !has_main && !details.is_built_in,
            as_json: settings(row).to_string(),
            row: {
                let mut row = row.clone();
                for setting in SETTINGS {
                    row.entry(setting).or_insert_with(|| "".into());
                }
                row
            },
            id: id.trim_start_matches('#').to_owned(),
            kind,
            icon,
        }))
    }
}

/// What is kept about a field, without what is inside it.
pub fn settings(row: &Map<String, Json>) -> Json {
    let mut row = row.clone();
    row.retain(|key, _| ![FIELDS, "layouts"].contains(&key.as_str()));
    Json::Object(row)
}

/// The fields in the same list as the one at `path`.
fn beside(details: &TypeDetails, path: &str) -> laravel::Result<Vec<Field>> {
    let mut fields = details.form.fields()?;
    let mut names: Vec<&str> = path.split('.').collect();
    names.pop();
    let mut names = names.into_iter();
    while let Some(name) = names.next() {
        let Some(field) = fields.into_iter().find(|field| field.name == name) else {
            return Ok(Vec::new());
        };
        fields = match field.ty {
            FieldType::Group(fields) | FieldType::Repeater { fields, .. } => fields,
            FieldType::FlexibleContent { layouts, .. } => {
                let kind = names.next();
                let layout = layouts.into_iter().find(|layout| Some(layout.name.as_str()) == kind);
                layout.map(|layout| layout.fields).unwrap_or_default()
            }
            _ => Vec::new(),
        };
    }
    Ok(fields)
}

/// Each answer to a field that has a few, as a condition in JSON. Several answers that were chosen elsewhere are one more.
fn answers(visit: &Visit, field: &Field, now: &Json) -> laravel::Result<Option<When>> {
    let values: Vec<Json> = match &field.ty {
        FieldType::TrueFalse => vec![true.into(), false.into()],
        FieldType::Select { choices, .. } => choices.iter().map(|choice| choice.value.clone().into()).collect(),
        _ => return Ok(None),
    };
    let mut answers = Vec::new();
    let mut add = |is: Vec<Json>, words: Vec<String>| -> laravel::Result<()> {
        let when = json!({ "field": field.name, "is": is });
        let mut args = FluentArgs::from_iter([("field", field.label.as_str())]);
        args.set("answers", words.join(", "));
        answers.push(Choice {
            is_chosen: when == *now,
            value: when.to_string(),
            label: visit.text_with("type-when", &args)?,
        });
        Ok(())
    };
    for value in values {
        let words = answer(visit, field, &value)?;
        add(vec![value], vec![words])?;
    }
    if now["field"] == *field.name
        && let Some(is) = now["is"].as_array().filter(|is| is.len() > 1)
    {
        let words = is.iter().map(|value| answer(visit, field, value));
        add(is.clone(), words.collect::<laravel::Result<_>>()?)?;
    }
    Ok(Some(When {
        label: field.label.clone(),
        answers,
    }))
}

/// What a relation can point at: the content types, or the lists of terms. Nothing chosen is all of them.
async fn only(visit: &Visit, desk: &Desk, row: &Map<String, Json>) -> laravel::Result<Vec<Choice>> {
    let mut found = Vec::new();
    match row.get("to").and_then(Json::as_str) {
        Some("posts") => {
            for ty in post_type::list(desk.storage()).await? {
                if !ty.hidden {
                    found.push((name_of(visit, &ty)?, ty.name));
                }
            }
        }
        Some("terms") => {
            for one in taxonomy::list(desk.storage()).await? {
                let label = visit.text(&format!("taxonomy-{}", one.name));
                let label = label.unwrap_or_else(|_| one.labels["plural"].as_str().unwrap_or(&one.name).to_owned());
                found.push((label, one.name));
            }
        }
        _ => return Ok(Vec::new()),
    }
    let now = row.get("only").and_then(Json::as_array);
    let is_chosen = |name: &str| now.is_some_and(|now| now.iter().any(|one| one == name));
    let found = found.into_iter().map(|(label, value)| Choice {
        is_chosen: is_chosen(&value),
        value,
        label,
    });
    Ok(found.collect())
}
