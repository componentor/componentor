//! What an element shows that isn't on the page: a plugin gives it when somebody opens the page (record 0018, Decisions 38
//! and 39). `element.json` says in `given` what it gets, and the template puts it in as every other text.
//!
//! ```json
//! "given": { "total": "text", "items": { "title": "text", "address": "link", "is_new": "true_false" } }
//! ```

use std::collections::BTreeMap;

use serde_json::{Map, Value as Json, json};

use super::{Definition, Elements, LANGUAGES, one_line};
use crate::page::text::check_href;
use crate::page::{Element, ListedEntry, Pictures};
use crate::{Error, Id, Result};

/// The most things in one list.
const MOST: usize = 200;
/// The most characters of one text.
const LONGEST: usize = 2_000;

/// One thing that an element is given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Gift {
    /// Words without marks, on one line.
    Text,
    /// Where a link goes.
    Link,
    TrueFalse,
    /// One of the site's own pictures, by its id. What it shows is said in words beside it.
    Picture,
    /// Any number of the same, each with these. There's no list in a list.
    List(Gifts),
}

pub(crate) type Gifts = BTreeMap<String, Gift>;

/// Read `given` of an `element.json`.
pub(super) fn read(json: &Json) -> std::result::Result<Gifts, String> {
    fn gifts(json: &Json, may_have_lists: bool) -> std::result::Result<Gifts, String> {
        let all = json.as_object().ok_or("`given` isn't an object")?;
        let one = |(name, kind): (&String, &Json)| {
            let is_name = name.starts_with(|first: char| first.is_ascii_lowercase())
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
            let gift = match (kind.as_str(), kind) {
                _ if !is_name => None,
                (Some("text"), _) => Some(Gift::Text),
                (Some("link"), _) => Some(Gift::Link),
                (Some("true_false"), _) => Some(Gift::TrueFalse),
                (Some("picture"), _) => Some(Gift::Picture),
                (None, Json::Object(_)) if may_have_lists => Some(Gift::List(gifts(kind, false)?)),
                _ => None,
            };
            let gift = gift.ok_or_else(|| format!("nobody knows what `{name}` in `given` is"))?;
            Ok((name.clone(), gift))
        };
        all.iter().map(one).collect()
    }
    match json {
        Json::Null => Ok(Gifts::new()),
        json => gifts(json, true),
    }
}

/// What somebody gave, in the form to show. What is missing is empty, and what nobody knows is a mistake.
fn check(gifts: &Gifts, json: &Json) -> std::result::Result<Json, String> {
    let given = json.as_object().ok_or("it isn't an object")?;
    if let Some(other) = given.keys().find(|name| !gifts.contains_key(*name)) {
        return Err(format!("the element takes no `{}`", other.escape_debug()));
    }
    let mut checked = Map::new();
    for (name, gift) in gifts {
        let wrong = |must: &str| format!("`{name}` must be {must}");
        let value = match (gift, given.get(name).unwrap_or(&Json::Null)) {
            (Gift::Text | Gift::Link | Gift::Picture, Json::Null) => "".into(),
            (Gift::Text, Json::Number(number)) => number.to_string().into(),
            (Gift::Text, Json::String(text)) if text.chars().count() <= LONGEST => one_line(text).into(),
            (Gift::Text, _) => return Err(wrong(&format!("a text of at most {LONGEST} characters"))),
            (Gift::Link, Json::String(href)) => {
                if !href.is_empty() {
                    check_href(href).map_err(|error| error.to_string())?;
                }
                href.as_str().into()
            }
            (Gift::Link, _) => return Err(wrong("an address")),
            (Gift::TrueFalse, Json::Null) => false.into(),
            (Gift::TrueFalse, Json::Bool(is_so)) => (*is_so).into(),
            (Gift::TrueFalse, _) => return Err(wrong("true or false")),
            (Gift::Picture, Json::String(id)) if id.is_empty() || id.parse::<Id>().is_ok() => id.as_str().into(),
            (Gift::Picture, _) => return Err(wrong("the id of a picture")),
            (Gift::List(_), Json::Null) => Json::Array(Vec::new()),
            (Gift::List(gifts), Json::Array(list)) if list.len() <= MOST => {
                let list = list.iter().map(|one| check(gifts, one));
                Json::Array(list.collect::<std::result::Result<_, _>>()?)
            }
            (Gift::List(_), _) => return Err(wrong(&format!("a list of at most {MOST}"))),
        };
        checked.insert(name.clone(), value);
    }
    Ok(checked.into())
}

/// The pictures in what [`check`] has checked.
fn pictures(gifts: &Gifts, given: &Json, found: &mut Vec<Id>) {
    for (name, gift) in gifts {
        match (gift, &given[name]) {
            (Gift::Picture, Json::String(id)) => found.extend(id.parse::<Id>().ok()),
            (Gift::List(gifts), Json::Array(list)) => list.iter().for_each(|one| pictures(gifts, one, found)),
            _ => {}
        }
    }
}

/// What an element is shown for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum About {
    /// The page that somebody has opened.
    Page,
    /// The site: it's above or below every page.
    Site,
    /// One of the entries in a list.
    Listed(ListedEntry),
}

/// What plugins have given the elements of a page, by [`Wanted::key`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FromPlugins {
    all: BTreeMap<String, Json>,
    /// What an element of each kind got last. Where somebody builds, it's shown until there's something for its new settings.
    last: BTreeMap<(String, u32), Json>,
    /// Those that nobody gave anything show their example. For the place where somebody builds.
    pub or_examples: bool,
    /// The pictures in all of it, as they are now.
    pub pictures: Pictures,
}

