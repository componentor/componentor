//! Checks values against their definitions, and brings them into one form.
//!
//! A value is checked when it changes. One that stays the same is kept as it is, even if its field is
//! gone or has become another type since. So changing a definition never loses a value, and never stands
//! in the way of an edit of something else.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde_json::{Map, Value as Json, json};

use super::definition::{LAYOUT, MAX_ROWS};
use super::rows::{ROW_ID, row_id};
use super::{Field, FieldType, Fields, Target, date, describe, rich_text};
use crate::page::{BlockId, Elements, MAX_WORDS, Page, ids_in, one_line};
use crate::record::Kind;
use crate::{Error, Id, Result};

/// The largest number either way. Beyond it, a computer's usual numbers skip some whole ones, and a
/// browser would show another number than the one that was saved.
pub const MAX_NUMBER: f64 = 9_007_199_254_740_991.0;
/// The most decimals. With 15 digits, more can't be stored exactly everywhere.
const MAX_DECIMALS: i64 = 22;
/// The most bytes that the values of one entry take, as JSON. Its page has a limit of its own.
pub const MAX_BYTES: usize = 1024 * 1024;
/// The most problems to report at once. Checking ends there.
pub(crate) const MAX_PROBLEMS: usize = 50;
/// How many values more than there are fields an entry, a group or a row may come with before it's refused
/// unread. A few with wrong names each get their own answer.
const MAX_EXTRA: usize = 1_000;

/// What is wrong with one value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// Which one, such as `price` or `ingredients.2.grams`. Rows count from 0.
    pub field: String,
    /// The same as people see it, such as `Ingredients, row 3, Grams`.
    pub label: String,
    /// What is wrong, as the end of a sentence that starts with the label.
    pub message: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.label == self.field {
            write!(f, "`{}` {}", self.field, self.message)
        } else {
            write!(f, "{} (`{}`) {}", self.label, self.field, self.message)
        }
    }
}

/// What happens to the entry whose values are checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Moment {
    /// It's new, so fields that nobody mentions get their default.
    pub new: bool,
    /// Whether required fields matter now. They don't for a draft.
    pub complete: bool,
    /// Whether they mattered before.
    pub was_complete: bool,
}

/// Something that a value points at: an entry, or a picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pointer {
    /// The field, with the fields and layouts it's inside, such as `ingredients.product`.
    pub field: String,
    /// Where the value is, as in [`Problem::field`].
    pub place: String,
    /// The same as people see it.
    pub label: String,
    /// What it must be.
    pub to: Kind,
    /// The post types or taxonomies it may have. Empty for any.
    pub only: Vec<String>,
    /// The entry or the picture.
    pub id: Id,
}

/// Values that passed.
#[derive(Debug, Clone, PartialEq)]
pub struct Checked {
    /// The values, in the form to store.
    pub values: Map<String, Json>,
    /// What they point at that they didn't before. Only storage knows whether it exists.
    pub new_pointers: Vec<Pointer>,
}

