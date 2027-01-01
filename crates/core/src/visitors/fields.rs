//! What is in the fields of an entry, as pages show it. [`Offer`](crate::page::Offer) has the names.
//!
//! Only what visitors can see is in it: what a field points at has to be published, and a field that its form doesn't show for
//! this entry isn't shown here either.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value as Json};

use super::called::{called_in, end_of};
use super::{Spot, Visitors, Wording, main_picture};
use crate::content::{Post, PostStatus};
use crate::page::{Offer, Page, Placed, Shows, Value, Values};
use crate::ports::Storage;
use crate::query::{Filter, MAX_LIMIT, Query, Target};
use crate::record::{Kind, Scalar};
use crate::schema::{Field, FieldType, LAYOUT, Target as To, is_asked, rich_text};
use crate::{Id, Result};

/// What fields point at, by their ids.
#[derive(Debug, Default)]
pub(super) struct Wanted {
    posts: BTreeSet<Id>,
    terms: BTreeSet<Id>,
    users: BTreeSet<Id>,
}

/// The same with what they're called, where they are and what they look like.
#[derive(Debug, Default)]
pub(super) struct Pointed(BTreeMap<Id, One>);

#[derive(Debug)]
struct One {
    title: String,
    link: Option<String>,
    picture: Option<Value>,
}

fn ids(value: &Json) -> impl Iterator<Item = Id> {
    let all = value
        .as_array()
        .map_or_else(|| std::slice::from_ref(value), Vec::as_slice);
    all.iter().filter_map(|id| id.as_str()?.parse().ok())
}

/// The rows of a list.
fn rows(value: &Json) -> impl Iterator<Item = &Map<String, Json>> {
    value.as_array().into_iter().flatten().filter_map(Json::as_object)
}

/// The fields of a row in a mixed list, and what its kind is called.
fn kind_of<'a>(ty: &'a FieldType, row: &Map<String, Json>) -> Option<(&'a str, &'a str, &'a [Field])> {
    let FieldType::FlexibleContent { layouts, .. } = ty else {
        return None;
    };
    let name = row.get(LAYOUT)?.as_str()?;
    let layout = layouts.iter().find(|layout| layout.name == name)?;
    Some((&layout.name, &layout.label, &layout.fields))
}

impl Wanted {
    /// Take what one field points at, also inside it.
    pub fn take(&mut self, field: &Field, value: &Json) {
        match &field.ty {
            FieldType::Relation { to, .. } => match to {
                To::Posts => self.posts.extend(ids(value)),
                To::Terms => self.terms.extend(ids(value)),
                To::Users => self.users.extend(ids(value)),
            },
            FieldType::Group(fields) => {
                if let Some(values) = value.as_object() {
                    self.take_all(fields, values);
                }
            }
            FieldType::Repeater { fields, .. } => rows(value).for_each(|row| self.take_all(fields, row)),
            ty @ FieldType::FlexibleContent { .. } => {
                for row in rows(value) {
                    if let Some((.., fields)) = kind_of(ty, row) {
                        self.take_all(fields, row);
                    }
                }
            }
            _ => {}
        }
    }

    fn take_all(&mut self, fields: &[Field], values: &Map<String, Json>) {
        for field in fields {
            if let Some(value) = values.get(&field.name) {
                self.take(field, value);
            }
        }
    }
}

fn with_ids(kind: Kind, ids: &[Id]) -> Query {
    Query::new(kind)
        .filter(Filter::In {
            target: Target::Column("id".into()),
            values: ids.iter().copied().map(Scalar::Id).collect(),
        })
        .limit(MAX_LIMIT)
}