/// On a page where nobody gives anything.
pub(crate) static NOTHING: FromPlugins = FromPlugins {
    all: BTreeMap::new(),
    last: BTreeMap::new(),
    or_examples: false,
    pictures: Pictures::NONE,
};

/// An element that a plugin must give something, before all of it can be shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    /// Two elements with the same are given the same.
    pub key: String,
    pub ty: String,
    pub version: u32,
    /// Its settings, with the values of the entry in their places.
    pub props: Map<String, Json>,
    pub about: About,
    /// Whether it shows its example meanwhile.
    pub is_example: bool,
}

impl Wanted {
    pub(in crate::page) fn new(element: &Element, props: &Map<String, Json>, about: About, is_example: bool) -> Self {
        let mut wanted = Self {
            key: String::new(),
            ty: element.ty.clone(),
            version: element.version,
            props: props.clone(),
            about,
            is_example,
        };
        wanted.key = wanted.to_json().to_string();
        wanted
    }

    /// For a program that asks the site.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let entry = match &self.about {
            About::Page => Json::Null,
            About::Site => "site".into(),
            About::Listed(entry) => entry.id.to_string().into(),
        };
        json!({ "type": self.ty, "version": self.version, "props": self.props, "entry": entry })
    }
}

impl FromPlugins {
    /// Where somebody builds.
    #[must_use]
    pub fn or_examples() -> Self {
        Self {
            or_examples: true,
            ..Self::default()
        }
    }

    /// What is given to those with this key. [`Elements::check_given`] has checked it.
    pub fn put(&mut self, key: String, given: Json) {
        self.all.insert(key, given);
    }

    /// The same, and what others of its kind show until they get something of their own.
    pub fn put_as_last(&mut self, wanted: &Wanted, given: Json) {
        self.last.insert((wanted.ty.clone(), wanted.version), given.clone());
        self.all.insert(wanted.key.clone(), given);
    }

    /// What those with this key are given.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Json> {
        self.all.get(key)
    }

    /// For this element, if it gets anything.
    pub(in crate::page) fn of<'a>(
        &'a self,
        wanted: &Wanted,
        definition: &'a Definition,
        language: usize,
    ) -> Option<&'a Json> {
        let last = || self.last.get(&(wanted.ty.clone(), wanted.version));
        let example = || self.or_examples.then_some(&definition.given_example[language]);
        self.all.get(&wanted.key).or_else(last).or_else(example)
    }
}

impl Definition {
    /// What it shows as an example, when there is something to give.
    pub(super) fn check_example(&self) -> std::result::Result<[Json; LANGUAGES.len()], String> {
        let mut all = [Json::Null, Json::Null];
        if self.given.is_empty() {
            return Ok(all);
        }
        for (checked, example) in all.iter_mut().zip(&self.example) {
            let example = example.get("given").ok_or("its `example` has no `given`")?;
            *checked = check(&self.given, example)?;
        }
        Ok(all)
    }
}

impl Elements {
    /// What somebody gives an element of this type, in the form to show.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] with what is wrong with it.
    pub fn check_given(&self, ty: &str, version: u32, given: &Json) -> Result<Json> {
        let definition = self.get(ty, version).ok_or(Error::NotFound)?;
        check(&definition.given, given).map_err(Error::Invalid)
    }

    /// The pictures in what [`check_given`](Self::check_given) has checked, for whoever shows it.
    #[must_use]
    pub fn pictures_given(&self, ty: &str, version: u32, given: &Json) -> Vec<Id> {
        let mut found = Vec::new();
        if let Some(definition) = self.get(ty, version) {
            pictures(&definition.given, given, &mut found);
        }
        found
    }

    /// What [`Wanted::to_json`] wrote, for the site. `about` says what its entry is.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when a plugin gives such an element nothing, or when its settings can't be these.
    pub fn wanted_from_json(&self, json: &Json, about: About) -> Result<Wanted> {
        let version = json["version"].as_u64().and_then(|version| u32::try_from(version).ok());
        let definition = json["type"].as_str().zip(version);
        let definition = definition.and_then(|(ty, version)| self.get(ty, version));
        let definition = definition
            .filter(|definition| !definition.given.is_empty())
            .ok_or_else(|| Error::Invalid("no plugin gives this anything".into()))?;
        let props = json["props"].as_object().cloned().unwrap_or_default();
        let mut wanted = Wanted {
            key: String::new(),
            ty: definition.name.clone(),
            version: 0,
            props: definition.check(props)?,
            about,
            is_example: false,
        };
        wanted.version = definition.version_with(&wanted.props);
        wanted.key = wanted.to_json().to_string();
        Ok(wanted)
    }

    /// The types of a pack with forms, and the addresses that those go to.
    pub fn forms_in(&self, pack: &str) -> impl Iterator<Item = (&str, Vec<&str>)> {
        let is_of = move |name: &str| name.split_once('/').is_some_and(|(of, _)| of == pack);
        let all = self.definitions().filter(move |one| is_of(&one.name));
        all.map(|one| (one.name.as_str(), one.template.forms()))
            .filter(|(_, forms)| !forms.is_empty())
    }

    /// The types of a pack that somebody must give something, each version by itself.
    pub fn wants_in(&self, pack: &str) -> impl Iterator<Item = (&str, u32, Map<String, Json>)> {
        let is_of = move |name: &str| name.split_once('/').is_some_and(|(of, _)| of == pack);
        let all = self
            .definitions()
            .filter(move |one| is_of(&one.name) && !one.given.is_empty());
        all.map(|one| {
            let props = one.example[0]["props"].as_object().cloned().unwrap_or_default();
            (
                one.name.as_str(),
                one.version,
                one.check(props.clone()).unwrap_or(props),
            )
        })
    }
}