impl Fields {
    /// Check `now`, the values of an entry, against these fields. `was` holds the values it had. `what`
    /// names what the entry is, for messages.
    ///
    /// Empty values, such as `null`, an empty text and an empty list, are left out of the result.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Fields`] with everything that is wrong.
    pub fn check(
        &self,
        was: &Map<String, Json>,
        now: &Map<String, Json>,
        what: &str,
        moment: Moment,
    ) -> Result<Checked> {
        if now.len() > was.len() + self.0.len() + MAX_EXTRA {
            return Err(Error::Fields(vec![Problem {
                field: "fields".into(),
                label: "All fields together".into(),
                message: format!("hold {} values, and {what} has {} fields", now.len(), self.0.len()),
            }]));
        }
        let entering = moment.complete && !moment.was_complete;
        let mut check = Check::new(moment.complete);
        let mut values = Map::new();
        let mut changed = false;
        for (name, value) in now {
            if check.is_full() {
                break;
            }
            let field = self.get(name);
            if was.get(name) == Some(value) {
                if entering && let Some(field) = field {
                    // It isn't checked again, but what is required inside it matters from now on.
                    let mut inside = Check {
                        only_missing: true,
                        most: MAX_PROBLEMS - check.problems.len(),
                        ..Check::new(true)
                    };
                    inside.enter(field, |inside| inside.value(field, value, None));
                    check.problems.append(&mut inside.problems);
                }
                values.insert(name.clone(), value.clone());
                continue;
            }
            changed = true;
            match field {
                Some(field) => {
                    if let Some(value) = check.enter(field, |check| check.value(field, value, was.get(name))) {
                        values.insert(name.clone(), value);
                    }
                }
                None if value.is_null() => {}
                None => check.unknown(name, what, &self.0),
            }
        }
        for field in &self.0 {
            if moment.new
                && !now.contains_key(&field.name)
                && let Some(default) = &field.default
            {
                values.insert(field.name.clone(), default.clone());
            }
        }
        for field in &self.0 {
            if (entering || was.contains_key(&field.name))
                && !values.contains_key(&field.name)
                && !check.has_problem(&field.name)
                && shown(field, &self.0, &values)
            {
                check.absent(field);
            }
        }
        if changed && !check.is_full() {
            let is_page = |name: &str| self.get(name).is_some_and(|field| field.ty == FieldType::Page);
            let bytes = |values: &Map<String, Json>| {
                let mut values = values.clone();
                values.retain(|name, _| !is_page(name));
                Json::Object(values).to_string().len()
            };
            let size = bytes(&values);
            if size > MAX_BYTES && size > bytes(was) {
                check.problems.push(Problem {
                    field: "fields".into(),
                    label: "All fields together".into(),
                    message: format!("take {size} bytes, and the most is {MAX_BYTES}"),
                });
            }
        }
        if !check.problems.is_empty() {
            return Err(Error::Fields(check.problems));
        }
        let key = |pointer: &Pointer| (pointer.field.clone(), pointer.id);
        let before: BTreeSet<_> = self.pointers(was).iter().map(key).collect();
        let mut new_pointers = self.pointers(&values);
        new_pointers.retain(|pointer| !before.contains(&key(pointer)));
        Ok(Checked { values, new_pointers })
    }

    /// Everything that `values` point at, in order: what is in relation fields, and the pictures in image fields and on
    /// the page. Values that aren't valid for
    /// their field, such as ones from before it became a relation, are passed over.
    #[must_use]
    pub fn pointers(&self, values: &Map<String, Json>) -> Vec<Pointer> {
        let mut found = Vec::new();
        collect(&self.0, values, &mut Place::default(), &mut found);
        found
    }

    /// The names of the values that no longer fit: their field is gone, or it holds something else now.
    /// They are kept until someone changes them.
    #[must_use]
    pub fn left_behind(&self, values: &Map<String, Json>) -> Vec<String> {
        let fits = |name: &str, value: &Json| {
            self.get(name).is_some_and(|field| {
                let mut check = Check::for_one();
                check.enter(field, |check| check.value(field, value, None));
                check.problems.is_empty() && !matches!(field.ty, FieldType::Newer(_))
            })
        };
        values
            .iter()
            .filter(|(name, value)| !fits(name, value))
            .map(|(name, _)| name.clone())
            .collect()
    }
}

/// The default of `field` in the form to store, or what is wrong with it.
pub(super) fn check_default(field: &Field, default: &Json) -> std::result::Result<Option<Json>, String> {
    let mut check = Check::for_one();
    let value = check.enter(field, |check| check.value(field, default, None));
    match check.problems.first() {
        Some(problem) => Err(format!("it {}", problem.message)),
        None => Ok(value),
    }
}

/// The nearest number that every database gives back exactly, or `None` if it's too large or has too many
/// decimals.
///
/// MySQL reads a decimal number in JSON with a small error unless it has few digits, so one with decimals
/// gets 15 digits, as in a spreadsheet: a third is stored as 0.333333333333333. Whole numbers are exact.
pub(super) fn exact(number: f64) -> Option<f64> {
    if number.abs() > MAX_NUMBER || !number.is_finite() {
        return None;
    }
    if number.fract() == 0.0 {
        return Some(number);
    }
    let text = format!("{number:.14e}");
    let (digits, power) = text.split_once('e')?;
    let decimals = digits.split_once('.')?.1.trim_end_matches('0').len();
    let decimals = i64::try_from(decimals).ok()? - power.parse::<i64>().ok()?;
    if decimals > MAX_DECIMALS {
        return None;
    }
    text.parse().ok()
}

/// A number in the form to store: without decimals if it has none.
pub(super) fn number(number: f64) -> Json {
    if number.fract() == 0.0 && number.abs() <= MAX_NUMBER {
        #[allow(clippy::cast_possible_truncation)] // It's whole, and i64 holds far more.
        return Json::from(number as i64);
    }
    Json::from(number)
}

