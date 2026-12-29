//! A page as a list of elements and who is inside whom, which is easier to change than a tree.

use std::collections::{BTreeMap, BTreeSet};

use super::{BlockId, Element, Elements, MAX_DEPTH, Page, element};
use crate::Result;

/// A place that holds elements: the page itself, or a slot of an element.
pub(super) type Slot = Option<(BlockId, String)>;

/// The elements of each place, in order. Empty places may be here, and mean nothing.
pub(super) type Places = BTreeMap<Slot, Vec<BlockId>>;

/// The most levels that a page made from here has. A page that may be saved has far fewer ([`MAX_DEPTH`]). What is only
/// for comparing puts together elements from many versions, and can have more. Everything that walks a page goes one
/// call deeper for each level, and a full stack ends the program. So no page has more than this, whatever it was made from.
pub(super) const MOST_LEVELS: usize = 5 * MAX_DEPTH;

/// The places of `page`, without a copy of the elements.
pub(super) fn places(page: &Page) -> Places {
    fn add(places: &mut Places, elements: &[Element], slot: Slot) {
        for element in elements {
            for (name, inside) in &element.slots {
                add(places, inside, Some((element.id, name.clone())));
            }
        }
        places.insert(slot, elements.iter().map(|element| element.id).collect());
    }
    let mut places = Places::new();
    add(&mut places, &page.root, None);
    places
}

/// Where `id` is: its place, and its position there.
pub(super) fn place(places: &Places, id: BlockId) -> Option<(&Slot, usize)> {
    places.iter().find_map(|(slot, inside)| {
        let position = inside.iter().position(|other| *other == id)?;
        Some((slot, position))
    })
}

/// Where every element is.
pub(super) fn slots(places: &Places) -> BTreeMap<BlockId, &Slot> {
    let places = places.iter();
    places
        .flat_map(|(slot, inside)| inside.iter().map(move |id| (*id, slot)))
        .collect()
}

#[derive(Debug, Clone)]
pub(super) struct Flat {
    /// Every element, without what is inside it.
    pub elements: BTreeMap<BlockId, Element>,
    pub places: Places,
    /// The set that the page was read with.
    pub set: Elements,
}

impl Flat {
    pub fn new(page: &Page) -> Self {
        let mut flat = Self {
            elements: BTreeMap::new(),
            places: Places::new(),
            set: page.elements.clone(),
        };
        flat.add(&page.root, None);
        flat
    }

    /// Take in `elements` and everything inside them, at the end of `slot`.
    pub fn add(&mut self, elements: &[Element], slot: Slot) {
        let ids = elements.iter().map(|element| element.id);
        self.places.entry(slot).or_default().extend(ids);
        for element in elements {
            for (name, inside) in &element.slots {
                self.add(inside, Some((element.id, name.clone())));
            }
            self.elements.insert(element.id, element.bare());
        }
    }

    /// `id` and everything inside it.
    pub fn family(&self, id: BlockId) -> Vec<BlockId> {
        let mut family = vec![id];
        let mut next = 0;
        while let Some(&parent) = family.get(next) {
            family.extend(self.inside(parent).flat_map(|(_, inside)| inside));
            next += 1;
        }
        family
    }

    /// The slots of `id` that have something in them, by name.
    pub fn inside(&self, id: BlockId) -> impl Iterator<Item = (&str, &Vec<BlockId>)> {
        let slots = self.places.range(Some((id, String::new()))..);
        slots.map_while(move |(slot, inside)| match slot {
            Some((owner, name)) if *owner == id => Some((name.as_str(), inside)),
            _ => None,
        })
    }

    /// Forget the places in `id`, which is gone.
    pub fn empty(&mut self, id: BlockId) {
        let names: Vec<_> = self.inside(id).map(|(name, _)| name.to_owned()).collect();
        for name in names {
            self.places.remove(&Some((id, name)));
        }
    }

    /// Take `id` out of its place. What is inside it stays with it.
    pub fn detach(&mut self, id: BlockId) {
        for inside in self.places.values_mut() {
            inside.retain(|other| *other != id);
        }
    }

    /// How many levels `id` and what is inside it take.
    pub fn height(&self, id: BlockId) -> usize {
        let mut level = vec![id];
        let mut height = 0;
        while !level.is_empty() {
            height += 1;
            level = level
                .iter()
                .flat_map(|id| self.inside(*id).flat_map(|(_, inside)| inside.iter().copied()))
                .collect();
        }
        height
    }

    /// How many levels are around what is in `slot`.
    pub fn depth(&self, slot: &Slot) -> usize {
        let mut depth = 0;
        let mut around = slot.as_ref().map(|(owner, _)| *owner);
        while let Some(owner) = around {
            depth += 1;
            around = place(&self.places, owner).and_then(|(slot, _)| slot.as_ref().map(|(owner, _)| *owner));
        }
        depth
    }

    /// The same for all of `ids`.
    pub fn detach_all(&mut self, ids: &BTreeSet<BlockId>) {
        for inside in self.places.values_mut() {
            inside.retain(|id| !ids.contains(id));
        }
    }

    /// The page, checked as any other. `None` when some elements are in a circle or in one that is gone, so
    /// that the page doesn't reach them.
    pub fn build(mut self) -> Result<Option<Page>> {
        let count = self.elements.len();
        // One that is too deep doesn't have all of them either, and says so.
        let page = self.take_page().checked()?;
        Ok((page.elements().count() == count).then_some(page))
    }

    /// The same, for a page that more is done to before it's one that may be.
    pub fn build_unchecked(mut self) -> Option<Page> {
        let count = self.elements.len();
        let page = self.take_page();
        (page.elements().count() == count).then_some(page)
    }

    /// What is on the page itself, with everything inside it, taken out of here.
    pub fn take_page(&mut self) -> Page {
        Page {
            root: self.take(&None, 1),
            elements: self.set.clone(),
        }
    }

    /// The elements in `slot`, with everything inside them, taken out of here. What is deeper than any page stays here.
    fn take(&mut self, slot: &Slot, level: usize) -> Vec<Element> {
        if level > MOST_LEVELS {
            return Vec::new();
        }
        let ids = self.places.remove(slot).unwrap_or_default();
        let mut elements = Vec::with_capacity(ids.len());
        for id in ids {
            let Some(mut element) = self.elements.remove(&id) else {
                continue;
            };
            let names: Vec<_> = self.inside(id).map(|(name, _)| name.to_owned()).collect();
            for name in names {
                let inside = self.take(&Some((id, name.clone())), level + 1);
                if !inside.is_empty() {
                    element.slots.insert(name, inside);
                }
            }
            elements.push(element);
        }
        elements
    }

    /// Check that `id` may be in `slot`.
    pub fn check_place(&self, id: BlockId, slot: &Slot) -> Result<()> {
        let element = &self.elements[&id];
        let parent = slot.as_ref().map(|(owner, _)| {
            let owner = &self.elements[owner];
            (owner.ty.as_str(), owner.definition())
        });
        element::check_place(&element.ty, element.definition(), parent)
    }
}
