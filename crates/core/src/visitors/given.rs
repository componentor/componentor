//! What pages show of entries: the values of the one that a page is about, and what is in its lists (record 0005, decisions 24
//! and 25).
//!
//! Only what visitors can see is ever in it, whoever asks. However many entries there are, it takes one question for each list
//! that is another, and then one for all of the addresses, one for the authors, one for the pictures and one for the fields, and
//! only for those that a page shows.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::called::{called_in, end_of};
use super::fields::{Pointed, Saying, Wanted as Points};
use super::{Spot, Visitors, main_picture, published, start_of};
use crate::content::fields::CONTENT;
use crate::content::{Post, fields, media};
use crate::page::{
    ENTRY_ID, ENTRY_TYPE, EntryList, Given, Listed, Order, Page, Pictures, Placed, Value, Values, Which,
};
use crate::ports::Storage;
use crate::query::{Comparison, Cursor, Filter, MAX_LIMIT, Query, Target};
use crate::record::{Kind, Scalar};
use crate::schema::{Field, FieldType, Fields, Location};
use crate::{Error, Id, LanguageTag, Result, Timestamp};

/// How things are written in the language of a page.
pub struct Wording<'a> {
    /// The day of a moment, such as "3 May 2026".
    pub day: &'a (dyn Fn(Timestamp) -> Option<String> + Sync),
    /// The same for one that starts like `2026-05-03`.
    pub date: &'a (dyn Fn(&str) -> Option<String> + Sync),
    /// A number.
    pub number: &'a (dyn Fn(f64) -> String + Sync),
    /// Yes, or no.
    pub yes: &'a (dyn Fn(bool) -> String + Sync),
    /// An address in a link.
    pub link: &'a (dyn Fn(&str) -> String + Sync),
}

impl fmt::Debug for Wording<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Wording")
    }
}

/// What to find for a page.
#[derive(Debug)]
pub struct Wanted<'a> {
    /// The language of the page.
    pub tag: &'a LanguageTag,
    /// The entry that it's about.
    pub about: Option<&'a Post>,
    /// Its address, when that is known.
    pub address: Option<&'a str>,
    /// The page itself, with what is around it.
    pub pages: Vec<&'a Page>,
    /// The lists to fill, when they aren't those of the pages.
    pub lists: Option<Vec<EntryList>>,
    /// Whether every value is wanted, for somebody who can choose another one.
    pub all: bool,
    /// Where a list goes on, from [`Listed::older`].
    pub after: Option<&'a str>,
    /// The address that a list goes on at, as it's written in a link.
    pub here: &'a str,
    /// How things are written.
    pub wording: Wording<'a>,
}

/// What there is to know about the entries together.
struct Known {
    names: BTreeSet<String>,
    all: bool,
    authors: BTreeMap<Id, String>,
    fields: BTreeMap<String, Fields>,
    pointed: Pointed,
}

impl Known {
    fn wants(&self, name: &str) -> bool {
        self.all || self.names.contains(name)
    }

    fn wants_fields(&self) -> bool {
        self.all || self.names.iter().any(|name| name.starts_with("field."))
    }

    /// Whether anything of this field is shown: all of it, or something in it.
    fn wants_field(&self, field: &str) -> bool {
        let of_field = |name: &String| {
            let rest = name.strip_prefix("field.").and_then(|name| name.strip_prefix(field));
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        };
        self.all || self.names.iter().any(of_field)
    }

    /// The fields of an entry that are shown, each with the others of its type.
    fn shown_of(&self, ty: &str) -> impl Iterator<Item = (&Field, &[Field])> {
        let fields = self
            .fields
            .get(ty)
            .map(|fields| fields.0.as_slice())
            .unwrap_or_default();
        let shown = fields.iter().filter(|field| self.wants_field(&field.name));
        shown.map(move |field| (field, fields))
    }
}

