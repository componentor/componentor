//! Edits: small changes to elements by their id (record 0005, decision 10). A list of them succeeds as a
//! whole or not at all.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde_json::{Map, Value as Json, json};

use super::element::{DEFAULT_SLOT, Definition, Elements};
use super::flat::{Flat, Slot, place};
use super::text::{Mark, Text, mark_to_json, marks_from_json};
use super::{
    BlockId, MAX_BYTES, MAX_DEPTH, MAX_ELEMENTS, Page, Reading, What, check_new, complete, size, style, too_deep,
    too_large, too_many,
};
use crate::ports::Rng;
use crate::schema::describe;
use crate::{Error, Result};

/// Where an element goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum At {
    /// Right after this element.
    After(BlockId),
    /// Right before this element.
    Before(BlockId),
    /// First inside this element, or first on the page.
    StartOf(Option<BlockId>),
    /// Last inside this element, or last on the page.
    EndOf(Option<BlockId>),
}

/// One change to a page.
#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    /// Add an element with everything inside it, as JSON. Ids and versions may be left out.
    Insert {
        /// The element.
        block: Json,
        /// Where it goes.
        at: At,
    },
    /// Give an element another text. Its marks are replaced too.
    ReplaceText {
        /// The element.
        block: BlockId,
        /// The whole new text.
        text: String,
        /// Its marks.
        marks: Vec<Mark>,
    },
    /// Give the text of an element other marks.
    SetMarks {
        /// The element.
        block: BlockId,
        /// All its marks from now on.
        marks: Vec<Mark>,
    },
    /// Change settings, such as the level of a heading. The others stay.
    Set {
        /// The element.
        block: BlockId,
        /// The settings to change.
        settings: Map<String, Json>,
    },
    /// Change how an element looks, such as `{"phone": {"columns": 1}}`. The rest of its style stays, and `null` takes
    /// something away.
    SetStyle {
        /// The element.
        block: BlockId,
        /// What to change, for each width.
        style: Map<String, Json>,
    },
    /// Put a copy of an element, with everything inside it, right after it.
    Duplicate {
        /// The element.
        block: BlockId,
        /// The id of the copy. One that a program chooses itself lets it show the copy before the answer comes: the
        /// ids of what is inside it follow from this one.
        copy: Option<BlockId>,
    },
    /// Put elements that stand in one place inside a new one, where the first of them is.
    Wrap {
        /// The elements.
        blocks: Vec<BlockId>,
        /// The new element, as JSON, with nothing inside it.
        inside: Json,
    },
    /// Move an element, with everything inside it.
    Move {
        /// The element.
        block: BlockId,
        /// Where it goes.
        at: At,
    },
    /// Remove an element, with everything inside it.
    Remove {
        /// The element.
        block: BlockId,
    },
}

/// What a list of edits made of a page.
#[derive(Debug, Clone, PartialEq)]
pub struct Edited {
    /// The page after them.
    pub page: Page,
    /// What each edit changed or took away, for a comparison with what others changed meanwhile.
    pub touched: BTreeSet<(BlockId, What)>,
    /// The ids of the new elements, one for each [`Edit::Insert`], [`Edit::Duplicate`] and [`Edit::Wrap`].
    pub inserted: Vec<BlockId>,
}

const AT: &str = "`at` is one of {\"after\": id}, {\"before\": id}, {\"start_of\": id} and {\"end_of\": id}. For the \
                  page itself, the last two take null instead of an id";

impl At {
    /// Read a place from JSON.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] with what a place looks like.
    pub fn from_json(json: Option<&Json>) -> Result<Self> {
        let wrong = || Error::Invalid(AT.into());
        let place = json.and_then(Json::as_object).filter(|place| place.len() == 1);
        let (name, value) = place.and_then(|place| place.iter().next()).ok_or_else(wrong)?;
        let id = match value {
            Json::Null => None,
            value => Some(value.as_str().ok_or_else(wrong)?.parse()?),
        };
        match (name.as_str(), id) {
            ("after", Some(id)) => Ok(Self::After(id)),
            ("before", Some(id)) => Ok(Self::Before(id)),
            ("start_of", id) => Ok(Self::StartOf(id)),
            ("end_of", id) => Ok(Self::EndOf(id)),
            _ => Err(wrong()),
        }
    }
}