/// Whether people see `field`, given the values next to it.
pub(crate) fn shown(field: &Field, fields: &[Field], values: &Map<String, Json>) -> bool {
    let Some(when) = &field.show_when else {
        return true;
    };
    match values.get(&when.field) {
        Some(Json::Array(chosen)) => chosen.iter().any(|value| when.is.contains(value)),
        Some(value) => when.is.contains(value),
        // Nobody has touched it yet, which for a yes or no is a no.
        None => {
            let other = fields.iter().find(|other| other.name == when.field);
            other.is_some_and(|other| other.ty == FieldType::TrueFalse) && when.is.contains(&Json::Bool(false))
        }
    }
}

/// Where in an entry's values something is.
#[derive(Debug, Default)]
struct Place {
    /// `ingredients.2.grams`
    path: Vec<String>,
    /// `Ingredients`, `row 3`, `Grams`
    labels: Vec<String>,
    /// `ingredients.grams`
    field: Vec<String>,
}

impl Place {
    fn at<T>(&mut self, field: &Field, then: impl FnOnce(&mut Self) -> T) -> T {
        self.path.push(field.name.clone());
        self.labels.push(field.label.clone());
        self.field.push(field.name.clone());
        let result = then(self);
        self.path.pop();
        self.labels.pop();
        self.field.pop();
        result
    }

    fn row<T>(&mut self, index: usize, then: impl FnOnce(&mut Self) -> T) -> T {
        self.path.push(index.to_string());
        self.labels.push(format!("row {}", index + 1));
        let result = then(self);
        self.path.pop();
        self.labels.pop();
        result
    }
}

fn collect(fields: &[Field], values: &Map<String, Json>, place: &mut Place, found: &mut Vec<Pointer>) {
    for field in fields {
        let Some(value) = values.get(&field.name) else {
            continue;
        };
        place.at(field, |place| match &field.ty {
            FieldType::Relation { to, only, .. } => {
                let ids = match value {
                    Json::Array(list) => list.as_slice(),
                    one => std::slice::from_ref(one),
                };
                let to = match to {
                    Target::Posts => Kind::Post,
                    Target::Terms => Kind::Term,
                    Target::Users => Kind::User,
                };
                point(found, place, to, only, ids.iter().filter_map(id));
            }
            FieldType::Image => {
                let picture = value.get("picture").and_then(id);
                point(found, place, Kind::Media, &[], picture);
            }
            FieldType::File => point(found, place, Kind::Media, &[], id(value)),
            FieldType::Gallery => {
                for (index, row) in rows(value) {
                    let picture = row.get("picture").and_then(id);
                    place.row(index, |place| point(found, place, Kind::Media, &[], picture));
                }
            }
            FieldType::Page => {
                let [pictures, icons] = ids_in(value);
                point(found, place, Kind::Media, &[], pictures);
                point(found, place, Kind::Icon, &[], icons);
            }
            FieldType::Group(fields) => {
                if let Some(values) = value.as_object() {
                    collect(fields, values, place, found);
                }
            }
            FieldType::Repeater { fields, .. } => {
                for (index, row) in rows(value) {
                    place.row(index, |place| collect(fields, row, place, found));
                }
            }
            FieldType::FlexibleContent { layouts, .. } => {
                for (index, row) in rows(value) {
                    let name = row.get(LAYOUT).and_then(Json::as_str);
                    if let Some(layout) = layouts.iter().find(|layout| Some(layout.name.as_str()) == name) {
                        place.field.push(layout.name.clone());
                        place.row(index, |place| collect(&layout.fields, row, place, found));
                        place.field.pop();
                    }
                }
            }
            _ => {}
        });
    }
}

fn point(found: &mut Vec<Pointer>, place: &Place, to: Kind, only: &[String], ids: impl IntoIterator<Item = Id>) {
    found.extend(ids.into_iter().map(|id| Pointer {
        field: place.field.join("."),
        place: place.path.join("."),
        label: place.labels.join(", "),
        to,
        only: only.to_vec(),
        id,
    }));
}

fn rows(value: &Json) -> impl Iterator<Item = (usize, &Map<String, Json>)> {
    let list = value.as_array().map(Vec::as_slice).unwrap_or_default();
    list.iter()
        .enumerate()
        .filter_map(|(index, row)| Some((index, row.as_object()?)))
}

