//! What publishing a content type would do to the entries that there are. Values are never deleted, but nobody sees them any more when
//! their field is gone.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value as Json, json};

use super::{Loaded, Types};
use crate::access::{Action, Caller};
use crate::content::all_with_ids;
use crate::operations::Host;
use crate::ports::Storage;
use crate::record::{Kind, Scalar};
use crate::schema::form::{Form, has_value};
use crate::schema::{Field, FieldType};
use crate::{Filter, Id, Query, Result, Target};

/// The most entries that are read to count those with something inside another field.
const MOST_READ: usize = 2_000;

/// The values of entries in every version of their fields, and whether there are more entries.
type Entries = (Vec<Vec<Map<String, Json>>>, bool);

/// What goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gone {
    /// The field, with everything in it.
    Field,
    /// One of its choices, by its value, with what people call it.
    Choice(String, String),
}

/// Something that publishing takes away from entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Effect {
    /// The names on the way to the field as it's live.
    pub path: String,
    /// What people call it, with what it's in: `Days › Title`.
    pub label: String,
    /// What goes.
    pub gone: Gone,
    /// The names on the way to where the field is in the draft, when it was moved. The values don't move along.
    pub moved_to: Option<String>,
    /// How many entries have something there, those in the trash included.
    pub entries: u64,
    /// Whether there are more of them, which nobody counted.
    pub or_more: bool,
}

impl Effect {
    /// It as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let mut json = json!({
            "field": self.path,
            "label": self.label,
            "entries": self.entries,
            "or_more": self.or_more,
        });
        if let Gone::Choice(value, _) = &self.gone {
            json["choice"] = value.clone().into();
        }
        if let Some(moved) = &self.moved_to {
            json["moved_to"] = moved.clone().into();
        }
        json
    }
}

