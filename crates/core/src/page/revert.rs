//! Taking one change back while keeping what others did since (record 0006, decision 18).

use std::collections::{BTreeMap, BTreeSet};

use super::back::put_in_place;
use super::compare::{changed, moved, part};
use super::flat::{Flat, Slot, slots};
use super::{BlockId, Element, Page, What, style};
use crate::Result;

impl Page {
    /// This page without the change that turned `before` into `after`.
    ///
    /// What the change touched must still be as it left it, or be back as it was before already. Otherwise
    /// someone else has changed it since: then nothing is reverted, and `Err` lists those elements.
    ///
    /// # Errors
    ///
    /// The outer error is for a result that breaks a rule of pages, such as too many elements.
    pub fn revert(&self, before: &Self, after: &Self) -> Result<std::result::Result<Self, Vec<(BlockId, What)>>> {
        if self == after {
            return Ok(Ok(before.clone()));
        }
        self.revert_only(before, after, &|_, _| true)
            .map_or_else(|clashes| Ok(Err(clashes)), |page| page.checked().map(Ok))
    }

    /// The same, for the parts of the change that are `wanted`. The others stay. On the way through several changes a
    /// page can break rules, such as a heading that has no level yet, so check the last one.
    pub(crate) fn revert_only(
        &self,
        before: &Self,
        after: &Self,
        wanted: &dyn Fn(BlockId, &What) -> bool,
    ) -> std::result::Result<Self, Vec<(BlockId, What)>> {
        let mut reverting = Reverting {
            wanted,
            before: Flat::new(before),
            after: Flat::new(after),
            now: Flat::new(self),
            clashes: BTreeSet::new(),
            place: BTreeSet::new(),
        };
        reverting.contents();
        reverting.added_and_removed();
        reverting.moves();
        if reverting.clashes.is_empty() {
            reverting.put_in_place();
        }
        let Reverting {
            now, clashes, place, ..
        } = reverting;
        if !clashes.is_empty() {
            return Err(clashes.into_iter().collect());
        }
        // Two moves together can put an element inside itself.
        now.build_unchecked()
            .ok_or_else(|| place.into_iter().map(|id| (id, What::Moved)).collect())
    }
}

struct Reverting<'a> {
    /// Which parts of the change to revert.
    wanted: &'a dyn Fn(BlockId, &What) -> bool,
    before: Flat,
    after: Flat,
    now: Flat,
    clashes: BTreeSet<(BlockId, What)>,
    /// The elements that go to the place they had before.
    place: BTreeSet<BlockId>,
}

