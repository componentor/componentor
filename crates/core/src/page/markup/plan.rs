//! From one page to another, as the edits that somebody could have made.

use std::collections::BTreeMap;

use serde_json::{Map, Value as Json, json};

use super::matching::copies;
use super::write::tag;
use crate::page::element::DEFAULT_SLOT;
use crate::page::flat::{Places, Slot, places};
use crate::page::{At, BlockId, Edit, Element, Page, check_new, style};
use crate::{Error, Result};

/// The edits that make `old` into `new`. `about` says where in the text an element is that something is wrong with.
pub(super) fn edits(old: &Page, new: &Page, about: &dyn Fn(BlockId, &Error) -> Error) -> Result<Vec<Edit>> {
    let copies = copies(old, new);
    let is_copied = |id: &BlockId| copies.values().any(|copied| copied == id);
    let mut planning = Planning {
        order: old.elements().map(|element| element.id).filter(is_copied).collect(),
        was: old.elements().map(|element| (element.id, element)).collect(),
        is: new.elements().map(|element| (element.id, element)).collect(),
        places: places(old),
        edits: Vec::new(),
        last: Vec::new(),
        page: new,
        copies,
        about,
    };
    planning.copy();
    planning.gone(&old.root, false, true);
    planning.place(&new.root, &None)?;
    planning.contents()?;
    planning.edits.append(&mut planning.last);
    Ok(planning.edits)
}

struct Planning<'a> {
    was: BTreeMap<BlockId, &'a Element>,
    is: BTreeMap<BlockId, &'a Element>,
    /// Where the old ones are after the edits so far. Empty where something was taken away with what it was in.
    places: Places,
    edits: Vec<Edit>,
    /// What can only go when what is inside it has been moved out.
    last: Vec<Edit>,
    page: &'a Page,
    /// The new ones that are copies of old ones, which stand beside those from the start.
    copies: BTreeMap<BlockId, BlockId>,
    /// The old ones that are copied, each before those inside it.
    order: Vec<BlockId>,
    about: &'a dyn Fn(BlockId, &Error) -> Error,
}

