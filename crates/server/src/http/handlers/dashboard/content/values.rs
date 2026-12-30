//! What a value of a field says, in words, for the history: what was chosen by what it's called, and what is in a row or a group
//! by its fields.

use std::collections::{BTreeMap, BTreeSet};

use componentor_core::schema::{Field, FieldType, Target, plain};
use componentor_core::visitors::Visitors;
use componentor_core::{Error, Id};
use serde_json::Value as Json;

use super::super::leads::called;
use super::super::visit::Visit;
use super::Desk;
use crate::people::Person;

/// A place in the fields of an entry.
#[derive(Debug, Default)]
pub struct Way<'a> {
    /// The fields on the way that are in others.
    inside: Vec<&'a Field>,
    /// What it's called in a picture of a gallery, which has no fields.
    pub in_picture: Option<&'a str>,
    /// Whether it's a whole row.
    pub is_row: bool,
}

/// The fields that can be in a field, of every kind of row.
fn held(field: &Field) -> Vec<&Field> {
    match &field.ty {
        FieldType::Group(fields) | FieldType::Repeater { fields, .. } => fields.iter().collect(),
        FieldType::FlexibleContent { layouts, .. } => layouts.iter().flat_map(|layout| &layout.fields).collect(),
        _ => Vec::new(),
    }
}

impl<'a> Way<'a> {
    /// The way to `place` from the fields of an entry, as far as they are still there.
    pub fn to(fields: &'a [Field], place: &'a str) -> Self {
        let mut way = Self::default();
        let mut here: Vec<&Field> = fields.iter().collect();
        for part in place.split('.') {
            way.is_row = part.starts_with('#');
            if way.is_row {
                continue;
            }
            let Some(field) = here.iter().copied().find(|field| field.name == part) else {
                way.in_picture = Some(part);
                break;
            };
            here = held(field);
            way.inside.push(field);
        }
        way
    }

    /// The field that it ends at.
    pub fn field(&self) -> Option<&'a Field> {
        self.inside.last().copied()
    }

    /// What the fields inside the first are called.
    pub fn labels(&self) -> impl Iterator<Item = &'a str> {
        self.inside.iter().skip(1).map(|field| field.label.as_str())
    }
}

/// What values point at, before their names are known.
#[derive(Debug, Default)]
pub struct Pointed {
    ids: BTreeMap<Target, BTreeSet<Id>>,
    pub files: Vec<Id>,
}

impl Pointed {
    /// Collect what `value` points at. With `is_row` it's one row of the field.
    pub fn look(&mut self, field: &Field, value: &Json, is_row: bool) {
        match (&field.ty, value) {
            (FieldType::Relation { to, .. }, _) => {
                let ids = ids_in(value).filter_map(|id| id.parse::<Id>().ok());
                self.ids.entry(*to).or_default().extend(ids);
            }
            (FieldType::File, Json::String(id)) => self.files.extend(id.parse::<Id>()),
            (FieldType::Repeater { .. } | FieldType::FlexibleContent { .. }, Json::Array(rows)) if !is_row => {
                rows.iter().for_each(|row| self.look(field, row, true));
            }
            (_, Json::Object(values)) => {
                for inner in held(field) {
                    if let Some(value) = values.get(&inner.name) {
                        self.look(inner, value, false);
                    }
                }
            }
            _ => {}
        }
    }

    /// What all of it is called, by its id.
    pub async fn names(self, visit: &Visit, person: &Person, desk: &Desk) -> laravel::Result<BTreeMap<String, String>> {
        let mut names = BTreeMap::new();
        if self.ids.is_empty() {
            return Ok(names);
        }
        let visitors = Visitors::new(desk.storage(), desk.elements().clone())
            .await?
            .ok_or(Error::NotFound)?;
        for (to, ids) in self.ids {
            names.extend(called(visit, person, desk, &visitors, to, ids).await?);
        }
        Ok(names)
    }
}

fn ids_in(value: &Json) -> impl Iterator<Item = &str> {
    let one = value.as_str().into_iter();
    one.chain(value.as_array().into_iter().flatten().filter_map(Json::as_str))
}

/// What `value` of `field` says. `names` has what is pointed at and the files, and `simple` says everything else.
pub fn said(
    visit: &Visit,
    names: &BTreeMap<String, String>,
    simple: &impl Fn(&Json) -> laravel::Result<String>,
    field: &Field,
    value: &Json,
    is_row: bool,
) -> laravel::Result<String> {
    let inner = |field: &Field, value: &Json, is_row| said(visit, names, simple, field, value, is_row);
    if value.is_null() {
        return simple(value);
    }
    Ok(match (&field.ty, value) {
        (FieldType::Select { choices, .. }, _) => {
            let label = |one: &str| {
                let choice = choices.iter().find(|choice| choice.value == one);
                choice.map_or_else(|| one.to_owned(), |choice| choice.label.clone())
            };
            ids_in(value).map(label).collect::<Vec<_>>().join(", ")
        }
        (FieldType::Relation { .. } | FieldType::File, _) => {
            let gone = visit.text("row-pointed-gone")?;
            let name = |id: &str| names.get(id).unwrap_or(&gone).clone();
            ids_in(value).map(name).collect::<Vec<_>>().join(", ")
        }
        (FieldType::Repeater { .. } | FieldType::FlexibleContent { .. } | FieldType::Gallery, Json::Array(rows)) => {
            let rows = rows.iter().map(|row| inner(field, row, true));
            rows.collect::<laravel::Result<Vec<_>>>()?.join("\n\n")
        }
        (
            FieldType::Group(_) | FieldType::Repeater { .. } | FieldType::FlexibleContent { .. },
            Json::Object(values),
        ) => {
            let layout = match &field.ty {
                FieldType::FlexibleContent { layouts, .. } if is_row => layouts
                    .iter()
                    .find(|layout| values.get("layout").and_then(Json::as_str) == Some(&layout.name)),
                _ => None,
            };
            let mut lines: Vec<String> = layout.iter().map(|layout| layout.label.clone()).collect();
            let fields = layout.map_or_else(|| held(field), |layout| layout.fields.iter().collect());
            for one in fields {
                if let Some(value) = values.get(&one.name) {
                    let value = inner(one, value, false)?;
                    let apart = if value.contains('\n') { "\n" } else { " " };
                    lines.push(format!("{}:{apart}{value}", one.label));
                }
            }
            match lines.is_empty() {
                true => visit.text("row-empty")?,
                false => lines.join("\n"),
            }
        }
        (FieldType::RichText, _) => match plain(value) {
            Some(text) => text,
            None => simple(value)?,
        },
        _ => simple(value)?,
    })
}
