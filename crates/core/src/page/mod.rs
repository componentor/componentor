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
//! - An element this version doesn't know keeps all its data. Visitors see what is inside it.
//! - [`Edit`]s change a page, [`differences`](Page::differences) compares two, and [`Page::revert`] takes one
//!   change back without touching others.
//!
//! Nothing here reads or writes storage.

mod back;
mod compare;
mod counted;
#[cfg(test)]
mod depth_review;
mod edit;
mod effort;
mod element;
mod flat;
mod gathered;
mod linked;
mod picture;
mod render;
mod revert;
mod size;
#[cfg(test)]
mod tests;
mod text;
mod trace;

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::str::FromStr;

use serde_json::{Map, Value as Json, json};

pub(crate) use back::Arrangement;
pub(crate) use compare::ById;
pub use compare::{Difference, What, Word, words};
pub use edit::{At, Edit, Edited};
pub(crate) use edit::{numbered, read_list};
pub use effort::Effort;
pub(crate) use effort::turn;
pub(crate) use element::one_line;
pub use element::{MAX_WORDS, element_schemas};
pub(crate) use gathered::Gathered;
pub(crate) use picture::ids_in as pictures_in;
pub use picture::{Look, Pictures, Placed, picture_html};
pub use render::OutlineItem;
pub(crate) use text::check_href;
pub use text::is_link;
pub use text::{MAX_CHARS, MAX_MARKS, Mark, MarkKind, Text};
pub use trace::LinkChange;
pub(crate) use trace::Trace;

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
    props: Map<String, Json>,
    /// What the builder will fill in. This version keeps it and shows nothing of it.
    style: Map<String, Json>,
    /// Only slots with something in them.
    slots: BTreeMap<String, Vec<Element>>,
}

impl Element {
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

    /// Whether this version knows the element. It keeps one it doesn't know, but can't change its settings.
    #[must_use]
    pub fn is_known(&self) -> bool {
        element::definition(&self.ty, self.version).is_some()
    }

    /// Its text, if it has one that this version knows.
    #[must_use]
    pub fn text(&self) -> Option<Text> {
        element::definition(&self.ty, self.version)
            .filter(|definition| definition.text)
            .and_then(|_| Text::from_props(&self.props).ok())
    }

    /// Its text without marks, for messages and comparisons.
    fn plain(&self) -> Option<&str> {
        element::definition(&self.ty, self.version)
            .filter(|definition| definition.text)
            .and_then(|_| self.props.get("text")?.as_str())
    }

    /// The element without what is inside it.
    fn bare(&self) -> Self {
        Self {
            id: self.id,
            ty: self.ty.clone(),
            version: self.version,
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

/// A page: a tree of elements that keeps every rule.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Page {
    root: Vec<Element>,
}

impl Page {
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

    /// Read a page, and check all of it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] with the first thing that is wrong and what is allowed instead.
    pub fn from_json(json: &Json) -> Result<Self> {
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
        let mut seen = BTreeSet::new();
        let page = Self {
            root: elements(root, None, 1, &mut seen)?,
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
    pub fn from_new_json(json: &Json, rng: &impl Rng) -> Result<Self> {
        let mut json = json.clone();
        if let Some(page) = json.as_object_mut() {
            page.entry("format").or_insert(FORMAT.into());
            if let Some(root) = page.get_mut("root").and_then(Json::as_array_mut) {
                root.iter_mut().try_for_each(|element| complete(element, rng, 1))?;
            }
        }
        let page = Self::from_json(&json)?;
        page.elements().try_for_each(check_new)?;
        Ok(page)
    }

    /// It, when it's one that may be.
    pub(crate) fn checked(self) -> Result<Self> {
        Self::from_json(&self.to_json())
    }

    fn check_size(&self) -> Result<()> {
        let bytes = size::of(self);
        if bytes > MAX_BYTES {
            return Err(Error::Invalid(format!(
                "a page takes at most {MAX_BYTES} bytes, and this one takes {bytes}. Divide it into several pages"
            )));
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

/// Fill in what a sender may leave out of an element.
fn complete(json: &mut Json, rng: &impl Rng, depth: usize) -> Result<()> {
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
        let newest = element.get("type").and_then(Json::as_str).and_then(element::newest);
        element.insert("version".into(), newest.map_or(1, |newest| newest.version).into());
    }
    element.entry("props").or_insert_with(|| json!({}));
    let slots = element.get_mut("slots").and_then(Json::as_object_mut);
    for inside in slots.into_iter().flat_map(Map::values_mut) {
        for element in inside.as_array_mut().into_iter().flatten() {
            complete(element, rng, depth + 1)?;
        }
    }
    Ok(())
}

/// Check what only counts for an element that someone adds, not for one that is there already.
fn check_new(element: &Element) -> Result<()> {
    if !element.is_known() {
        return Err(Error::Invalid(format!(
            "this site has no element `{}` in version {}. It has {}",
            element.ty,
            element.version,
            element::names()
        )));
    }
    if !element.style.is_empty() {
        return Err(Error::Invalid(format!(
            "the `{}` {} has a `style`, which this version can't check. Leave it out",
            element.ty, element.id
        )));
    }
    Ok(())
}

fn too_deep() -> Error {
    Error::Invalid(format!(
        "elements can be inside each other at most {MAX_DEPTH} levels deep"
    ))
}

fn elements(
    list: &[Json],
    parent: Option<(&str, u32)>,
    depth: usize,
    seen: &mut BTreeSet<BlockId>,
) -> Result<Vec<Element>> {
    if depth > MAX_DEPTH && !list.is_empty() {
        return Err(too_deep());
    }
    list.iter().map(|json| read(json, parent, depth, seen)).collect()
}

fn read(json: &Json, parent: Option<(&str, u32)>, depth: usize, seen: &mut BTreeSet<BlockId>) -> Result<Element> {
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
    if !seen.insert(id) {
        return Err(Error::Invalid(format!(
            "two elements have the id {id}. Leave the id out of a copy, and it gets one of its own"
        )));
    }
    if seen.len() > MAX_ELEMENTS {
        return Err(Error::Invalid(format!(
            "a page has at most {MAX_ELEMENTS} elements. Divide it into several pages"
        )));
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
            element::names()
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
    let definition = element::definition(ty, version);
    element::check_place(ty, definition.is_some(), parent)?;
    let mut props = object("props")?;
    if let Some(definition) = definition {
        props = definition.check(props).map_err(|error| about(id, &error))?;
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
        let inside = elements(inside, Some((ty, version)), depth + 1, seen)?;
        // A slot with nothing in it is the same as no slot.
        if !inside.is_empty() {
            slots.insert(name, inside);
        }
    }
    Ok(Element {
        id,
        ty: ty.to_owned(),
        version,
        props,
        style: object("style")?,
        slots,
    })
}

/// The same error, saying which element it's about.
fn about(id: BlockId, error: &Error) -> Error {
    Error::Invalid(format!("the element {id}: {error}"))
}