fn id(value: &Json) -> Option<Id> {
    value.as_str()?.trim().parse().ok()
}

struct Check {
    place: Place,
    problems: Vec<Problem>,
    /// How many things were wrong so far, also those that aren't reported.
    wrongs: usize,
    /// How many problems it looks for.
    most: usize,
    /// Whether what is required must be there.
    complete: bool,
    /// Whether it looks for nothing but what is required and isn't there.
    only_missing: bool,
}

impl Check {
    fn new(complete: bool) -> Self {
        Self {
            place: Place::default(),
            problems: Vec::new(),
            wrongs: 0,
            most: MAX_PROBLEMS,
            complete,
            only_missing: false,
        }
    }

    /// A check that ends at the first problem.
    fn for_one() -> Self {
        Self {
            most: 1,
            ..Self::new(false)
        }
    }

    /// Whether it has found all it looks for, so that the rest needn't be read.
    const fn is_full(&self) -> bool {
        self.problems.len() >= self.most
    }

    fn enter<T>(&mut self, field: &Field, then: impl FnOnce(&mut Self) -> T) -> T {
        let mut place = std::mem::take(&mut self.place);
        let result = place.at(field, |place| {
            std::mem::swap(&mut self.place, place);
            let result = then(self);
            std::mem::swap(&mut self.place, place);
            result
        });
        self.place = place;
        result
    }

    fn row<T>(&mut self, index: usize, then: impl FnOnce(&mut Self) -> T) -> T {
        let mut place = std::mem::take(&mut self.place);
        let result = place.row(index, |place| {
            std::mem::swap(&mut self.place, place);
            let result = then(self);
            std::mem::swap(&mut self.place, place);
            result
        });
        self.place = place;
        result
    }

    /// Whether the values that are looked at are the ones of a row.
    fn is_in_row(&self) -> bool {
        let last = self.place.path.last();
        last.is_some_and(|name| name.bytes().all(|byte| byte.is_ascii_digit()))
    }

    fn wrong(&mut self, message: impl Into<String>) {
        self.found(message.into(), false);
    }

    fn found(&mut self, message: String, missing: bool) {
        self.wrongs += 1;
        if self.is_full() || (self.only_missing && !missing) {
            return;
        }
        self.problems.push(Problem {
            field: self.place.path.join("."),
            label: self.place.labels.join(", "),
            message,
        });
    }

    /// `field` has no value. That is wrong if it's required, or something in it is.
    fn absent(&mut self, field: &Field) {
        if !self.complete || self.is_full() {
            return;
        }
        self.enter(field, |check| match &field.ty {
            _ if field.required => check.found("is required".into(), true),
            FieldType::Group(fields) => drop(check.inside(fields, &Map::new(), None, None)),
            _ => {}
        });
    }

    fn has_problem(&self, name: &str) -> bool {
        self.problems.iter().any(|problem| {
            let rest = problem.field.strip_prefix(name);
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        })
    }

    fn unknown(&mut self, name: &str, what: &str, fields: &[Field]) {
        if self.is_full() || self.only_missing {
            self.wrongs += 1;
            return;
        }
        let names: Vec<_> = fields.iter().map(|field| format!("`{}`", field.name)).collect();
        let message = if names.is_empty() {
            format!("is not a field of {what}, which has none")
        } else {
            format!("is not a field of {what}. Its fields are {}", names.join(", "))
        };
        self.place.path.push(name.to_owned());
        self.place.labels.push(name.to_owned());
        self.wrong(message);
        self.place.path.pop();
        self.place.labels.pop();
    }

