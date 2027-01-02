//! The page format: a page is a tree of elements, stored as JSON (record 0005, decisions 5 to 9, and record
//! 0006, decision 7).
//!
//! ```json
//! {"format": 1, "root": [
//!   {"id": "p8d4w6n2ct", "type": "core/heading", "version": 1, "props": {"level": 2, "text": "Our bread"}},
//!   {"id": "k3v9x2m7qa", "type": "core/list", "version": 1, "props": {"ordered": false}, "slots": {"default": [
//!     {"id": "a1b2c3d4e5", "type": "core/list-item", "version": 1,
//!      "props": {"text": "Rye", "marks": [{"type": "bold", "from": 0, "to": 3}]}}]}}]}
//! ```
//!
//! - A [`Page`] is always valid: [`Page::from_json`] is the only way in from outside, and it refuses what is
//!   wrong instead of repairing it.
//! - Every element has an [id](BlockId) that never changes, so an edit, a translation and an undo all find it.
//! - A page is read with a set of [`Elements`], and keeps it: what is done with it, from the checks to the HTML, is done
//!   with the same set, whatever happens to the site meanwhile.
//! - An element that isn't in the set keeps all its data. Visitors see what is inside it.
//! - Its `style` says how it looks, what people call it (`called`) and which of the site's [`NamedStyles`] it follows
//!   (`named`).
//! - [`Edit`]s change a page, [`differences`](Page::differences) compares two, and [`Page::revert`] takes one
//!   change back without touching others.
//!
//! Nothing here reads or writes storage.

mod advice;
mod back;
mod behind;
#[cfg(test)]
mod building;
mod compare;
mod counted;
#[cfg(test)]
mod depth_review;
mod details;
mod edit;
mod effort;
mod element;
mod extra;
mod fields;
mod flat;
mod folding;
mod gathered;
mod linked;
mod list;
#[cfg(test)]
mod looks_tests;
mod map;
mod markup;
mod mistakes;
mod motion;
mod own_icons;
mod patch;
mod picture;
mod reminder;
mod render;
mod revert;
#[cfg(test)]
mod review;
mod room;
mod sections;
mod sent_on;
mod site;
mod size;
mod style;
#[cfg(test)]
mod tests;
mod text;
mod together;
mod trace;
mod turning;
mod value;
#[cfg(test)]
mod written;

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::str::FromStr;

use serde_json::{Map, Value as Json, json};

pub use advice::Advice;
pub(crate) use back::Arrangement;
pub(crate) use compare::ById;
pub use compare::{Difference, What, Word, words};
pub use edit::{At, Edit, Edited};
pub(crate) use edit::{numbered, read_list};
pub use effort::Effort;
pub(crate) use effort::turn;
pub(crate) use element::one_line;
pub(crate) use element::words;
pub use element::{About, Elements, Folder, FromPlugins, LANGUAGES, MAX_WORDS, Pack, Wanted, style_schemas};
pub use fields::{Offer, Shows, design_for, design_of_all, design_of_one};
pub(crate) use gathered::Gathered;
pub use list::{EntryList, Listed, Order, Which};
pub use markup::Lines;
pub use mistakes::mistake_in;
pub use motion::between_pages;
pub use own_icons::Icons;
pub use patch::Patch;
pub use picture::{Fetch, Look, Pictures, Placed, picture_html};
pub(crate) use picture::{any_look, ids_in};
pub use reminder::{Lacks, Reminder};
pub use render::{OutlineItem, Rendered, Together};
pub use sections::{ready_parts, ready_sections};
pub use site::{Site, SiteLink};
pub(crate) use style::tokens_for;
pub use style::{NamedStyle, NamedStyles, Screens};
pub(crate) use text::check_href;
pub use text::is_link;
pub use text::{MAX_CHARS, MAX_MARKS, Mark, MarkKind, Text};
pub(crate) use together::together;
pub use trace::LinkChange;
pub(crate) use trace::Trace;
pub use value::names as value_names;
pub use value::{Content, Given, ListedEntry, Value, Values};
pub(crate) use value::{ENTRY_ID, ENTRY_TYPE};

use element::{Definition, Known};

use crate::design::Design;
use crate::ports::Rng;
use crate::schema::describe;
use crate::{Error, Result};