impl Planning<'_> {
    /// Copy what can only be copied, before anything has changed in it.
    fn copy(&mut self) {
        // One that is inside another is copied after it, so that its copy isn't copied too.
        let copies = self.order.iter().flat_map(|block| {
            let of_this = self.copies.iter().filter(move |(_, copied)| *copied == block);
            of_this.map(|(copy, block)| (*copy, *block))
        });
        for (copy, block) in copies {
            self.edits.push(Edit::Duplicate {
                block,
                copy: Some(copy),
            });
            for inside in self.places.values_mut() {
                if let Some(position) = inside.iter().position(|other| *other == block) {
                    inside.insert(position + 1, copy);
                }
            }
        }
    }

    /// Take away what isn't there any more. First, so that a page at its limit has room for what comes instead.
    fn gone(&mut self, elements: &[Element], is_in_one: bool, can_be_empty: bool) {
        for element in elements {
            let is_gone = !self.is.contains_key(&element.id);
            if is_gone && !is_in_one {
                let edit = Edit::Remove { block: element.id };
                if can_be_empty && self.holds_none(element) {
                    self.take_out(element.id);
                    self.edits.push(edit);
                    continue;
                }
                self.last.push(edit);
            }
            for (name, inside) in &element.slots {
                // What comes instead can only be put beside something in the other slots.
                self.gone(inside, is_gone, name == DEFAULT_SLOT);
            }
        }
    }

    fn holds_none(&self, element: &Element) -> bool {
        element
            .children()
            .all(|child| !self.is.contains_key(&child.id) && self.holds_none(child))
    }

    fn take_out(&mut self, id: BlockId) {
        self.places
            .values_mut()
            .for_each(|inside| inside.retain(|other| *other != id));
    }

    /// Put the elements of one place in their order, and then those inside them.
    fn place(&mut self, elements: &[Element], slot: &Slot) -> Result<()> {
        let here = self.places.get(slot).cloned().unwrap_or_default();
        let stay = in_order(elements, &here);
        for (index, element) in elements.iter().enumerate() {
            let id = element.id;
            if stay.contains(&id) {
                continue;
            }
            let at = match index.checked_sub(1) {
                Some(before) => At::After(elements[before].id),
                None => self.start(slot, id)?,
            };
            if self.was.contains_key(&id) || self.copies.contains_key(&id) {
                self.take_out(id);
                self.edits.push(Edit::Move { block: id, at });
            } else {
                let block = self.new_one(element)?;
                self.edits.push(Edit::Insert { block, at });
            }
            let here = self.places.entry(slot.clone()).or_default();
            let before = index.checked_sub(1).map(|before| elements[before].id);
            let position = before.and_then(|before| here.iter().position(|other| *other == before));
            here.insert(position.map_or(0, |position| position + 1), id);
        }
        for element in elements
            .iter()
            .filter(|element| !self.copies.contains_key(&element.id))
            .collect::<Vec<_>>()
        {
            for (name, inside) in &element.slots {
                self.place(inside, &Some((element.id, name.clone())))?;
            }
        }
        Ok(())
    }

    fn start(&self, slot: &Slot, id: BlockId) -> Result<At> {
        match slot {
            None => Ok(At::StartOf(None)),
            Some((owner, name)) if name == DEFAULT_SLOT => Ok(At::StartOf(Some(*owner))),
            Some((_, name)) => match self.places.get(slot).and_then(|here| here.first()) {
                Some(first) => Ok(At::Before(*first)),
                None => Err((self.about)(
                    id,
                    &Error::Invalid(format!(
                        "the slot `{name}` gets something new when all that was in it has gone. Save the new first, and then move the rest"
                    )),
                )),
            },
        }
    }

    /// A new element with the new ones inside it. Those that were there already are moved into it afterwards.
    fn new_one(&mut self, element: &Element) -> Result<Json> {
        if element.definition().is_none() {
            return Err(self.unknown(element));
        }
        check_new(&mut element.bare(), self.page.set()).map_err(|error| (self.about)(element.id, &error))?;
        let mut json = element.bare().to_json();
        for (name, inside) in &element.slots {
            let is_here = |id| self.was.contains_key(id) || self.copies.contains_key(id);
            let new: Vec<&Element> = inside.iter().filter(|one| !is_here(&one.id)).collect();
            let ids = new.iter().map(|one| one.id).collect();
            self.places.insert(Some((element.id, name.clone())), ids);
            let new = new
                .into_iter()
                .map(|one| self.new_one(one))
                .collect::<Result<Vec<_>>>()?;
            if !new.is_empty() {
                json["slots"][name] = new.into();
            }
        }
        Ok(json)
    }

    fn unknown(&self, element: &Element) -> Error {
        let message = format!(
            "this site doesn't have `<{}>` in version {}, so one can only be copied as it is, moved or removed. Keep its `id`",
            tag(&element.ty),
            element.version
        );
        (self.about)(element.id, &Error::Invalid(message))
    }

    /// What is said in the elements that were there already.
    fn contents(&mut self) -> Result<()> {
        for is in self.page.elements() {
            let Some(was) = self.was.get(&is.id) else { continue };
            if is.props == was.props && is.style == was.style {
                continue;
            }
            let Some(definition) = is.definition() else {
                return Err(self.unknown(is));
            };
            let is_text = |name: &str| definition.has_text() && matches!(name, "text" | "marks");
            if definition.has_text()
                && ["text", "marks"]
                    .iter()
                    .any(|name| is.props.get(*name) != was.props.get(*name))
                && let Some(text) = is.text()
            {
                let (block, marks) = (is.id, text.marks().to_vec());
                self.edits.push(if was.props.get("text") == is.props.get("text") {
                    Edit::SetMarks { block, marks }
                } else {
                    let text = text.as_str().to_owned();
                    Edit::ReplaceText { block, text, marks }
                });
            }
            let settings = is
                .props
                .iter()
                .filter(|(name, value)| !is_text(name) && was.props.get(*name) != Some(value));
            let settings: Map<String, Json> = settings.map(|(name, value)| (name.clone(), value.clone())).collect();
            if !settings.is_empty() {
                self.edits.push(Edit::Set { block: is.id, settings });
            }
            let mut names: Vec<String> = style::names(&is.style).chain(style::names(&was.style)).collect();
            names.sort();
            names.dedup();
            let mut changed = json!({});
            for name in names
                .iter()
                .filter(|name| style::get(&is.style, name) != style::get(&was.style, name))
            {
                let value = style::get(&is.style, name).cloned().unwrap_or_default();
                let one = match name.split_once('.') {
                    Some((width, property)) => json!({ width: { property: value } }),
                    None => json!({ name.as_str(): value }),
                };
                let mut after = was.style.clone();
                style::change(definition, &mut after, one.as_object().unwrap_or(&Map::new()))
                    .map_err(|error| (self.about)(is.id, &error))?;
                // The same can be written in several ways, such as a color in capitals.
                if style::get(&after, name) != style::get(&was.style, name) {
                    match name.split_once('.') {
                        Some((width, property)) => changed[width][property] = value,
                        None => changed[name.as_str()] = value,
                    }
                }
            }
            if let Json::Object(style) = changed
                && !style.is_empty()
            {
                self.edits.push(Edit::SetStyle { block: is.id, style });
            }
        }
        Ok(())
    }
}

/// The elements that are in this place already and don't need to move: as many as can stay.
fn in_order(elements: &[Element], here: &[BlockId]) -> Vec<BlockId> {
    let positions: BTreeMap<_, _> = here.iter().enumerate().map(|(position, id)| (*id, position)).collect();
    let there: Vec<(BlockId, usize)> = elements
        .iter()
        .filter_map(|element| Some((element.id, *positions.get(&element.id)?)))
        .collect();
    // The longest row where each stands after the one before.
    let mut longest: Vec<(usize, Option<usize>)> = Vec::with_capacity(there.len());
    for (index, (_, position)) in there.iter().enumerate() {
        let before = (0..index).filter(|other| there[*other].1 < *position);
        let before = before.max_by_key(|other| longest[*other].0);
        longest.push((before.map_or(1, |before| longest[before].0 + 1), before));
    }
    let mut next = (0..there.len()).max_by_key(|index| longest[*index].0);
    let mut stay = Vec::new();
    while let Some(index) = next {
        stay.push(there[index].0);
        next = longest[index].1;
    }
    stay
}