/// What is live and not in `form` any more: the outermost of it, each with its label and what goes.
fn gone(live: &[Field], form: &Form) -> Result<Vec<(String, String, Gone)>> {
    fn compare(live: &[Field], new: &[Field], (path, label): (&str, &str), found: &mut Vec<(String, String, Gone)>) {
        for field in live {
            let path = format!("{path}{}", field.name);
            let label = format!("{label}{}", field.label);
            let below = (format!("{path}."), format!("{label} › "));
            let Some(now) = new.iter().find(|one| one.name == field.name) else {
                found.push((path, label, Gone::Field));
                continue;
            };
            match (&field.ty, &now.ty) {
                (FieldType::Group(live), FieldType::Group(new))
                | (FieldType::Repeater { fields: live, .. }, FieldType::Repeater { fields: new, .. }) => {
                    compare(live, new, (&below.0, &below.1), found);
                }
                (FieldType::FlexibleContent { layouts: live, .. }, FieldType::FlexibleContent { layouts: new, .. }) => {
                    for kind in live {
                        let path = format!("{}{}", below.0, kind.name);
                        let label = format!("{}{}", below.1, kind.label);
                        match new.iter().find(|one| one.name == kind.name) {
                            Some(now) => {
                                let below = (format!("{path}."), format!("{label} › "));
                                compare(&kind.fields, &now.fields, (&below.0, &below.1), found);
                            }
                            None => found.push((path, label, Gone::Field)),
                        }
                    }
                }
                (FieldType::Select { choices: live, .. }, FieldType::Select { choices: new, .. }) => {
                    for choice in live {
                        if new.iter().all(|one| one.value != choice.value) {
                            let gone = Gone::Choice(choice.value.clone(), choice.label.clone());
                            found.push((path.clone(), label.clone(), gone));
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let mut found = Vec::new();
    compare(live, &form.fields()?, ("", ""), &mut found);
    Ok(found)
}

/// The fields that are live and not in `form`: the names on the way to each, and its label with those of what it's in.
pub(super) fn fields_gone(live: &[Field], form: &Form) -> Result<Vec<(String, String)>> {
    let gone = gone(live, form)?.into_iter();
    Ok(gone
        .filter(|(_, _, gone)| *gone == Gone::Field)
        .map(|(path, label, _)| (path, label))
        .collect())
}

/// Whether an entry has `choice` at these names.
fn has_choice(values: &Map<String, Json>, names: &[&str], choice: &str) -> bool {
    fn is_there(value: &Json, names: &[&str], choice: &str) -> bool {
        match (names, value) {
            ([], Json::Array(list)) => list.iter().any(|one| one == choice),
            ([], value) => value == choice,
            (_, Json::Array(rows)) => rows.iter().any(|row| is_there(row, names, choice)),
            ([name, rest @ ..], Json::Object(object)) => match object.get(crate::schema::LAYOUT) {
                Some(kind) if kind == *name && !rest.is_empty() => object
                    .get(rest[0])
                    .is_some_and(|value| is_there(value, &rest[1..], choice)),
                Some(kind) if kind.is_string() && object.contains_key(crate::schema::rows::ROW_ID) => false,
                _ => object.get(*name).is_some_and(|value| is_there(value, rest, choice)),
            },
            _ => false,
        }
    }
    let [name, rest @ ..] = names else { return false };
    values.get(*name).is_some_and(|value| is_there(value, rest, choice))
}

impl<S: Storage, H: Host> Types<'_, S, H> {
    /// What publishing the draft would take away from entries. Nothing when it only adds.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`](crate::Error::Refused) when the caller may not change content types, and
    /// [`Error::NotFound`](crate::Error::NotFound) when there's none.
    pub async fn effects(&self, caller: &Caller, name: &str) -> Result<Vec<Effect>> {
        let (_, now) = self.load_for(caller, name, Action::ChangeType).await?;
        self.effects_of(&now, &now.making().form).await
    }

    pub(super) async fn effects_of(&self, now: &Loaded, form: &Form) -> Result<Vec<Effect>> {
        let gone = gone(now.live(), form)?;
        let moved: BTreeMap<String, String> = form.moved().into_iter().collect();
        let mut found = Vec::with_capacity(gone.len());
        // Entries with something in one field are read once, however much of it goes.
        let mut read: BTreeMap<String, Entries> = BTreeMap::new();
        for (path, label, gone) in gone {
            let names: Vec<&str> = path.split('.').collect();
            let (entries, or_more) = if names.len() == 1 && gone == Gone::Field {
                (self.storage.count(&having(&now.ty.name, names[0])).await?, false)
            } else {
                if !read.contains_key(names[0]) {
                    read.insert(names[0].to_owned(), self.values(&now.ty.name, names[0]).await?);
                }
                let (entries, or_more) = &read[names[0]];
                let has = |values: &Map<String, Json>| match &gone {
                    Gone::Field => has_value(values, &names),
                    Gone::Choice(value, _) => has_choice(values, &names, value),
                };
                let count = entries.iter().filter(|versions| versions.iter().any(has)).count();
                (u64::try_from(count).unwrap_or(u64::MAX), *or_more)
            };
            found.push(Effect {
                moved_to: moved.get(&path).filter(|_| gone == Gone::Field).cloned(),
                path,
                label,
                gone,
                entries,
                or_more,
            });
        }
        Ok(found)
    }

    /// The values of entries with something in `field`, each entry with those of its draft. And whether there are more.
    async fn values(&self, ty: &str, field: &str) -> Result<(Vec<Vec<Map<String, Json>>>, bool)> {
        let mut query = having(ty, field).limit(100);
        let mut found = Vec::new();
        loop {
            let page = self.storage.query(&query).await?;
            let ids: BTreeSet<Id> = page.records.iter().map(|record| record.id).collect();
            let mut drafts: BTreeMap<Id, Map<String, Json>> = all_with_ids(self.storage, Kind::Draft, ids)
                .await?
                .into_iter()
                .filter_map(|draft| Some((draft.id, draft.fields()?.clone())))
                .collect();
            for record in &page.records {
                let live = record.fields().cloned();
                found.push(live.into_iter().chain(drafts.remove(&record.id)).collect());
            }
            match page.next {
                Some(_) if found.len() >= MOST_READ => return Ok((found, true)),
                Some(next) => query = query.after(next),
                None => return Ok((found, false)),
            }
        }
    }
}

/// The entries of a type that have something in a field, live or in their draft.
fn having(ty: &str, field: &str) -> Query {
    let has = || Filter::IsNotNull(Target::Field(field.to_owned()));
    Query::new(Kind::Post)
        .column_eq("type", Scalar::Text(ty.into()))
        .filter(Filter::Any(vec![has(), Filter::HasDraft(Some(Box::new(has())))]))
}