/// The version of the page format that this program writes.
pub const FORMAT: u64 = 1;
/// The most elements on a page.
pub const MAX_ELEMENTS: usize = 2_000;
/// The most levels of elements inside each other.
pub const MAX_DEPTH: usize = 20;
/// The most bytes a page takes, as JSON.
pub const MAX_BYTES: usize = 2 * 1024 * 1024;
/// What an element says that can't be without a picture, and that has only the one of the entry. So a version from before
/// values can still read the page.
const NO_PICTURE: &str = "00000000-0000-0000-0000-000000000000";
/// The most characters in the type of an element and the name of a slot.
const MAX_NAME: usize = 64;

/// The id of an element: ten lowercase letters and digits, unique on its page.
#[derive(Clone, Copy, Eq)]
pub struct BlockId([u8; 10]);

impl PartialEq for BlockId {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl PartialOrd for BlockId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for BlockId {
    fn cmp(&self, other: &Self) -> Ordering {
        counted::compare(&self.0, &other.0)
    }
}

impl BlockId {
    const LETTERS: &'static [u8; 36] = b"abcdefghijklmnopqrstuvwxyz0123456789";

    /// A new id.
    ///
    /// # Errors
    ///
    /// Returns an error when the random source fails.
    pub fn generate(rng: &impl Rng) -> Result<Self> {
        let mut bytes = [0_u8; 10];
        rng.fill_bytes(&mut bytes)?;
        for (index, byte) in bytes.iter_mut().enumerate() {
            // It starts with a letter, so that it can be a name in HTML and CSS.
            let choices = if index == 0 { 26 } else { 36 };
            *byte = Self::LETTERS[usize::from(*byte) % choices];
        }
        Ok(Self(bytes))
    }

    /// The id of a copy of `inside`, which is in something whose copy has this id. The same two always give the same
    /// one, on the server and in a browser, unless it's `taken`.
    pub(crate) fn for_copy_of(self, inside: Self, taken: &BTreeSet<Self>) -> Self {
        Self::out_of(self.0.iter().chain(&inside.0), taken)
    }

    /// The id of something that is known by its `place`, always the same one unless it's `taken`.
    pub(crate) fn for_place(place: &str, taken: &BTreeSet<Self>) -> Self {
        Self::out_of(place.as_bytes(), taken)
    }

    fn out_of<'a>(bytes: impl IntoIterator<Item = &'a u8>, taken: &BTreeSet<Self>) -> Self {
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        for byte in bytes {
            hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
        loop {
            let mut rest = hash;
            let mut bytes = [0_u8; 10];
            for (index, byte) in bytes.iter_mut().enumerate() {
                let choices = if index == 0 { 26 } else { 36 };
                *byte = Self::LETTERS[usize::try_from(rest % choices).unwrap_or_default()];
                rest /= choices;
            }
            if !taken.contains(&Self(bytes)) {
                return Self(bytes);
            }
            hash = hash.wrapping_add(1);
        }
    }

    /// The id as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).unwrap_or_default()
    }
}

impl fmt::Display for BlockId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Debug for BlockId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BlockId({self})")
    }
}

impl FromStr for BlockId {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        match <[u8; 10]>::try_from(text.as_bytes()) {
            Ok(bytes) if bytes.iter().all(|byte| Self::LETTERS.contains(byte)) => Ok(Self(bytes)),
            _ => Err(Error::Invalid(format!(
                "{:?} can't be the id of an element: it's ten lowercase letters and digits",
                text.chars().take(40).collect::<String>()
            ))),
        }
    }
}

/// One element of a page, with the elements inside it.
#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    id: BlockId,
    ty: String,
    version: u32,
    /// What it is, from the set of the page.
    known: Known,
    props: Map<String, Json>,
    /// What someone chose about its look. See [`style`].
    style: Map<String, Json>,
    /// Only slots with something in them.
    slots: BTreeMap<String, Vec<Element>>,
}

impl Element {
    /// One element as somebody has seen it, wherever it was and whatever is in it.
    pub(crate) fn alone(json: &Json, elements: &Elements) -> Result<Self> {
        let mut reading = Reading {
            elements,
            seen: BTreeSet::new(),
            is_alone: true,
        };
        let mut element = reading.element(json, None, 1)?;
        element.slots.clear();
        Ok(element)
    }