impl<S: Storage> Visitors<'_, S> {
    /// What visitors may know of these. It takes one question for each kind that there is any of, and one for the addresses.
    pub(super) async fn pointed(&self, wanted: Wanted, wording: &Wording<'_>) -> Result<Pointed> {
        let mut found = BTreeMap::new();
        let posts: Vec<Id> = wanted.posts.into_iter().collect();
        for some in posts.chunks(MAX_LIMIT as usize) {
            let query =
                with_ids(Kind::Post, some).column_eq("status", Scalar::Text(PostStatus::Publish.as_str().into()));
            let records = self.storage.query(&query).await?.records;
            let posts = records.iter().map(Post::from_record).collect::<Result<Vec<_>>>()?;
            // A template isn't for visitors, and neither is a type or a language that isn't there yet.
            let is_seen = |post: &Post| {
                self.types.iter().any(|ty| ty.name == post.post_type && !ty.hidden)
                    && self.front(&post.language).is_some()
            };
            let posts: Vec<_> = posts.into_iter().filter(is_seen).collect();
            let addresses = self.addresses(posts.iter().map(Spot::from).collect()).await?;
            for (post, address) in posts.into_iter().zip(addresses) {
                let picture = main_picture(&post.fields).map(super::given::picture);
                let link = address.as_deref().map(wording.link);
                let name = called_in(&post, &self.elements).or_else(|| address.as_deref().map(end_of));
                let title = name.unwrap_or_default();
                found.insert(post.id, One { title, link, picture });
            }
        }
        let named = |title: String| One {
            title,
            link: None,
            picture: None,
        };
        let terms: Vec<Id> = wanted.terms.into_iter().collect();
        for some in terms.chunks(MAX_LIMIT as usize) {
            for row in self.storage.rows(&with_ids(Kind::Term, some), &["name"]).await? {
                found.insert(row.id, named(row.text("name").unwrap_or_default().to_owned()));
            }
        }
        if !wanted.users.is_empty() {
            let users = self.names_of(wanted.users).await?;
            found.extend(users.into_iter().map(|(id, name)| (id, named(name))));
        }
        Ok(Pointed(found))
    }
}

/// How the values of fields are said.
pub(super) struct Saying<'a> {
    pub wording: &'a Wording<'a>,
    pub pointed: &'a Pointed,
    /// Where links lead that somebody wrote before a page moved.
    pub sent_on: &'a dyn Fn(&str) -> Option<String>,
}