impl<S: Storage> Visitors<'_, S> {
    /// What `wanted` asks for, and the pictures in it. The content and the languages of the entry aren't in it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] when a list can't go on where somebody wants, and an error when storage fails.
    pub async fn given(&self, wanted: &Wanted<'_>) -> Result<(Given, Pictures)> {
        let lists = match &wanted.lists {
            Some(lists) => lists.clone(),
            None => {
                let mut lists = Vec::new();
                for list in wanted.pages.iter().flat_map(|page| page.lists()) {
                    if !lists.contains(&list) {
                        lists.push(list);
                    }
                }
                lists
            }
        };
        let mut known = Known {
            names: wanted
                .pages
                .iter()
                .flat_map(|page| page.values())
                .map(str::to_owned)
                .collect(),
            all: wanted.all,
            authors: BTreeMap::new(),
            fields: BTreeMap::new(),
            pointed: Pointed::default(),
        };
        if lists.is_empty() && (wanted.about.is_none() || (!known.all && known.names.is_empty())) {
            return Ok((Given::default(), Pictures::default()));
        }
        if known.wants_fields() || lists.iter().any(|list| list.field.is_some()) {
            let of_lists = lists.iter().map(|list| list.ty.as_str());
            let types: BTreeSet<&str> = of_lists
                .chain(wanted.about.map(|post| post.post_type.as_str()))
                .collect();
            let at: Vec<_> = types.iter().map(|ty| Location::PostType((*ty).to_owned())).collect();
            let fields = fields::of_each(self.storage, &at).await?;
            known.fields = types.into_iter().map(str::to_owned).zip(fields).collect();
        }
        let mut found = Vec::new();
        for list in lists {
            let (posts, older) = self.listed(&list, wanted, &known).await?;
            found.push((list, posts, older));
        }
        let everyone = || found.iter().flat_map(|(_, posts, _)| posts).chain(wanted.about);
        if known.wants("entry.author") {
            let ids: BTreeSet<Id> = everyone().filter_map(|post| post.author_id).collect();
            known.authors = self.names_of(ids).await?;
        }
        if known.wants_fields() {
            let mut points = Points::default();
            for post in everyone() {
                for (field, _) in known.shown_of(&post.post_type) {
                    if let Some(value) = post.fields.get(&field.name) {
                        points.take(field, value);
                    }
                }
            }
            known.pointed = self.pointed(points, &wanted.wording).await?;
        }
        let spots = found.iter().flat_map(|(_, posts, _)| posts).map(Spot::from).collect();
        let mut addresses = self.addresses(spots).await?.into_iter();
        let mut given = Given {
            entry: wanted
                .about
                .map(|post| self.values_of(post, wanted.address, wanted, &known)),
            ..Given::default()
        };
        for (list, posts, older) in &found {
            let after = wanted.after.filter(|_| list.has_more);
            let entries = posts.iter().zip(addresses.by_ref());
            // Those that are only shown here have no address, and are there without a link.
            let is_inside = self.types.iter().any(|ty| ty.name == list.ty && ty.only_inside);
            let listed = Listed {
                entries: entries
                    .filter(|(_, address)| is_inside || address.is_some())
                    .map(|(post, address)| self.values_of(post, address.as_deref(), wanted, &known))
                    .collect(),
                newest: after.map(|_| wanted.here.to_owned()),
                older: older.as_ref().map(|older| format!("{}?older={older}", wanted.here)),
            };
            given.lists.insert(list.key(), listed);
        }
        let entries = given.lists.values().flat_map(|listed| &listed.entries);
        let ids: Vec<Id> = entries.chain(&given.entry).flat_map(Values::pictures).collect();
        let pictures = if ids.is_empty() {
            Pictures::default()
        } else {
            media::with_ids(self.storage, ids).await?
        };
        Ok((given, pictures))
    }

    /// The entries of one list, and where the older ones begin.
    async fn listed(
        &self,
        list: &EntryList,
        wanted: &Wanted<'_>,
        known: &Known,
    ) -> Result<(Vec<Post>, Option<String>)> {
        let nothing = Ok((Vec::new(), None));
        if !self.types.iter().any(|ty| ty.name == list.ty && !ty.hidden) || self.front(wanted.tag).is_none() {
            return nothing;
        }
        let mut query = published(&list.ty, wanted.tag).limit(list.number.min(MAX_LIMIT));
        if let Some(about) = wanted.about {
            // Nobody has to be told about the page that they are on.
            query = query.filter(Filter::Compare {
                target: Target::Column("id".into()),
                comparison: Comparison::Ne,
                value: Scalar::Id(about.id),
            });
        }
        match list.which {
            Which::All => {}
            Which::SameAuthor => match wanted.about.and_then(|post| post.author_id) {
                Some(author) => query = query.column_eq("author_id", Scalar::Id(author)),
                None => return nothing,
            },
            Which::Under => match wanted.about {
                Some(about) => query = query.column_eq("parent_id", Scalar::Id(about.id)),
                None => return nothing,
            },
        }
        if let Some((name, is)) = &list.field {
            let field = known.fields.get(&list.ty).and_then(|fields| fields.get(name));
            let Some(value) = field.and_then(|field| scalar(field, is)) else {
                return nothing;
            };
            query = query.field_eq(name, value);
        }
        query = match list.order {
            Order::Newest | Order::Oldest => query
                .filter(Filter::IsNotNull(Target::Column("published_at".into())))
                .order_by("published_at", list.order == Order::Newest),
            Order::Name => query.order_by("title", false),
            Order::Own => query.order_by("menu_order", false),
        };
        if let Some(after) = wanted.after.filter(|_| list.has_more) {
            query = query.after(place(after)?);
        }
        let page = self.storage.query(&query).await?;
        let posts: Vec<Post> = page.records.iter().map(Post::from_record).collect::<Result<_>>()?;
        let last = posts.last().filter(|_| list.has_more && page.next.is_some());
        let older = last.and_then(|post| Some(format!("{}.{}", post.published_at?.unix_millis(), post.id)));
        Ok((posts, older))
    }

    /// What people are called. An address of an email is nobody's name.
    pub(super) async fn names_of(&self, ids: BTreeSet<Id>) -> Result<BTreeMap<Id, String>> {
        let ids: Vec<Scalar> = ids.into_iter().map(Scalar::Id).collect();
        let mut names = BTreeMap::new();
        for some in ids.chunks(MAX_LIMIT as usize) {
            let query = Query::new(Kind::User)
                .filter(Filter::In {
                    target: Target::Column("id".into()),
                    values: some.to_vec(),
                })
                .limit(MAX_LIMIT);
            for row in self.storage.rows(&query, &["display_name"]).await? {
                let name = row.text("display_name").unwrap_or_default().trim();
                if !name.is_empty() && !name.contains('@') {
                    names.insert(row.id, name.to_owned());
                }
            }
        }
        Ok(names)
    }

    fn values_of(&self, post: &Post, address: Option<&str>, wanted: &Wanted<'_>, known: &Known) -> Values {
        let mut values = BTreeMap::new();
        let mut put = |name: &str, value: Option<Value>| {
            if let Some(value) = value {
                values.insert(name.to_owned(), value);
            }
        };
        put(ENTRY_ID, Some(Value::Text(post.id.to_string())));
        put(ENTRY_TYPE, Some(Value::Text(post.post_type.clone())));
        // In a list something has to say what it is. On its own page, a template only shows a title that is there.
        let is_listed = wanted.about.is_none_or(|about| about.id != post.id);
        let end = || address.filter(|_| is_listed).map(end_of);
        let name = called_in(post, &self.elements).or_else(end);
        put("entry.title", Some(Value::Text(name.unwrap_or_default())));
        put(
            "entry.link",
            address.map(|address| Value::Link((wanted.wording.link)(address))),
        );
        let day = post.published_at.and_then(wanted.wording.day);
        put("entry.date", day.map(Value::Text));
        let author = post.author_id.and_then(|author| known.authors.get(&author));
        put("entry.author", author.cloned().map(Value::Text));
        if known.wants("entry.start") {
            let page = post.fields.get(CONTENT);
            let page = page.and_then(|page| Page::from_json(page, &self.elements).ok());
            let start = page.map(|page| start_of(&sentences(&page), 160));
            put("entry.start", start.map(Value::Text));
        }
        if known.wants("entry.picture") {
            put("entry.picture", main_picture(&post.fields).map(picture));
        }
        if known.wants_fields() {
            let saying = Saying {
                wording: &wanted.wording,
                pointed: &known.pointed,
                sent_on: &|link| self.sent_on(link),
            };
            for (field, beside) in known.shown_of(&post.post_type) {
                saying.put(field, (beside, &post.fields), "field.", &mut values);
            }
        }
        Values(values)
    }
}