    /// Whether `what` says the same in both. What isn't said, and what is said to be nothing, are the same.
    pub(crate) fn is_same_in(&self, other: &Self, what: &What) -> bool {
        fn is_nothing(value: &Json) -> bool {
            match value {
                Json::Null | Json::Bool(false) => true,
                Json::String(text) => text.is_empty(),
                Json::Array(list) => list.is_empty(),
                Json::Object(members) => members.values().all(is_nothing),
                _ => false,
            }
        }
        let (one, other) = (compare::part(self, what), compare::part(other, what));
        one == other || (is_nothing(&one) && is_nothing(&other))
    }

    /// The parts of it that `now` says something else in, apart from its place and what is inside it.
    pub(crate) fn changed(&self, now: &Self) -> Vec<What> {
        let mut found = compare::changed(self, now);
        found.retain(|what| !self.is_same_in(now, what));
        found
    }

    /// The id, which never changes.
    #[must_use]
    pub const fn id(&self) -> BlockId {
        self.id
    }

    /// The type, such as `core/heading`.
    #[must_use]
    pub fn ty(&self) -> &str {
        &self.ty
    }

    /// The settings, as stored.
    #[must_use]
    pub const fn props(&self) -> &Map<String, Json> {
        &self.props
    }

    /// What people call it where they build, such as "Opening hours".
    #[must_use]
    pub fn called(&self) -> Option<&str> {
        self.style.get(style::CALLED)?.as_str()
    }

    /// What to change in its style, as an edit takes it, so that it looks as `other` does, as far as it can. What `other`
    /// doesn't say goes. Its own name stays, and a named style comes along only between two of the same type. Whether
    /// something is seen at all isn't a look.
    #[must_use]
    pub fn style_like(&self, other: &Self) -> Map<String, Json> {
        self.definition()
            .map(|definition| style::to_look_like(definition, &self.style, &other.style, self.ty == other.ty))
            .unwrap_or_default()
    }

    /// The [named style](NamedStyles) that it has the look of.
    #[must_use]
    pub fn named(&self) -> Option<&str> {
        self.style.get(style::NAMED)?.as_str()
    }

    /// The CSS that somebody wrote for it. Of a `core/css` it's for the whole page.
    #[must_use]
    pub fn css(&self) -> Option<&str> {
        self.style.get(style::CSS)?.as_str()
    }

    /// Whether somebody has chosen anything about its look.
    #[must_use]
    pub fn has_style(&self) -> bool {
        !self.style.is_empty()
    }

    /// Whether the site has this element. One that it doesn't have is kept, but nobody can change its settings.
    #[must_use]
    pub fn is_known(&self) -> bool {
        self.known.0.is_some()
    }

    fn definition(&self) -> Option<&Definition> {
        self.known.0.as_deref()
    }

    /// Whether the other one is the same kind of element, with the same rules. Two versions can be, when the later one only has
    /// more settings.
    fn is_same_kind(&self, other: &Self) -> bool {
        let fits = || self.definition().is_some_and(|one| one.is_of(other.version));
        self.ty == other.ty && (self.version == other.version || (other.is_known() && fits()))
    }

    /// Give it the version that has what it says, after its settings have changed.
    fn settle_version(&mut self) {
        if let Some(definition) = &self.known.0 {
            self.version = definition.version_with(&self.props);
        }
    }

    /// Its text, if it has one that this version knows.
    #[must_use]
    pub fn text(&self) -> Option<Text> {
        self.definition()
            .filter(|definition| definition.has_text())
            .and_then(|_| Text::from_props(&self.props).ok())
    }

    /// Its text without marks, for messages and comparisons.
    fn plain(&self) -> Option<&str> {
        self.definition()
            .filter(|definition| definition.has_text())
            .and_then(|_| self.props.get("text")?.as_str())
    }

    /// Its text, for as long as that is the example that it was [made with](Page::as_examples).
    #[must_use]
    pub fn example(&self) -> Option<&str> {
        let mark = self.style.get(style::EXAMPLE)?.as_str()?;
        if self.from("text").is_some() {
            return None;
        }
        self.plain().filter(|text| style::mark_of(text) == mark)
    }

    /// The element without what is inside it.
    fn bare(&self) -> Self {
        Self {
            id: self.id,
            ty: self.ty.clone(),
            version: self.version,
            known: self.known.clone(),
            props: self.props.clone(),
            style: self.style.clone(),
            slots: BTreeMap::new(),
        }
    }

    /// The elements directly inside it, slot by slot.
    pub fn children(&self) -> impl Iterator<Item = &Self> {
        self.slots.values().flatten()
    }