impl At {
    /// It as [`from_json`](Self::from_json) reads it.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let id = |id: &Option<BlockId>| Json::from(id.as_ref().map(BlockId::as_str));
        match self {
            Self::After(id) => json!({ "after": id.as_str() }),
            Self::Before(id) => json!({ "before": id.as_str() }),
            Self::StartOf(owner) => json!({ "start_of": id(owner) }),
            Self::EndOf(owner) => json!({ "end_of": id(owner) }),
        }
    }
}

impl Edit {
    /// It as [`from_json`](Self::from_json) reads it, so that a browser can send what it has done.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let marks = |marks: &[Mark]| marks.iter().map(mark_to_json).collect::<Json>();
        match self {
            Self::Insert { block, at } => json!({ "do": "insert", "block": block, "at": at.to_json() }),
            Self::ReplaceText {
                block,
                text,
                marks: all,
            } => {
                json!({ "do": "replace_text", "block": block.as_str(), "text": text, "marks": marks(all) })
            }
            Self::SetMarks { block, marks: all } => {
                json!({ "do": "set_marks", "block": block.as_str(), "marks": marks(all) })
            }
            Self::Set { block, settings } => json!({ "do": "set", "block": block.as_str(), "settings": settings }),
            Self::SetStyle { block, style } => json!({ "do": "set_style", "block": block.as_str(), "style": style }),
            Self::Duplicate { block, copy: None } => json!({ "do": "duplicate", "block": block.as_str() }),
            Self::Duplicate {
                block,
                copy: Some(copy),
            } => {
                json!({ "do": "duplicate", "block": block.as_str(), "as": copy.as_str() })
            }
            Self::Wrap { blocks, inside } => {
                let blocks: Json = blocks.iter().map(BlockId::as_str).collect();
                json!({ "do": "wrap", "blocks": blocks, "in": inside })
            }
            Self::Move { block, at } => json!({ "do": "move", "block": block.as_str(), "at": at.to_json() }),
            Self::Remove { block } => json!({ "do": "remove", "block": block.as_str() }),
        }
    }

    /// The names of the edits, as in the `do` of their JSON.
    pub const NAMES: [&'static str; 9] = [
        "insert",
        "replace_text",
        "set_marks",
        "set",
        "set_style",
        "duplicate",
        "wrap",
        "move",
        "remove",
    ];

    /// Read an edit from JSON, such as `{"do": "remove", "block": "k3v9x2m7qa"}`. `None` when its `do` is
    /// something else than [`NAMES`](Self::NAMES).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when a part is missing, wrong or unknown.
    pub fn from_json(json: &Map<String, Json>) -> Result<Option<Self>> {
        let name = json.get("do").and_then(Json::as_str).unwrap_or_default();
        let known: &[&str] = match name {
            "insert" => &["do", "block", "at"],
            "replace_text" => &["do", "block", "text", "marks"],
            "set_marks" => &["do", "block", "marks"],
            "set" => &["do", "block", "settings"],
            "set_style" => &["do", "block", "style"],
            "duplicate" => &["do", "block", "as"],
            "wrap" => &["do", "blocks", "in"],
            "move" => &["do", "block", "at"],
            "remove" => &["do", "block"],
            _ => return Ok(None),
        };
        super::only_keys(json, known, &format!("the edit `{name}`"))?;
        let needs = |key: &str, what: &str| Error::Invalid(format!("the edit `{name}` needs `{key}`: {what}"));
        let block = || -> Result<BlockId> {
            let id = json.get("block").and_then(Json::as_str);
            id.ok_or_else(|| needs("block", "the id of an element"))?.parse()
        };
        Ok(Some(match name {
            "insert" => Self::Insert {
                block: json
                    .get("block")
                    .filter(|block| block.is_object())
                    .cloned()
                    .ok_or_else(|| needs("block", "the new element, with `type` and `props`"))?,
                at: At::from_json(json.get("at"))?,
            },
            "replace_text" => Self::ReplaceText {
                block: block()?,
                text: json
                    .get("text")
                    .and_then(Json::as_str)
                    .ok_or_else(|| needs("text", "the whole new text"))?
                    .to_owned(),
                marks: marks_from_json(json.get("marks"))?,
            },
            "set_marks" => Self::SetMarks {
                block: block()?,
                marks: marks_from_json(Some(
                    json.get("marks")
                        .ok_or_else(|| needs("marks", "all the marks of the text"))?,
                ))?,
            },
            "set" => Self::Set {
                block: block()?,
                settings: json
                    .get("settings")
                    .and_then(Json::as_object)
                    .filter(|settings| !settings.is_empty())
                    .cloned()
                    .ok_or_else(|| needs("settings", "an object with the settings to change"))?,
            },
            "set_style" => Self::SetStyle {
                block: block()?,
                style: json
                    .get("style")
                    .and_then(Json::as_object)
                    .filter(|style| !style.is_empty())
                    .cloned()
                    .ok_or_else(|| needs("style", "an object such as {\"base\": {\"gap\": \"space.8\"}}"))?,
            },
            "duplicate" => Self::Duplicate {
                block: block()?,
                copy: match json.get("as") {
                    None => None,
                    Some(id) => Some(
                        id.as_str()
                            .ok_or_else(|| needs("as", "a new id, or nothing"))?
                            .parse()?,
                    ),
                },
            },
            "wrap" => {
                let what = "a list with the ids of the elements to put in it";
                let blocks = json.get("blocks").and_then(Json::as_array);
                let ids = blocks.filter(|blocks| !blocks.is_empty()).into_iter().flatten();
                let blocks: Vec<BlockId> = ids
                    .map(|id| id.as_str().ok_or_else(|| needs("blocks", what))?.parse())
                    .collect::<Result<_>>()?;
                if blocks.is_empty() {
                    return Err(needs("blocks", what));
                }
                Self::Wrap {
                    blocks,
                    inside: json
                        .get("in")
                        .filter(|element| element.is_object())
                        .cloned()
                        .ok_or_else(|| needs("in", "the new element around them, with `type`"))?,
                }
            }
            "move" => Self::Move {
                block: block()?,
                at: At::from_json(json.get("at"))?,
            },
            _ => Self::Remove { block: block()? },
        }))
    }
}