/// Where a list goes on.
pub(super) fn place(after: &str) -> Result<Cursor> {
    let place = after.split_once('.').and_then(|(millis, id)| {
        let at = Timestamp::from_unix_millis(millis.parse().ok()?);
        Some(Cursor(vec![Scalar::Timestamp(at), Scalar::Id(id.parse::<Id>().ok()?)]))
    });
    place.ok_or(Error::NotFound)
}

/// Whether a list can go on at `after`.
#[must_use]
pub fn is_place(after: &str) -> bool {
    place(after).is_ok()
}

pub(super) fn picture(placed: Placed<'_>) -> Value {
    Value::Picture(placed.id, placed.description.to_owned())
}

/// What somebody has written as the value of a field, as it's stored. `None` when no entry can have that.
fn scalar(field: &Field, is: &str) -> Option<Scalar> {
    Some(match &field.ty {
        FieldType::Text { .. } | FieldType::Date { .. } | FieldType::Color => Scalar::Text(is.to_owned()),
        FieldType::Select {
            choices,
            multiple: false,
        } => {
            // By what people see, or by what it's called.
            let choice = choices
                .iter()
                .find(|choice| choice.value == is || choice.label.eq_ignore_ascii_case(is))?;
            Scalar::Text(choice.value.clone())
        }
        FieldType::Number { .. } => {
            // Databases don't agree about when two numbers with decimals are the same.
            Scalar::Int(is.parse().ok()?)
        }
        FieldType::TrueFalse => Scalar::Bool(["true", "yes", "ja", "1"].contains(&is.to_lowercase().as_str())),
        _ => return None,
    })
}