    /// The element as stored.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let mut json = json!({
            "id": self.id.as_str(),
            "type": self.ty,
            "version": self.version,
            "props": self.props,
        });
        if !self.style.is_empty() {
            json["style"] = Json::Object(self.style.clone());
        }
        if !self.slots.is_empty() {
            let slots = self.slots.iter();
            json["slots"] = slots
                .map(|(name, inside)| (name.clone(), inside.iter().map(Self::to_json).collect::<Json>()))
                .collect::<Map<_, _>>()
                .into();
        }
        json
    }
}

/// Something of the site's design that not every site has.
#[derive(Debug, Clone, Copy)]
enum OfDesign<'a> {
    /// Such as `color.brand`.
    Token(&'a str),
    /// The short name of a [named style](NamedStyles).
    Style(&'a str),
}

impl OfDesign<'_> {
    /// The same part, on the same type of element, has the same key.
    fn key(self, on: &Element) -> (String, bool, String) {
        match self {
            Self::Token(token) => (String::new(), false, token.to_owned()),
            Self::Style(name) => (on.ty.clone(), true, name.to_owned()),
        }
    }

    fn is_in(self, design: &Design, on: &Element) -> bool {
        match self {
            Self::Token(token) => design.has(token),
            Self::Style(name) => design.styles().get(name).is_some_and(|style| style.element == on.ty),
        }
    }
}

/// A page: a tree of elements that keeps every rule.
#[derive(Debug, Clone, Default)]
pub struct Page {
    root: Vec<Element>,
    /// The set of elements that it was read with.
    elements: Elements,
}

impl PartialEq for Page {
    fn eq(&self, other: &Self) -> bool {
        self.root == other.root
    }
}

impl Page {
    /// A page with nothing on it, that takes these elements.
    #[must_use]
    pub const fn empty(elements: Elements) -> Self {
        Self {
            root: Vec::new(),
            elements,
        }
    }

    /// The set of elements that it was read with.
    #[must_use]
    pub const fn set(&self) -> &Elements {
        &self.elements
    }

    /// The elements directly on the page.
    #[must_use]
    pub fn root(&self) -> &[Element] {
        &self.root
    }