    /// `value` in the form to store. `None` when it's empty or wrong. What is inside it and is the same as in `was`, the value
    /// from before, is kept as it is, just like the values of the entry itself.
    fn value(&mut self, field: &Field, value: &Json, was: Option<&Json>) -> Option<Json> {
        if value.is_null() {
            return None;
        }
        match &field.ty {
            FieldType::Text { multiline, max_length } => self.text(value, *multiline, *max_length),
            FieldType::RichText => match rich_text::read(value, was) {
                Ok(text) => text,
                Err(wrong) => {
                    self.wrong(wrong);
                    None
                }
            },
            // Only its form. Whether its elements are right is known by those who have the set of the site, and they have
            // looked: what comes here is stored the way they made it.
            FieldType::Page => match Page::from_json(value, &Elements::none()) {
                Ok(page) => (!page.is_empty()).then(|| page.to_json()),
                Err(error) => {
                    self.wrong(format!("isn't right: {error}"));
                    None
                }
            },
            FieldType::Number { min, max, whole } => self.number(value, *min, *max, *whole),
            FieldType::Date { time } => {
                let text = self.string(value)?;
                if text.trim().is_empty() {
                    return None;
                }
                let (stored, example) = if *time {
                    (
                        date::date_time(text),
                        "a date and time with a time zone, such as `2026-12-22T10:00:00Z`",
                    )
                } else {
                    (date::date(text), "a date that exists, such as `2026-12-22`")
                };
                self.or_wrong(stored.map(Json::String), || {
                    format!("must be {example}, not {}", quote(text))
                })
            }
            FieldType::Select { choices, multiple } => {
                let names = || {
                    let names: Vec<_> = choices.iter().map(|choice| quote(&choice.value)).collect();
                    names.join(", ")
                };
                self.one_or_more(value, *multiple, None, |check, value| {
                    let text = check.string(value)?;
                    let known = choices.iter().any(|choice| choice.value == text);
                    check.or_wrong(known.then(|| text.into()), || {
                        format!("must be one of {}, not {}", names(), quote(text))
                    })
                })
            }
            FieldType::TrueFalse => self.or_wrong(value.is_boolean().then(|| value.clone()), || {
                format!("must be true or false, not {}", describe(value))
            }),
            FieldType::Image => self.image(value),
            // The ids alone will do.
            FieldType::Gallery if value.as_array().is_some_and(|list| list.iter().any(Json::is_string)) => {
                let list = value.as_array().into_iter().flatten();
                let list = list.map(|one| {
                    if one.is_string() {
                        json!({ "picture": one })
                    } else {
                        one.clone()
                    }
                });
                self.value(field, &list.collect(), was)
            }
            FieldType::Gallery => self.rows(value, was, (None, None), |check, row, _| {
                let mut picture = row.clone();
                picture.remove(ROW_ID);
                let wrongs = check.wrongs;
                let picture = check.image(&Json::Object(picture));
                if picture.is_none() && check.wrongs == wrongs {
                    check.wrong("needs a `picture`");
                }
                picture?.as_object().cloned()
            }),
            FieldType::File => {
                if is_empty(value) {
                    return None;
                }
                let file = id(value).map(|id| Json::String(id.to_string()));
                self.or_wrong(file, || {
                    format!("must be the id of a file in the media library, not {}", describe(value))
                })
            }
            FieldType::Link => self.link(value),
            FieldType::Color => {
                let text = self.string(value)?;
                if text.trim().is_empty() {
                    return None;
                }
                self.or_wrong(color(text).map(Json::String), || {
                    format!("must be a color such as `#c0392b`, not {}", quote(text))
                })
            }
            FieldType::Relation { multiple, max, .. } => self.one_or_more(value, *multiple, *max, |check, value| {
                let text = check.string(value)?;
                let id = id(value).map(|id| Json::String(id.to_string()));
                check.or_wrong(id, || format!("must be the id of an entry, not {}", quote(text)))
            }),
            FieldType::Group(fields) => {
                let Some(values) = value.as_object() else {
                    self.wrong(format!("must be an object with its fields, not {}", describe(value)));
                    return None;
                };
                let was = was.and_then(Json::as_object);
                let values = self.inside(fields, values, was, None);
                (!values.is_empty()).then_some(Json::Object(values))
            }
            FieldType::Repeater { fields, min, max } => self.rows(value, was, (*min, *max), |check, row, was| {
                Some(check.inside(fields, row, was, None))
            }),
            FieldType::FlexibleContent { layouts, min, max } => {
                self.rows(value, was, (*min, *max), |check, row, was| {
                    let name = row.get(LAYOUT).and_then(Json::as_str);
                    let Some(layout) = layouts.iter().find(|layout| Some(layout.name.as_str()) == name) else {
                        let names: Vec<_> = layouts.iter().map(|layout| quote(&layout.name)).collect();
                        check.wrong(format!("needs a `layout` that is one of {}", names.join(", ")));
                        return None;
                    };
                    Some(check.inside(&layout.fields, row, was, Some(&layout.name)))
                })
            }
            FieldType::Newer(name) => {
                self.wrong(format!(
                    "has the type `{name}`, which this version doesn't know. Upgrade to change it"
                ));
                None
            }
        }
    }

