//! Edits: small changes to elements by their id (record 0005, decision 10). A list of them succeeds as a
//! whole or not at all.

use std::collections::BTreeSet;

use serde_json::{Map, Value as Json};

use super::element::{self, DEFAULT_SLOT};
use super::flat::{Flat, Slot, place};
use super::text::{Mark, Text, marks_from_json};
use super::{BlockId, Page, What, check_new, complete, read};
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
    /// The ids of the elements that were inserted, one for each [`Edit::Insert`].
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

impl Edit {
    /// The names of the edits, as in the `do` of their JSON.
    pub const NAMES: [&'static str; 6] = ["insert", "replace_text", "set_marks", "set", "move", "remove"];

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
        let mut editing = Editing {
            flat: Flat::new(self),
            touched: BTreeSet::new(),
            inserted: Vec::new(),
        };
        for (number, edit) in edits {
            editing
                .apply(edit, rng)
                .map_err(|error| numbered(*number, count, error))?;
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

struct Editing {
    flat: Flat,
    touched: BTreeSet<(BlockId, What)>,
    inserted: Vec<BlockId>,
}

impl Editing {
    fn apply(&mut self, edit: &Edit, rng: &impl Rng) -> Result<()> {
        match edit {
            Edit::Insert { block, at } => {
                let (slot, position) = self.find(at)?;
                let mut block = block.clone();
                complete(&mut block, rng, 1)?;
                let parent = slot.as_ref().map(|(owner, _)| {
                    let owner = &self.flat.elements[owner];
                    (owner.ty.clone(), owner.version)
                });
                let parent = parent.as_ref().map(|(ty, version)| (ty.as_str(), *version));
                let mut seen: BTreeSet<BlockId> = self.flat.elements.keys().copied().collect();
                let element = read(&block, parent, 1, &mut seen)?;
                let id = element.id;
                let family = Page { root: vec![element] };
                family.elements().try_for_each(check_new)?;
                self.flat.add(&family.root, slot.clone());
                self.flat.detach(id);
                self.put(id, slot, position);
                self.inserted.push(id);
            }
            Edit::ReplaceText { block, text, marks } => {
                self.set_text(*block, Text::new(text.clone(), marks.clone())?)?;
            }
            Edit::SetMarks { block, marks } => {
                let text = self.text(*block)?.as_str().to_owned();
                self.set_text(*block, Text::new(text, marks.clone())?)?;
            }
            Edit::Set { block, settings } => {
                let definition = self.known(*block)?;
                if let Some(name) = settings.keys().find(|name| matches!(name.as_str(), "text" | "marks")) {
                    return Err(Error::Invalid(format!(
                        "`{name}` isn't changed with `set`. Use `replace_text` or `set_marks`"
                    )));
                }
                let element = self.flat.elements.get_mut(block).ok_or_else(|| missing(*block))?;
                let mut props = element.props.clone();
                props.extend(settings.clone());
                element.props = definition.check(props)?;
                let names = settings.keys().cloned();
                self.touched.extend(names.map(|name| (*block, What::Setting(name))));
            }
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
                self.flat.detach(*block);
                // Taking it out may have moved the place.
                let (slot, position) = self.find(at)?;
                self.put(*block, slot, position);
                self.touched.insert((*block, What::Moved));
            }
            Edit::Remove { block } => {
                self.exists(*block)?;
                let family = self.flat.family(*block);
                self.flat.detach(*block);
                for id in family {
                    self.flat.elements.remove(&id);
                    self.flat
                        .places
                        .retain(|slot, _| slot.as_ref().is_none_or(|(owner, _)| *owner != id));
                    self.touched.insert((id, What::Removed));
                }
            }
        }
        Ok(())
    }

    fn exists(&self, id: BlockId) -> Result<()> {
        self.flat.elements.get(&id).map(|_| ()).ok_or_else(|| missing(id))
    }

    /// The definition of an element whose settings can change.
    fn known(&self, id: BlockId) -> Result<&'static element::Definition> {
        let element = self.flat.elements.get(&id).ok_or_else(|| missing(id))?;
        element::definition(&element.ty, element.version).ok_or_else(|| {
            Error::Invalid(format!(
                "this version doesn't know the element `{}`, so {id} can only be moved or removed",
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