    /// Whether nothing is on it.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.root.is_empty()
    }

    /// The page as stored.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({ "format": FORMAT, "root": self.root.iter().map(Element::to_json).collect::<Json>() })
    }

    /// Read a page with a set of elements, and check all of it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] with the first thing that is wrong and what is allowed instead.
    pub fn from_json(json: &Json, elements: &Elements) -> Result<Self> {
        let Some(page) = json.as_object() else {
            return Err(Error::Invalid(format!(
                "a page is an object with `format` and `root`, not {}",
                describe(json)
            )));
        };
        match page.get("format").and_then(Json::as_u64) {
            Some(FORMAT) => {}
            Some(newer) if newer > FORMAT => {
                return Err(Error::Invalid(format!(
                    "this page has format {newer}, from a newer version of Componentor. This one reads format {FORMAT}"
                )));
            }
            _ => return Err(Error::Invalid(format!("the `format` of a page must be {FORMAT}"))),
        }
        only_keys(page, &["format", "root"], "a page")?;
        let root = page
            .get("root")
            .and_then(Json::as_array)
            .ok_or_else(|| Error::Invalid("the `root` of a page must be a list of elements".into()))?;
        let mut reading = Reading {
            elements,
            seen: BTreeSet::new(),
            is_alone: false,
        };
        let page = Self {
            root: reading.list(root, None, 1)?,
            elements: elements.clone(),
        };
        page.check_size()?;
        Ok(page)
    }

    /// The same, for a page that someone sends in to be saved: ids, versions and the format may be left out,
    /// and are filled in. Elements this version doesn't know are refused, because nobody could check them.
    ///
    /// # Errors
    ///
    /// As [`from_json`](Self::from_json).
    pub fn from_new_json(json: &Json, elements: &Elements, rng: &impl Rng) -> Result<Self> {
        let mut json = json.clone();
        if let Some(page) = json.as_object_mut() {
            page.entry("format").or_insert(FORMAT.into());
            if let Some(root) = page.get_mut("root").and_then(Json::as_array_mut) {
                root.iter_mut()
                    .try_for_each(|element| complete(element, elements, rng, 1))?;
            }
        }
        let mut page = Self::from_json(&json, elements)?;
        page.root
            .iter_mut()
            .try_for_each(|element| check_new(element, elements))?;
        Ok(page)
    }

    /// It, when it's one that may be.
    pub(crate) fn checked(self) -> Result<Self> {
        Self::from_json(&self.to_json(), &self.elements)
    }

    fn check_size(&self) -> Result<()> {
        let bytes = size::of(self);
        if bytes > MAX_BYTES {
            return Err(too_large(bytes));
        }
        Ok(())
    }

    /// Every element, each before the ones inside it.
    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        let mut waiting: Vec<&Element> = self.root.iter().rev().collect();
        std::iter::from_fn(move || {
            let next = waiting.pop()?;
            let start = waiting.len();
            waiting.extend(next.children());
            waiting[start..].reverse();
            Some(next)
        })
    }

    /// What people who listen to the page would miss, and the texts that are still our examples, in the order of the page. It
    /// can be published anyway.
    #[must_use]
    pub fn reminders(&self) -> Vec<Reminder> {
        let lacks = |element: &Element| {
            let definition = element.definition()?;
            let says = |name: &String| {
                let text = element.props.get(name).and_then(Json::as_str);
                element.from(name).is_some() || text.is_some_and(|text| !text.trim().is_empty())
            };
            let named_by = &definition.named_by;
            if !named_by.is_empty() && !named_by.iter().any(says) {
                return Some(Lacks::Name(named_by.clone()));
            }
            definition.setting("description")?;
            if element.from("picture").is_some() {
                return None;
            }
            Placed::read(&element.props)?
                .lacks_description()
                .then_some(Lacks::Description)
        };
        self.elements()
            .filter_map(|element| {
                Some(Reminder {
                    element: element.id,
                    ty: element.ty.clone(),
                    lacks: lacks(element).or_else(|| Some(Lacks::Words(element.example()?.to_owned())))?,
                })
            })
            .collect()
    }

    /// This page with every text marked as an example of what to write there, for what is made already. A number is none.
    #[must_use]
    pub fn as_examples(mut self) -> Self {
        fn all(elements: &mut [Element]) {
            for element in elements {
                let is_one = |text: &&str| text.chars().any(char::is_alphabetic);
                let own = element.plain().filter(|_| element.from("text").is_none());
                if let Some(mark) = own.filter(is_one).map(style::mark_of) {
                    element.style.insert(style::EXAMPLE.to_owned(), mark.into());
                }
                element.slots.values_mut().for_each(|inside| all(inside));
            }
        }
        all(&mut self.root);
        self
    }

    /// What was an example in `before`, for a page that comes from a text, where nothing says that.
    fn take_examples_of(&mut self, before: &Self) {
        fn take(elements: &mut [Element], marks: &BTreeMap<BlockId, &Json>) {
            for element in elements {
                if let Some(mark) = marks.get(&element.id) {
                    element.style.insert(style::EXAMPLE.to_owned(), (*mark).clone());
                }
                element.slots.values_mut().for_each(|inside| take(inside, marks));
            }
        }
        let marked = before.elements();
        let marks: BTreeMap<_, _> = marked
            .filter_map(|element| Some((element.id, element.style.get(style::EXAMPLE)?)))
            .collect();
        if !marks.is_empty() {
            take(&mut self.root, &marks);
        }
    }

    /// Whether it's made of sections, which go from edge to edge. Other pages have the look of a text.
    #[must_use]
    pub fn is_built(&self) -> bool {
        self.root
            .iter()
            .any(|element| element.is_known() && element.ty == element::SECTION)
    }

    /// Whether it has a title of its own: a heading of the first level that is always shown.
    #[must_use]
    pub fn has_title(&self) -> bool {
        fn has(elements: &[Element]) -> bool {
            elements.iter().any(|element| {
                let is_title = element.is_known()
                    && element.ty == element::HEADING
                    && element.props.get("level").and_then(Json::as_u64) == Some(1)
                    && element.plain().is_some_and(|text| !text.trim().is_empty());
                let may_go = element.ty == element::SECTION && !element.hiding_lists().is_empty();
                !style::hides(&element.style)
                    && !may_go
                    && (is_title || element.slots.values().any(|inside| has(inside)))
            })
        }
        has(&self.root)
    }

    /// The words of the first heading that everyone sees, of any level, on one line. An element that shows something else there,
    /// such as the title itself, has no words of its own.
    #[must_use]
    pub fn first_heading(&self) -> Option<String> {
        fn first(elements: &[Element]) -> Option<String> {
            elements.iter().find_map(|element| {
                let may_go = element.ty == element::SECTION && !element.hiding_lists().is_empty();
                if style::hides(&element.style) || may_go {
                    return None;
                }
                let own = element.plain().filter(|_| element.from("text").is_none());
                let own = own.filter(|_| element.is_known() && element.ty == element::HEADING);
                let words = own.map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "));
                let mut inside = element.slots.values();
                words
                    .filter(|words| !words.is_empty())
                    .or_else(|| inside.find_map(|elements| first(elements)))
            })
        }
        first(&self.root)
    }

    /// The CSS that people wrote in it, each with whether it's for the whole page.
    pub(crate) fn own_css(&self) -> BTreeSet<(bool, &str)> {
        let all = self.elements();
        all.filter_map(|element| Some((element.ty == element::CSS, element.css()?)))
            .collect()
    }

    /// It without the CSS that isn't in `known`, for somebody who may not write any. `None` when all of it is.
    #[must_use]
    pub fn without_new_css(&self, known: &Self) -> Option<Self> {
        fn clean(elements: &mut Vec<Element>, known: &BTreeSet<(bool, &str)>) {
            let is_new = |element: &Element| {
                let is_of_page = element.ty == element::CSS;
                element.css().is_some_and(|css| !known.contains(&(is_of_page, css)))
            };
            elements.retain(|element| element.ty != element::CSS || !is_new(element));
            for element in elements {
                if is_new(element) {
                    element.style.remove(style::CSS);
                }
                element.slots.values_mut().for_each(|inside| clean(inside, known));
            }
        }
        let known = known.own_css();
        if self.own_css().is_subset(&known) {
            return None;
        }
        let mut page = self.clone();
        clean(&mut page.root, &known);
        Some(page)
    }

    /// The tokens it uses that not every design has, such as `color.brand`.
    pub fn own_tokens(&self) -> BTreeSet<&str> {
        let styles = self.elements().filter(|element| element.is_known());
        styles.flat_map(|element| style::own_tokens(&element.style)).collect()
    }

    /// Each part of the site's design that not every site has, where it's used: the element, and a token or a named style.
    fn of_design(&self) -> impl Iterator<Item = (&Element, OfDesign<'_>)> {
        let known = self.elements().filter(|element| element.is_known());
        known.flat_map(|element| {
            let tokens = style::own_tokens(&element.style).map(OfDesign::Token);
            let named = element.named().map(OfDesign::Style);
            tokens.chain(named).map(move |part| (element, part))
        })
    }

    /// Whether it uses anything of the site's design that `before` didn't, and that not every site has.
    pub(crate) fn uses_more_of_design(&self, before: &Self) -> bool {
        self.new_of_design(before).next().is_some()
    }

    fn new_of_design(&self, before: &Self) -> impl Iterator<Item = (&Element, OfDesign<'_>)> {
        let known: BTreeSet<(String, bool, String)> = before.of_design().map(|(on, part)| part.key(on)).collect();
        self.of_design()
            .filter(move |(element, part)| !known.contains(&part.key(element)))
    }

    /// What it uses that the site's design doesn't have and `before` didn't use either: the first element, and what to say.
    #[must_use]
    pub fn not_in_design(&self, before: &Self, design: &Design) -> Option<(BlockId, String)> {
        let (element, part) = self
            .new_of_design(before)
            .find(|(element, part)| !part.is_in(design, element))?;
        let says = match part {
            OfDesign::Token(token) => crate::design::no_such_token(token),
            OfDesign::Style(name) => {
                let fit = design.styles().iter().filter(|(_, style)| style.element == element.ty);
                let names: Vec<_> = fit.map(|(name, _)| name).collect();
                let has = if names.is_empty() {
                    "It has none for it yet".to_owned()
                } else {
                    format!("It has `{}`", names.join("`, `"))
                };
                format!("this site has no named style `{name}` for a `{}`. {has}", element.ty)
            }
        };
        Some((element.id, says))
    }

    /// Without what the site's design doesn't have, for something that comes from another site. It looks as it would if
    /// nobody had chosen that.
    #[must_use]
    pub fn for_design(mut self, design: &Design) -> Self {
        fn clean(elements: &mut [Element], design: &Design) {
            for element in elements {
                if element.is_known() {
                    let mut gone = style::parts_with_tokens(&element.style, |token| !design.has(token));
                    if element
                        .named()
                        .is_some_and(|named| !OfDesign::Style(named).is_in(design, element))
                    {
                        gone.push(style::NAMED.to_owned());
                    }
                    for name in gone {
                        style::put(&mut element.style, &name, None);
                    }
                }
                element.slots.values_mut().for_each(|inside| clean(inside, design));
            }
        }
        clean(&mut self.root, design);
        self
    }

    /// The values in its styles that someone chose beside the design, such as `#7a4a1f` for a `color`.
    pub(crate) fn free_values(&self) -> BTreeSet<(&'static str, &str)> {
        let styles = self.elements().filter(|element| element.is_known());
        styles.flat_map(|element| style::free_values(&element.style)).collect()
    }

    /// The element with `id`.
    #[must_use]
    pub fn get(&self, id: BlockId) -> Option<&Element> {
        fn find(among: &[Element], id: BlockId) -> Option<&Element> {
            among.iter().find_map(|element| {
                if element.id == id {
                    return Some(element);
                }
                element.slots.values().find_map(|inside| find(inside, id))
            })
        }
        find(&self.root, id)
    }
}