impl Page {
    /// This page after `edits`, in their order.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] for the first edit that can't be done, with its number, and nothing is
    /// changed.
    pub fn edited(&self, edits: &[Edit], rng: &impl Rng) -> Result<Edited> {
        let numbered: Vec<_> = edits
            .iter()
            .enumerate()
            .map(|(index, edit)| (index + 1, edit))
            .collect();
        self.edited_with_numbers(&numbered, edits.len(), rng)
    }

    /// The same, for edits that are some of `count`, each with its number there.
    pub(crate) fn edited_with_numbers(&self, edits: &[(usize, &Edit)], count: usize, rng: &impl Rng) -> Result<Edited> {
        let edits = edits.iter().map(|(number, edit)| (*number, *edit));
        self.edited_saying(edits, &|number, error| numbered(number, count, error), rng)
    }

    /// The same, where `say` puts in the error which edit it's about.
    pub(super) fn edited_saying<'e>(
        &self,
        edits: impl Iterator<Item = (usize, &'e Edit)>,
        say: &dyn Fn(usize, Error) -> Error,
        rng: &impl Rng,
    ) -> Result<Edited> {
        let mut editing = Editing {
            set: &self.elements,
            flat: Flat::new(self),
            touched: BTreeSet::new(),
            inserted: Vec::new(),
            bytes: size::of(self),
        };
        for (number, edit) in edits {
            editing.apply(edit, rng).map_err(|error| say(number, error))?;
        }
        let page = editing.flat.build()?;
        Ok(Edited {
            page: page.ok_or_else(|| Error::Invalid("an element ended up inside itself".into()))?,
            touched: editing.touched,
            inserted: editing.inserted,
        })
    }
}