/// What a page says in sentences. A heading in the middle of them reads as a mistake, so it counts only on a page that has
/// nothing else.
fn sentences(page: &Page) -> String {
    let texts = page.elements().filter(|element| element.ty() == "core/paragraph");
    let texts: Vec<&str> = texts
        .filter_map(|element| element.props().get("text")?.as_str())
        .collect();
    let sentences = texts.join(" ");
    if sentences.trim().is_empty() {
        page.to_plain_text()
    } else {
        sentences
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::Elements;

    #[test]
    fn the_beginning_of_a_text_has_sentences_and_no_headings() {
        let page = |root: serde_json::Value| {
            Page::from_json(&serde_json::json!({ "format": 1, "root": root }), &Elements::built_in()).unwrap()
        };
        let part = |id: &str, ty: &str, text: &str| serde_json::json!({ "id": id, "type": ty, "version": 1, "props": { "text": text, "level": 2 } });
        let heading = part("aaaaaaaaaa", "core/heading", "In it");
        let both = serde_json::json!([heading, { "id": "bbbbbbbbbb", "type": "core/paragraph", "version": 1, "props": { "text": "Rye." } }]);
        assert_eq!(sentences(&page(both)), "Rye.");
        assert_eq!(sentences(&page(serde_json::json!([heading]))).trim(), "In it");
    }
}