fn only_keys(object: &Map<String, Json>, known: &[&str], what: &str) -> Result<()> {
    match object.keys().find(|key| !known.contains(&key.as_str())) {
        None => Ok(()),
        Some(key) => Err(Error::Invalid(format!(
            "{what} has no `{}`. It has `{}`",
            key.chars().take(60).collect::<String>(),
            known.join("`, `")
        ))),
    }
}

/// An element that can't be without a picture says so when it only has the one of the entry.
fn say_no_picture(element: &mut Map<String, Json>, definition: Option<&Definition>) {
    let has_from = element
        .get("style")
        .is_some_and(|style| style["from"]["picture"].is_string());
    let setting = definition.and_then(|definition| definition.setting("picture"));
    if has_from && setting.is_some_and(|setting| setting.required) {
        let props = element.entry("props").or_insert_with(|| json!({}));
        if let Some(props) = props.as_object_mut() {
            props.entry("picture").or_insert_with(|| NO_PICTURE.into());
        }
    }
}

/// Fill in what a sender may leave out of an element.
fn complete(json: &mut Json, elements: &Elements, rng: &impl Rng, depth: usize) -> Result<()> {
    let Some(element) = json.as_object_mut() else {
        return Ok(()); // Reading it says what is wrong.
    };
    if depth > MAX_DEPTH {
        return Err(too_deep());
    }
    if !element.contains_key("id") {
        element.insert("id".into(), BlockId::generate(rng)?.as_str().into());
    }
    if !element.contains_key("version") {
        let newest = element
            .get("type")
            .and_then(Json::as_str)
            .and_then(|ty| elements.newest(ty));
        element.insert("version".into(), newest.map_or(1, |newest| newest.version).into());
    }
    element.entry("props").or_insert_with(|| json!({}));
    let newest = element
        .get("type")
        .and_then(Json::as_str)
        .and_then(|ty| elements.newest(ty));
    let newest = newest.cloned();
    say_no_picture(element, newest.as_deref());
    let slots = element.get_mut("slots").and_then(Json::as_object_mut);
    for inside in slots.into_iter().flat_map(Map::values_mut) {
        for element in inside.as_array_mut().into_iter().flatten() {
            complete(element, elements, rng, depth + 1)?;
        }
    }
    Ok(())
}