impl Saying<'_> {
    /// Put what there is of one field in `into`, under names that begin with `before`. `beside` are the fields next to it, with
    /// their `values`.
    pub fn put(
        &self,
        field: &Field,
        (beside, values): (&[Field], &Map<String, Json>),
        before: &str,
        into: &mut BTreeMap<String, Value>,
    ) {
        let Some(value) = values.get(&field.name) else {
            // Nobody has touched it yet, which for a yes or no is a no.
            if field.ty == FieldType::TrueFalse && is_asked(field, beside, values) {
                into.insert(
                    format!("{before}{}", field.name),
                    Value::Text((self.wording.yes)(false)),
                );
            }
            return;
        };
        if !is_asked(field, beside, values) {
            return;
        }
        let name = format!("{before}{}", field.name);
        let mut put = |part: &str, value: Option<Value>| {
            if let Some(value) = value {
                let dot = if part.is_empty() { "" } else { "." };
                into.insert(format!("{name}{dot}{part}"), value);
            }
        };
        let words = |text: Option<String>| text.map(Value::Text);
        match &field.ty {
            FieldType::Text { .. } | FieldType::Color => put("", words(value.as_str().map(str::to_owned))),
            FieldType::Number { .. } => put("", words(value.as_f64().map(self.wording.number))),
            FieldType::Date { .. } => put("", words(value.as_str().and_then(self.wording.date))),
            FieldType::Select { choices, .. } => {
                let label = |value: &Json| {
                    let value = value.as_str()?;
                    let choice = choices.iter().find(|choice| choice.value == value);
                    Some(choice.map_or(value, |choice| choice.label.as_str()).to_owned())
                };
                let all = value
                    .as_array()
                    .map_or_else(|| std::slice::from_ref(value), Vec::as_slice);
                let all: Vec<_> = all.iter().filter_map(label).collect();
                put("", words((!all.is_empty()).then(|| all.join(", "))));
            }
            FieldType::TrueFalse => {
                let is_so = value == &Json::Bool(true);
                put("", words(Some((self.wording.yes)(is_so))));
                put("label", words(is_so.then(|| field.label.clone())));
            }
            FieldType::Link => {
                let url = value.get("url").and_then(Json::as_str);
                let url = url.map(|url| (self.sent_on)(url).unwrap_or_else(|| url.to_owned()));
                put("", url.map(Value::Link));
                put(
                    "text",
                    words(value.get("text").and_then(Json::as_str).map(str::to_owned)),
                );
            }
            FieldType::Image => put("", value.as_object().and_then(Placed::read).map(super::given::picture)),
            FieldType::File => {
                let file = value.as_str().and_then(|id| id.parse().ok());
                put("", file.map(|id| Value::Picture(id, String::new())));
            }
            FieldType::RichText => put("", rich_text::page(value).map(|page| self.formatted(page))),
            FieldType::Gallery => {
                let pictures = rows(value).filter_map(Placed::read);
                let row = |placed| Values([("row.picture".to_owned(), super::given::picture(placed))].into());
                put("", Some(Value::Rows(pictures.map(row).collect())));
            }
            FieldType::Relation { multiple: false, .. } => {
                if let Some(one) = ids(value).next().and_then(|id| self.pointed.0.get(&id)) {
                    put("", words(Some(one.title.clone())));
                    put("link", one.link.clone().map(Value::Link));
                    put("picture", one.picture.clone());
                }
            }
            FieldType::Relation { .. } => {
                let all = ids(value).filter_map(|id| self.pointed.0.get(&id));
                let row = |one: &One| {
                    let parts = [
                        ("row.title", Some(Value::Text(one.title.clone()))),
                        ("row.link", one.link.clone().map(Value::Link)),
                        ("row.picture", one.picture.clone()),
                    ];
                    let there = parts
                        .into_iter()
                        .filter_map(|(name, value)| Some((name.to_owned(), value?)));
                    Values(there.collect())
                };
                put("", Some(Value::Rows(all.map(row).collect())));
            }
            FieldType::Group(fields) => {
                if let Some(values) = value.as_object() {
                    self.put_all(fields, values, &format!("{name}."), into);
                    if fields.iter().any(|field| is_there(field, &name, into)) {
                        into.insert(name, Value::Text(field.label.clone()));
                    }
                }
            }
            FieldType::Repeater { fields, .. } => {
                let row = |values| {
                    let mut row = BTreeMap::new();
                    self.put_all(fields, values, "row.", &mut row);
                    Values(row)
                };
                put("", Some(Value::Rows(rows(value).map(row).collect())));
            }
            ty @ FieldType::FlexibleContent { .. } => {
                let row = |values: &Map<String, Json>| {
                    let (layout, label, fields) = kind_of(ty, values)?;
                    let mut row = BTreeMap::from([("row.kind".to_owned(), Value::Text(label.to_owned()))]);
                    self.put_all(fields, values, &format!("row.{layout}."), &mut row);
                    Some(Values(row))
                };
                put("", Some(Value::Rows(rows(value).filter_map(row).collect())));
            }
            FieldType::Page | FieldType::Newer(_) => {}
        }
    }

    fn put_all(&self, fields: &[Field], values: &Map<String, Json>, before: &str, into: &mut BTreeMap<String, Value>) {
        for field in fields {
            self.put(field, (fields, values), before, into);
        }
    }

    fn formatted(&self, mut page: Page) -> Value {
        page.send_links_on(self.sent_on);
        Value::Formatted(page)
    }
}

/// Whether `found` has something to show of a field in the group with this name. A no isn't anything to show, and neither is an
/// empty list.
fn is_there(field: &Field, group: &str, found: &BTreeMap<String, Value>) -> bool {
    let name = format!("{group}.{}", field.name);
    let name = match field.ty {
        FieldType::TrueFalse => format!("{name}.label"),
        _ => name,
    };
    found.get(&name).is_some_and(|value| match value {
        Value::Text(text) => !text.trim().is_empty(),
        Value::Rows(rows) => !rows.is_empty(),
        _ => true,
    })
}

/// Something made up in each of these, for whoever makes a design before anybody has written an entry: a text says the name of
/// its field, and a list has two rows.
#[must_use]
pub fn made_up(offers: &[Offer], text: &str) -> Values {
    let one = |offer: &Offer| {
        let says = |words: &str| Value::Text(words.to_owned());
        let value = match &offer.shows {
            Shows::Text { is_long: true } => says(text),
            Shows::Text { .. } if offer.label.is_empty() => says("…"),
            Shows::Text { .. } | Shows::Color => says(&offer.label),
            Shows::Link => Value::Link("#".into()),
            Shows::Picture => return None,
            Shows::Formatted => Value::Formatted(rich_text::page(&rich_text::read(&text.into(), None).ok()??)?),
            Shows::Rows(row) => Value::Rows(vec![made_up(row, text); 2]),
        };
        Some((offer.name.clone(), value))
    };
    Values(offers.iter().filter_map(one).collect())
}