    fn string<'v>(&mut self, value: &'v Json) -> Option<&'v str> {
        let text = value.as_str();
        if text.is_none() {
            self.wrong(format!("must be text, not {}", describe(value)));
        }
        text
    }

    fn or_wrong<T>(&mut self, value: Option<T>, message: impl FnOnce() -> String) -> Option<T> {
        if value.is_none() {
            self.wrong(message());
        }
        value
    }

    fn text(&mut self, value: &Json, multiline: bool, max_length: Option<u64>) -> Option<Json> {
        let text = self.string(value)?;
        let text = if text.contains('\r') {
            text.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            text.to_owned()
        };
        let length = text.chars().count() as u64;
        if text.contains('\0') {
            self.wrong("contains a character that can't be stored (NUL)");
        } else if !multiline && text.contains('\n') {
            self.wrong("must be on one line");
        } else if let Some(max) = max_length.filter(|max| length > *max) {
            self.wrong(format!("holds at most {max} characters, and this has {length}"));
        } else if !text.is_empty() {
            return Some(Json::String(text));
        }
        None
    }

    /// A number, also as text, because that is what a form sends.
    fn number(&mut self, value: &Json, min: Option<f64>, max: Option<f64>, whole: bool) -> Option<Json> {
        let found = match value {
            Json::Number(_) => value.as_f64(),
            Json::String(text) if text.trim().is_empty() => return None,
            Json::String(text) => {
                let read: Option<Json> = serde_json::from_str(text.trim()).ok();
                read.filter(Json::is_number).and_then(|value| value.as_f64())
            }
            _ => None,
        };
        let shown = match value {
            Json::String(text) => quote(text),
            Json::Number(number) => number.to_string(),
            _ => describe(value).to_owned(),
        };
        let found = self.or_wrong(found, || format!("must be a number, not {shown}"))?;
        if found.abs() > MAX_NUMBER {
            self.wrong(format!("must be between -{MAX_NUMBER} and {MAX_NUMBER}, not {shown}"));
            return None;
        }
        let found = self.or_wrong(exact(found), || {
            format!("has more than {MAX_DECIMALS} decimals: {shown}")
        })?;
        if whole && found.fract() != 0.0 {
            self.wrong(format!("must be a whole number, not {shown}"));
        } else if let Some(min) = min.filter(|min| found < *min) {
            self.wrong(format!("must be at least {min}, not {shown}"));
        } else if let Some(max) = max.filter(|max| found > *max) {
            self.wrong(format!("must be at most {max}, not {shown}"));
        } else {
            return Some(number(found));
        }
        None
    }

    /// A link is an object with a `url`, and perhaps a `text` and `new_tab`. The address alone will do.
    fn link(&mut self, value: &Json) -> Option<Json> {
        let empty = Map::new();
        let (url, object) = match value {
            Json::String(url) => (Some(url.as_str()), &empty),
            Json::Object(object) => (object.get("url").and_then(Json::as_str), object),
            _ => (None, &empty),
        };
        if url.is_some_and(|url| url.trim().is_empty()) || object.is_empty() && value.is_object() {
            return None;
        }
        let shape = "must be like {\"url\": \"https://example.com\", \"text\": \"Example\", \"new_tab\": true}";
        let url = self.or_wrong(url, || shape.into())?.trim();
        if !is_address(url) {
            self.wrong(format!(
                "must have an address that starts with `https://`, `http://`, `mailto:`, `tel:`, `/` or `#`, not {}",
                quote(url)
            ));
            return None;
        }
        let mut link = Map::new();
        link.insert("url".into(), url.into());
        for (key, value) in object {
            match (key.as_str(), value) {
                ("url", _) | (_, Json::Null) | ("new_tab", Json::Bool(false)) => {}
                ("text", Json::String(text)) if text.is_empty() => {}
                ("text", Json::String(text)) if !text.contains(['\0', '\n', '\r']) => {
                    link.insert("text".into(), text.clone().into());
                }
                ("new_tab", Json::Bool(true)) => {
                    link.insert("new_tab".into(), true.into());
                }
                _ => {
                    self.wrong(shape);
                    return None;
                }
            }
        }
        Some(Json::Object(link))
    }

    /// A picture, with what is said about it here. The id alone will do.
    fn image(&mut self, value: &Json) -> Option<Json> {
        let empty = Map::new();
        let (picture, object) = match value {
            Json::Object(object) => (object.get("picture").unwrap_or(&Json::Null), object),
            other => (other, &empty),
        };
        if is_empty(picture) {
            return None;
        }
        let picture = self.or_wrong(id(picture), || {
            "must be like {\"picture\": id, \"description\": \"A loaf\", \"decorative\": false}, with the id of a picture".into()
        })?;
        let mut image = Map::new();
        image.insert("picture".into(), picture.to_string().into());
        for (key, value) in object {
            match (key.as_str(), value) {
                ("picture", _) | (_, Json::Null) | ("decorative" | "only_shared", Json::Bool(false)) => {}
                ("description", Json::String(text)) if text.is_empty() => {}
                ("description", Json::String(text)) if text.chars().count() <= MAX_WORDS => {
                    image.insert("description".into(), one_line(text).into());
                }
                ("decorative" | "only_shared", Json::Bool(true)) => drop(image.insert(key.clone(), true.into())),
                ("description", _) => {
                    self.wrong(format!(
                        "needs a `description` that is text of at most {MAX_WORDS} characters"
                    ));
                    return None;
                }
                _ => {
                    self.wrong(
                        "holds `picture`, `description`, and `decorative` and `only_shared`, which are true or false",
                    );
                    return None;
                }
            }
        }
        Some(Json::Object(image))
    }

    fn one_or_more(
        &mut self,
        value: &Json,
        multiple: bool,
        max: Option<u64>,
        one: impl Fn(&mut Self, &Json) -> Option<Json>,
    ) -> Option<Json> {
        if is_empty(value) {
            return None;
        }
        let list = match value {
            Json::Array(list) => list.as_slice(),
            one => std::slice::from_ref(one),
        };
        if !multiple {
            if value.is_array() {
                self.wrong("holds only one, not a list");
                return None;
            }
            return one(self, value);
        }
        let most = max.unwrap_or(MAX_ROWS);
        if list.len() as u64 > most {
            self.wrong(format!("holds at most {most}, and this has {}", list.len()));
            return None;
        }
        let wrongs = self.wrongs;
        let mut values: Vec<Json> = Vec::with_capacity(list.len());
        for value in list {
            if self.is_full() {
                return None;
            }
            if let Some(value) = one(self, value) {
                if values.contains(&value) {
                    self.wrong(format!("has {value} twice"));
                }
                values.push(value);
            }
        }
        (self.wrongs == wrongs).then_some(Json::Array(values))
    }

    fn rows(
        &mut self,
        value: &Json,
        was: Option<&Json>,
        (min, max): (Option<u64>, Option<u64>),
        one: impl Fn(&mut Self, &Map<String, Json>, Option<&Map<String, Json>>) -> Option<Map<String, Json>>,
    ) -> Option<Json> {
        let Some(list) = value.as_array() else {
            self.wrong(format!("must be a list of rows, not {}", describe(value)));
            return None;
        };
        let (count, most) = (list.len() as u64, max.unwrap_or(MAX_ROWS));
        if count > most {
            self.wrong(format!("has {count} rows, and the most is {most}"));
            return None;
        }
        if list.is_empty() {
            return None;
        }
        if let Some(min) = min.filter(|min| self.complete && count < *min) {
            self.found(format!("needs at least {min} rows, and has {count}"), true);
        }
        let before: BTreeMap<&str, &Json> = was
            .and_then(Json::as_array)
            .into_iter()
            .flatten()
            .filter_map(|row| Some((row_id(row)?, row)))
            .collect();
        let mut known = BTreeSet::new();
        let mut rows = Vec::with_capacity(list.len());
        for (index, row) in list.iter().enumerate() {
            if self.is_full() {
                return None;
            }
            let row = self.row(index, |check| match row.as_object() {
                Some(values) => {
                    let own = values.get(ROW_ID);
                    let id = own.and_then(Json::as_str).filter(|id| id.parse::<BlockId>().is_ok());
                    if own.is_some() && !id.is_some_and(|id| known.insert(id.to_owned())) {
                        check
                            .wrong("needs an `_id` of ten lowercase letters and digits that no other row has, or none");
                        return None;
                    }
                    let was = id.and_then(|id| before.get(id));
                    if was == Some(&row) {
                        return check.kept(values, |check| drop(one(check, values, None)));
                    }
                    let mut out = one(check, values, was.and_then(|was| was.as_object()))?;
                    if let Some(id) = id {
                        out.insert(ROW_ID.into(), id.into());
                    }
                    Some(out)
                }
                None => {
                    check.wrong(format!("must be an object with its fields, not {}", describe(row)));
                    None
                }
            });
            rows.extend(row.map(Json::Object));
        }
        Some(Json::Array(rows))
    }

    /// Something that is as it was. It isn't checked again, but what is required in it matters when the entry must be complete.
    fn kept<T: Clone>(&mut self, value: &T, check: impl FnOnce(&mut Self)) -> Option<T> {
        if self.complete {
            let before = std::mem::replace(&mut self.only_missing, true);
            let wrongs = self.wrongs;
            check(self);
            (self.only_missing, self.wrongs) = (before, wrongs);
        }
        Some(value.clone())
    }

    /// The values of a group or row.
    fn inside(
        &mut self,
        fields: &[Field],
        values: &Map<String, Json>,
        was: Option<&Map<String, Json>>,
        layout: Option<&str>,
    ) -> Map<String, Json> {
        let mut out = Map::new();
        let mut broken = BTreeSet::new();
        if let Some(layout) = layout {
            out.insert(LAYOUT.into(), layout.into());
        }
        if values.len() > fields.len() + MAX_EXTRA {
            self.wrong(format!(
                "holds {} values, and has {} fields",
                values.len(),
                fields.len()
            ));
            return out;
        }
        for (name, value) in values {
            if self.is_full() {
                break;
            }
            if (layout.is_some() && name == LAYOUT) || (self.is_in_row() && name == ROW_ID) {
                continue;
            }
            let before = was.and_then(|was| was.get(name));
            if before == Some(value) {
                let field = fields.iter().find(|field| field.name == *name);
                self.kept(value, |check| {
                    if let Some(field) = field {
                        check.enter(field, |check| drop(check.value(field, value, None)));
                    }
                });
                out.insert(name.clone(), value.clone());
                continue;
            }
            match fields.iter().find(|field| field.name == *name) {
                Some(field) => {
                    let wrongs = self.wrongs;
                    if let Some(value) = self.enter(field, |check| check.value(field, value, before)) {
                        out.insert(name.clone(), value);
                    } else if self.wrongs > wrongs {
                        broken.insert(name.as_str());
                    }
                }
                None if value.is_null() => {}
                None => self.unknown(name, "this part", fields),
            }
        }
        for field in fields {
            let name = field.name.as_str();
            if !out.contains_key(name) && !broken.contains(name) && shown(field, fields, &out) {
                self.absent(field);
            }
        }
        out
    }
}