/// Check what only counts for an element that someone adds, not for one that is there already. Its style gets the form
/// to store.
fn check_new(element: &mut Element, elements: &Elements) -> Result<()> {
    let Some(definition) = element.known.0.as_deref() else {
        return Err(Error::Invalid(format!(
            "this site has no element `{}` in version {}. It has {}",
            element.ty,
            element.version,
            elements.names()
        )));
    };
    element.style =
        style::check(definition, std::mem::take(&mut element.style)).map_err(|error| about(element.id, &error))?;
    let mut inside = element.slots.values_mut().flatten();
    inside.try_for_each(|element| check_new(element, elements))
}

fn too_large(bytes: usize) -> Error {
    Error::Invalid(format!(
        "a page takes at most {MAX_BYTES} bytes, and this one takes {bytes}. Divide it into several pages"
    ))
}

fn too_many() -> Error {
    Error::Invalid(format!(
        "a page has at most {MAX_ELEMENTS} elements. Divide it into several pages"
    ))
}

fn too_deep() -> Error {
    Error::Invalid(format!(
        "elements can be inside each other at most {MAX_DEPTH} levels deep"
    ))
}

/// What an element is directly inside, with its definition when that is known.
type Parent<'a> = (&'a str, Option<&'a Definition>);

/// Elements that are being read.
struct Reading<'a> {
    elements: &'a Elements,
    /// The ids so far.
    seen: BTreeSet<BlockId>,
    /// Whether each is read without what it's in.
    is_alone: bool,
}