/// `error`, saying which edit it is about when there are several.
pub(crate) fn numbered(number: usize, count: usize, error: Error) -> Error {
    match error {
        Error::Invalid(message) if count > 1 => {
            Error::Invalid(format!("edit {number} of {count}: {message}. Nothing was changed"))
        }
        other => other,
    }
}

struct Editing<'a> {
    /// The elements that new ones can be of.
    set: &'a Elements,
    flat: Flat,
    touched: BTreeSet<(BlockId, What)>,
    inserted: Vec<BlockId>,
    /// About how much the page takes now. What someone sends is as large as it is, so only what grows by itself is counted:
    /// an edit of 60 bytes can copy a whole page.
    bytes: usize,
}

/// While a list of edits is being done, a page can be this many times as large and as deep as it may be in the end, so that
/// something can be put in before something else goes. Copying what was just copied never gets further than this.
const ON_THE_WAY: usize = 2;

impl Editing<'_> {
    /// Whether there's room for `count` more elements that take `bytes`.
    fn check_room(&self, count: usize, bytes: usize) -> Result<()> {
        if self.flat.elements.len() + count > ON_THE_WAY * MAX_ELEMENTS {
            return Err(too_many());
        }
        if self.bytes + bytes > ON_THE_WAY * MAX_BYTES {
            return Err(too_large(self.bytes + bytes));
        }
        Ok(())
    }

    /// Whether something with this many levels can be in `slot`.
    fn check_depth(&self, slot: &Slot, height: usize) -> Result<()> {
        if self.flat.depth(slot) + height > ON_THE_WAY * MAX_DEPTH {
            return Err(too_deep());
        }
        Ok(())
    }

    fn apply(&mut self, edit: &Edit, rng: &impl Rng) -> Result<()> {
        match edit {
            Edit::Insert { block, at } => {
                let (slot, position) = self.find(at)?;
                self.insert(block, slot, position, rng)?;
            }
            Edit::ReplaceText { block, text, marks } => {
                self.set_text(*block, Text::new(text.clone(), marks.clone())?)?;
            }
            Edit::SetMarks { block, marks } => {
                let text = self.text(*block)?.as_str().to_owned();
                self.set_text(*block, Text::new(text, marks.clone())?)?;
            }
            Edit::Set { block, settings } => {
                let definition = Arc::clone(self.known(*block)?);
                if let Some(name) = settings.keys().find(|name| matches!(name.as_str(), "text" | "marks")) {
                    return Err(Error::Invalid(format!(
                        "`{name}` isn't changed with `set`. Use `replace_text` or `set_marks`"
                    )));
                }
                let element = self.flat.elements.get_mut(block).ok_or_else(|| missing(*block))?;
                let mut props = element.props.clone();
                props.extend(settings.clone());
                element.props = definition.check(props)?;
                element.settle_version();
                let names = settings.keys().cloned();
                self.touched.extend(names.map(|name| (*block, What::Setting(name))));
            }
            Edit::SetStyle { block, style } => {
                let definition = Arc::clone(self.known(*block)?);
                let element = self.flat.elements.get_mut(block).ok_or_else(|| missing(*block))?;
                let names = style::change(&definition, &mut element.style, style)?;
                self.touched
                    .extend(names.into_iter().map(|name| (*block, What::Style(name))));
            }
            Edit::Duplicate { block, copy } => self.duplicate(*block, *copy, rng)?,
            Edit::Wrap { blocks, inside } => self.wrap(blocks, inside, rng)?,
            Edit::Move { block, at } => {
                self.exists(*block)?;
                let (slot, _) = self.find(at)?;
                if let Some((owner, _)) = &slot
                    && self.flat.family(*block).contains(owner)
                {
                    return Err(Error::Invalid(format!("the element {block} can't be inside itself")));
                }
                if matches!(at, At::After(next) | At::Before(next) if next == block) {
                    return Err(Error::Invalid(format!("the element {block} can't be next to itself")));
                }
                self.flat.check_place(*block, &slot)?;
                self.check_depth(&slot, self.flat.height(*block))?;
                self.flat.detach(*block);
                // Taking it out may have moved the place.
                let (slot, position) = self.find(at)?;
                self.put(*block, slot, position);
                self.touched.insert((*block, What::Moved));
            }
            Edit::Remove { block } => {
                self.exists(*block)?;
                let family = self.flat.family(*block);
                self.bytes = self.bytes.saturating_sub(self.size_of(&family));
                self.flat.detach(*block);
                for id in family {
                    self.flat.elements.remove(&id);
                    self.flat.empty(id);
                    self.touched.insert((id, What::Removed));
                }
            }
        }
        Ok(())
    }

    /// Put a new element at a place.
    fn insert(&mut self, block: &Json, slot: Slot, position: usize, rng: &impl Rng) -> Result<BlockId> {
        let mut block = block.clone();
        complete(&mut block, self.set, rng, 1)?;
        let parent = slot.as_ref().map(|(owner, _)| {
            let owner = &self.flat.elements[owner];
            (owner.ty.as_str(), owner.definition())
        });
        let mut reading = Reading {
            elements: self.set,
            seen: self.flat.elements.keys().copied().collect(),
            is_alone: false,
        };
        let mut element = reading.element(&block, parent, 1)?;
        check_new(&mut element, self.set)?;
        let bytes = size::of_one(&element);
        self.check_room(0, bytes)?;
        self.bytes += bytes;
        let id = element.id;
        self.flat.add(&[element], slot.clone());
        self.flat.detach(id);
        self.check_depth(&slot, self.flat.height(id))?;
        self.put(id, slot, position);
        self.inserted.push(id);
        Ok(id)
    }

    fn duplicate(&mut self, block: BlockId, copy: Option<BlockId>, rng: &impl Rng) -> Result<()> {
        self.exists(block)?;
        let (slot, position) = self.find(&At::After(block))?;
        let first = copy.map_or_else(|| BlockId::generate(rng), Ok)?;
        if self.flat.elements.contains_key(&first) {
            return Err(Error::Invalid(format!(
                "there is an element {first} already. Leave out `as`, and the copy gets an id of its own"
            )));
        }
        let family = self.flat.family(block);
        let bytes = self.size_of(&family);
        self.check_room(family.len(), bytes)?;
        self.bytes += bytes;
        let mut names = BTreeMap::from([(block, first)]);
        let mut taken: BTreeSet<BlockId> = self.flat.elements.keys().copied().collect();
        taken.insert(first);
        for id in &family[1..] {
            let id_of_copy = first.for_copy_of(*id, &taken);
            taken.insert(id_of_copy);
            names.insert(*id, id_of_copy);
        }
        for id in &family {
            let mut element = self.flat.elements[id].clone();
            element.id = names[id];
            self.flat.elements.insert(names[id], element);
            let inside: Vec<_> = self
                .flat
                .inside(*id)
                .map(|(name, ids)| (name.to_owned(), ids.clone()))
                .collect();
            for (name, ids) in inside {
                let ids = ids.iter().map(|id| names[id]).collect();
                self.flat.places.insert(Some((names[id], name)), ids);
            }
        }
        self.put(first, slot, position);
        self.inserted.push(first);
        Ok(())
    }

    fn wrap(&mut self, blocks: &[BlockId], inside: &Json, rng: &impl Rng) -> Result<()> {
        if inside.get("slots").is_some() {
            return Err(Error::Invalid(
                "the element in `in` can't have anything inside it yet. `blocks` says what comes there".into(),
            ));
        }
        let mut places = Vec::new();
        for id in blocks {
            let (slot, position) = place(&self.flat.places, *id).ok_or_else(|| missing(*id))?;
            places.push((slot.clone(), position, *id));
        }
        places.sort();
        places.dedup();
        let Some((slot, position, _)) = places.first().cloned() else {
            return Err(Error::Invalid("there is nothing to put in it".into()));
        };
        if places.iter().any(|(other, ..)| *other != slot) {
            return Err(Error::Invalid(
                "only elements that stand in the same place can be put in one together".into(),
            ));
        }
        let holder = self.insert(inside, slot, position, rng)?;
        let within: Slot = Some((holder, DEFAULT_SLOT.to_owned()));
        for (index, (_, _, id)) in places.into_iter().enumerate() {
            self.flat.check_place(id, &within)?;
            self.check_depth(&within, self.flat.height(id))?;
            self.flat.detach(id);
            self.put(id, within.clone(), index);
            self.touched.insert((id, What::Moved));
        }
        Ok(())
    }

    /// What these take together.
    fn size_of(&self, ids: &[BlockId]) -> usize {
        ids.iter().map(|id| size::of_one(&self.flat.elements[id])).sum()
    }

    fn exists(&self, id: BlockId) -> Result<()> {
        self.flat.elements.get(&id).map(|_| ()).ok_or_else(|| missing(id))
    }

    /// The definition of an element whose settings can change.
    fn known(&self, id: BlockId) -> Result<&Arc<Definition>> {
        let element = self.flat.elements.get(&id).ok_or_else(|| missing(id))?;
        element.known.0.as_ref().ok_or_else(|| {
            Error::Invalid(format!(
                "this site doesn't have the element `{}` in this version, so {id} can only be copied, moved or removed",
                element.ty
            ))
        })
    }

    fn text(&self, id: BlockId) -> Result<Text> {
        self.known(id)?;
        let element = &self.flat.elements[&id];
        element
            .text()
            .ok_or_else(|| Error::Invalid(format!("the `{}` {id} has no text of its own", element.ty)))
    }

    fn set_text(&mut self, id: BlockId, text: Text) -> Result<()> {
        self.text(id)?;
        let text = self.known(id)?.check_text(text)?;
        let element = self.flat.elements.get_mut(&id).ok_or_else(|| missing(id))?;
        text.into_props(&mut element.props);
        self.touched.insert((id, What::Text));
        Ok(())
    }

    fn find(&self, at: &At) -> Result<(Slot, usize)> {
        match at {
            At::After(id) | At::Before(id) => {
                let (slot, position) = place(&self.flat.places, *id).ok_or_else(|| missing(*id))?;
                Ok((slot.clone(), position + usize::from(matches!(at, At::After(_)))))
            }
            At::StartOf(owner) | At::EndOf(owner) => {
                if let Some(owner) = owner {
                    self.exists(*owner)?;
                }
                let slot = owner.map(|owner| (owner, DEFAULT_SLOT.to_owned()));
                let length = self.flat.places.get(&slot).map_or(0, Vec::len);
                Ok((slot, if matches!(at, At::EndOf(_)) { length } else { 0 }))
            }
        }
    }

    fn put(&mut self, id: BlockId, slot: Slot, position: usize) {
        self.flat.places.entry(slot).or_default().insert(position, id);
    }
}

fn missing(id: BlockId) -> Error {
    Error::Invalid(format!(
        "there is no element {id} on the page. Someone may have removed it: read the page again"
    ))
}

/// Check that `json` is a list of objects, for a list of edits.
pub(crate) fn read_list(json: &Json) -> Result<Vec<&Map<String, Json>>> {
    let wrong = |found: &Json| {
        Error::Invalid(format!(
            "`edits` must be a list of objects such as {{\"do\": \"remove\", \"block\": id}}, not {}",
            describe(found)
        ))
    };
    let list = json.as_array().ok_or_else(|| wrong(json))?;
    list.iter()
        .map(|edit| edit.as_object().ok_or_else(|| wrong(edit)))
        .collect()
}