fn is_empty(value: &Json) -> bool {
    match value {
        Json::Null => true,
        Json::String(text) => text.is_empty(),
        Json::Array(list) => list.is_empty(),
        Json::Object(object) => object.is_empty(),
        _ => false,
    }
}

/// A short piece of what someone wrote, for a message.
fn quote(text: &str) -> String {
    const MAX: usize = 60;
    if text.chars().count() > MAX {
        format!("`{}…`", text.chars().take(MAX).collect::<String>())
    } else {
        format!("`{text}`")
    }
}

/// Whether a link may go there. Anything that could run a script is out.
pub(super) fn is_address(url: &str) -> bool {
    let starts = |start: &str| {
        url.get(..start.len())
            .is_some_and(|begins| begins.eq_ignore_ascii_case(start) && url.len() > start.len())
    };
    let safe = url.starts_with('#')
        || (url.starts_with('/') && !url.starts_with("//") && !url.starts_with("/\\"))
        || ["https://", "http://", "mailto:", "tel:"].into_iter().any(starts);
    safe && !url.chars().any(|char| char.is_control() || char.is_whitespace())
}

/// A color as `#rrggbb`, or `#rrggbbaa` when some of it shows through.
pub(super) fn color(text: &str) -> Option<String> {
    let digits = text.trim().strip_prefix('#')?.to_ascii_lowercase();
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let digits = match digits.len() {
        3 | 4 => digits.chars().flat_map(|digit| [digit, digit]).collect(),
        6 | 8 => digits,
        _ => return None,
    };
    Some(format!("#{digits}"))
}

/// How many things in `value` it finds wrong before it stops.
#[cfg(test)]
pub(super) fn how_many_wrong(field: &Field, value: &Json) -> usize {
    let mut check = Check::new(false);
    check.enter(field, |check| check.value(field, value, None));
    check.wrongs
}