impl Reverting<'_> {
    fn clash(&mut self, id: BlockId, what: What) {
        self.clashes.insert((id, what));
    }

    /// Texts and settings of the elements in both.
    fn contents(&mut self) {
        for (id, before) in &self.before.elements {
            let Some(after) = self.after.elements.get(id) else {
                continue;
            };
            for what in changed(before, after)
                .into_iter()
                .filter(|what| (self.wanted)(*id, what))
            {
                let was = part(before, &what);
                match self.now.elements.get_mut(id) {
                    Some(now) if part(now, &what) == part(after, &what) => {
                        restore(now, before, &what);
                        let is_type = matches!(&what, What::Setting(name) if name == "style") && before.ty != after.ty;
                        if is_type && !with_its_type(now, before, after, &|what| (self.wanted)(*id, what)) {
                            self.clashes.insert((*id, What::Text));
                        }
                    }
                    Some(now) if part(now, &what) == was => {}
                    _ => drop(self.clashes.insert((*id, what))),
                }
            }
        }
    }

    fn added_and_removed(&mut self) {
        let added = self.only_in(&self.after, &self.before, &What::Added);
        let moved_since = moved(&self.after.places, &self.now.places);
        // What the change moved into something new goes back to where it was.
        let mut leaving = moved(&self.before.places, &self.after.places);
        leaving.retain(|id| (self.wanted)(*id, &What::Moved) && !moved_since.contains(id));
        for id in &added {
            let Some(now) = self.now.elements.get(id) else {
                continue; // It's gone already.
            };
            // Of two that changed places since, only one has moved, and it can be either. So where this is only counts
            // when its place is wanted too.
            let is_moved = moved_since.contains(id) && (self.wanted)(*id, &What::Moved);
            let touched = is_moved || !changed(&self.after.elements[id], now).is_empty();
            // Something of someone else's inside it would go too.
            let holds_more = self.now.inside(*id).any(|(_, inside)| {
                inside
                    .iter()
                    .any(|child| !added.contains(child) && !leaving.contains(child))
            });
            if touched || holds_more {
                self.clash(*id, What::Added);
            }
        }
        for id in &added {
            self.now.detach(*id);
            self.now.elements.remove(id);
        }

        let removed = self.only_in(&self.before, &self.after, &What::Removed);
        for id in &removed {
            let before = self.before.elements[id].clone();
            match self.now.elements.get(id) {
                // Someone has brought it back already.
                Some(now) if *now == before => {}
                Some(_) => self.clash(*id, What::Removed),
                None => {
                    self.now.elements.insert(*id, before);
                    self.place.insert(*id);
                }
            }
        }
    }

    fn only_in(&self, one: &Flat, other: &Flat, what: &What) -> BTreeSet<BlockId> {
        let ids = one.elements.keys().copied();
        ids.filter(|id| !other.elements.contains_key(id) && (self.wanted)(*id, what))
            .collect()
    }

    fn moves(&mut self) {
        let since = moved(&self.after.places, &self.now.places);
        let from_before = moved(&self.before.places, &self.now.places);
        for id in moved(&self.before.places, &self.after.places) {
            if !(self.wanted)(id, &What::Moved) {
                continue;
            }
            if !self.now.elements.contains_key(&id) {
                self.clash(id, What::Moved);
            } else if !since.contains(&id) {
                self.place.insert(id);
            } else if from_before.contains(&id) {
                self.clash(id, What::Moved);
            }
        }
        // What an element was inside must be there to take it back.
        let slots: BTreeMap<BlockId, Slot> = slots(&self.before.places)
            .into_iter()
            .map(|(id, slot)| (id, slot.clone()))
            .collect();
        for id in self.place.clone() {
            if let Some((owner, _)) = &slots[&id]
                && !self.now.elements.contains_key(owner)
            {
                self.clash(id, What::Moved);
            }
        }
    }

    /// Put each element back next to the ones it was next to.
    fn put_in_place(&mut self) {
        for id in &self.place {
            self.now.detach(*id);
        }
        put_in_place(&mut self.now.places, &self.before.places, &self.place);
    }
}

/// Settings that came or went with the type of an element do so again when it goes back, also when they aren't wanted
/// for themselves: a paragraph has no level, whoever chose it. `false` when a text would go that someone has written
/// since.
fn with_its_type(now: &mut Element, before: &Element, after: &Element, wanted: &dyn Fn(&What) -> bool) -> bool {
    let one_has = |name: &str| before.props.contains_key(name) != after.props.contains_key(name);
    for name in before.props.keys().chain(after.props.keys()) {
        if !matches!(name.as_str(), "text" | "marks") && one_has(name) && !wanted(&What::Setting(name.clone())) {
            put(now, before, name);
        }
    }
    if one_has("text") && !wanted(&What::Text) {
        if part(now, &What::Text) != part(after, &What::Text) {
            return false;
        }
        restore(now, before, &What::Text);
    }
    true
}

pub(super) fn restore(now: &mut Element, before: &Element, what: &What) {
    match what {
        What::Setting(name) if name == "style" => {
            now.known = before.known.clone();
            now.ty.clone_from(&before.ty);
            now.version = before.version;
        }
        What::Setting(name) => put(now, before, name),
        What::Style(name) => style::put(&mut now.style, name, style::get(&before.style, name).cloned()),
        What::Text => {
            put(now, before, "text");
            put(now, before, "marks");
        }
        What::Added | What::Removed | What::Moved => {}
    }
}

fn put(now: &mut Element, before: &Element, name: &str) {
    match before.props.get(name) {
        Some(value) => drop(now.props.insert(name.to_owned(), value.clone())),
        None => drop(now.props.remove(name)),
    }
    now.settle_version();
}