impl Reading<'_> {
    fn list(&mut self, list: &[Json], parent: Option<Parent<'_>>, depth: usize) -> Result<Vec<Element>> {
        if depth > MAX_DEPTH && !list.is_empty() {
            return Err(too_deep());
        }
        list.iter().map(|json| self.element(json, parent, depth)).collect()
    }

    fn element(&mut self, json: &Json, parent: Option<Parent<'_>>, depth: usize) -> Result<Element> {
        read(self, json, parent, depth)
    }
}

fn read(reading: &mut Reading<'_>, json: &Json, parent: Option<Parent<'_>>, depth: usize) -> Result<Element> {
    let Some(element) = json.as_object() else {
        return Err(Error::Invalid(format!(
            "an element is an object with `id`, `type`, `version` and `props`, not {}",
            describe(json)
        )));
    };
    only_keys(
        element,
        &["id", "type", "version", "props", "style", "slots"],
        "an element",
    )?;
    let text = |key: &str| {
        let value = element.get(key).and_then(Json::as_str);
        value.ok_or_else(|| Error::Invalid(format!("an element needs `{key}`, as text")))
    };
    let id: BlockId = text("id")?.parse()?;
    if !reading.seen.insert(id) {
        return Err(Error::Invalid(format!(
            "two elements have the id {id}. Leave the id out of a copy, and it gets one of its own"
        )));
    }
    if reading.seen.len() > MAX_ELEMENTS {
        return Err(too_many());
    }
    let ty = text("type")?;
    let named = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    };
    if ty.len() > MAX_NAME
        || !ty
            .split_once('/')
            .is_some_and(|(pack, name)| named(pack) && named(name))
    {
        return Err(Error::Invalid(format!(
            "{:?} isn't a type of element. This site has {}",
            ty.chars().take(MAX_NAME).collect::<String>(),
            reading.elements.names()
        )));
    }
    let version = element.get("version").and_then(Json::as_u64);
    let version = version
        .and_then(|version| u32::try_from(version).ok())
        .filter(|version| *version > 0)
        .ok_or_else(|| {
            Error::Invalid(format!(
                "the `version` of the element {id} must be a whole number from 1"
            ))
        })?;
    let object = |key: &str| match element.get(key) {
        None => Ok(Map::new()),
        Some(Json::Object(map)) => Ok(map.clone()),
        Some(other) => Err(Error::Invalid(format!(
            "`{key}` of the element {id} must be an object, not {}",
            describe(other)
        ))),
    };
    let known = Known(reading.elements.get(ty, version).cloned());
    let definition = known.0.as_deref();
    if !reading.is_alone {
        element::check_place(ty, definition, parent)?;
    }
    let (mut props, mut version) = (object("props")?, version);
    if let Some(definition) = definition {
        props = definition.check(props).map_err(|error| about(id, &error))?;
        version = definition.version_with(&props);
    }
    let mut slots = BTreeMap::new();
    for (name, inside) in object("slots")? {
        let Some(inside) = inside.as_array() else {
            return Err(Error::Invalid(format!(
                "the slot `{}` of the element {id} must be a list of elements",
                name.chars().take(MAX_NAME).collect::<String>()
            )));
        };
        let wrong_name = definition.is_some() && name != element::DEFAULT_SLOT;
        if wrong_name || name.is_empty() || name.chars().count() > MAX_NAME {
            return Err(Error::Invalid(format!(
                "the `{ty}` {id} has no slot `{}`. What is inside goes in `{}`",
                name.chars().take(MAX_NAME).collect::<String>(),
                element::DEFAULT_SLOT
            )));
        }
        let inside = reading.list(inside, Some((ty, definition)), depth + 1)?;
        // A slot with nothing in it is the same as no slot.
        if !inside.is_empty() {
            slots.insert(name, inside);
        }
    }
    Ok(Element {
        id,
        ty: ty.to_owned(),
        version,
        known,
        props,
        style: object("style")?,
        slots,
    })
}

/// The same error, saying which element it's about.
fn about(id: BlockId, error: &Error) -> Error {
    Error::Invalid(format!("the element {id}: {error}"))
}
