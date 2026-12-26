//! Elements of an older version on a newer page, to see what became of one that went and came back, or that stands
//! somewhere else now (record 0006, decision 17).
//!
//! These pages are only for comparing. They can hold more than a page may.

use std::collections::{BTreeMap, BTreeSet};

use super::flat::{Flat, Places, places, slots};
use super::revert::restore;
use super::{BlockId, Page, Text, What};

/// Where every element of a page is, without what they say.
#[derive(Debug, Clone, Default)]
pub struct Arrangement(Places);

impl Arrangement {
    pub(crate) fn has(&self, id: BlockId) -> bool {
        self.0.values().any(|inside| inside.contains(&id))
    }

    /// What each element is directly inside. The ones on the page itself aren't in it.
    pub(crate) fn holders(&self) -> BTreeMap<BlockId, BlockId> {
        let held = slots(&self.0).into_iter();
        held.filter_map(|(id, slot)| slot.as_ref().map(|(owner, _)| (id, *owner)))
            .collect()
    }
}

impl Page {
    /// Where everything is.
    pub(crate) fn arrangement(&self) -> Arrangement {
        Arrangement(places(self))
    }

    /// This page with each of `ids` as it is on the page next to it, and where it is in `had`. One that isn't there,
    /// or in something that is nowhere, is where it is on that page. One that is here already is only moved.
    ///
    /// Something that such an element was inside, and that isn't here, comes along. Those are the second part.
    pub(crate) fn with_from(&self, ids: &[(BlockId, &Self)], had: &Arrangement) -> (Self, BTreeSet<BlockId>) {
        let mut flat = Flat::new(self);
        let wanted: BTreeSet<BlockId> = ids.iter().map(|(id, _)| *id).collect();
        let had_slots = slots(&had.0);
        let mut placed: BTreeSet<BlockId> = BTreeSet::new();
        // Several often come from one page.
        let mut sources: Vec<(&Self, Vec<BlockId>)> = Vec::new();
        flat.detach_all(&wanted);
        for (id, page) in ids {
            match had_slots.get(id) {
                Some(Some((owner, _))) if !flat.elements.contains_key(owner) && !wanted.contains(owner) => {}
                Some(_) => drop(placed.insert(*id)),
                None => {}
            }
            match sources.iter_mut().find(|(source, _)| std::ptr::eq(*source, *page)) {
                Some((_, ids)) => ids.push(*id),
                None => sources.push((page, vec![*id])),
            }
        }
        let mut along = BTreeSet::new();
        let mut others = Vec::new();
        for (page, ids) in sources {
            let here = places(page);
            let slots = slots(&here);
            let mut coming: BTreeSet<BlockId> = ids.into_iter().collect();
            let mut waiting: Vec<BlockId> = coming.difference(&placed).copied().collect();
            while let Some(id) = waiting.pop() {
                if let Some(Some((owner, _))) = slots.get(&id)
                    && !flat.elements.contains_key(owner)
                    && !wanted.contains(owner)
                    && coming.insert(*owner)
                {
                    along.insert(*owner);
                    waiting.push(*owner);
                }
            }
            for element in page.elements().filter(|element| coming.contains(&element.id)) {
                flat.elements.entry(element.id).or_insert_with(|| element.bare());
            }
            coming.retain(|id| !placed.contains(id));
            others.push((here, coming));
        }
        put_in_place(&mut flat.places, &had.0, &placed);
        for (here, coming) in others {
            put_in_place(&mut flat.places, &here, &coming);
        }
        let root = flat.take(&None);
        (Self { root }, along)
    }

    /// This page with each of `ids` where it is in `had`, next to the ones it was next to there. What isn't in `had`, or
    /// belongs in something that isn't here, stays where it is.
    pub(crate) fn arranged(&self, ids: &BTreeSet<BlockId>, had: &Arrangement) -> Self {
        let mut flat = Flat::new(self);
        let count = flat.elements.len();
        let had_slots = slots(&had.0);
        let is_here = |id: &BlockId| match had_slots.get(id) {
            Some(Some((owner, _))) => flat.elements.contains_key(owner),
            slot => slot.is_some(),
        };
        let ids: BTreeSet<BlockId> = ids
            .iter()
            .copied()
            .filter(|id| flat.elements.contains_key(id) && is_here(id))
            .collect();
        flat.detach_all(&ids);
        put_in_place(&mut flat.places, &had.0, &ids);
        let page = Self { root: flat.take(&None) };
        // What isn't moved with them can hold them, and would be in a circle then.
        if page.elements().count() == count {
            page
        } else {
            self.clone()
        }
    }

    /// This page without `ids`, except those that hold something else.
    pub(crate) fn without(&self, ids: &BTreeSet<BlockId>) -> Self {
        let mut flat = Flat::new(self);
        // What is inside others goes first, which can leave those empty.
        let inside_first: Vec<BlockId> = self.elements().map(|one| one.id).collect();
        for id in inside_first.iter().rev().filter(|id| ids.contains(id)) {
            if flat.inside(*id).all(|(_, inside)| inside.is_empty()) {
                flat.detach(*id);
                flat.elements.remove(id);
            }
        }
        Self { root: flat.take(&None) }
    }

    /// This page with other parts of its elements: each as on the page next to it, or with this text.
    pub(crate) fn with_parts(&self, parts: &[(BlockId, &What, &Self)], texts: Vec<(BlockId, Text)>) -> Self {
        let mut flat = Flat::new(self);
        for (id, what, page) in parts {
            if let (Some(now), Some(before)) = (flat.elements.get_mut(id), page.get(*id)) {
                restore(now, before, what);
            }
        }
        for (id, text) in texts {
            if let Some(element) = flat.elements.get_mut(&id) {
                text.into_props(&mut element.props);
            }
        }
        Self { root: flat.take(&None) }
    }
}

/// Put each of `ids`, which are nowhere in `now`, next to the ones it is next to in `before`.
pub(super) fn put_in_place(now: &mut Places, before: &Places, ids: &BTreeSet<BlockId>) {
    for (slot, around) in before {
        for (index, id) in around.iter().enumerate().filter(|(_, id)| ids.contains(id)) {
            let inside = now.entry(slot.clone()).or_default();
            let find = |other: &BlockId| inside.iter().position(|here| here == other);
            let position = around[..index]
                .iter()
                .rev()
                .find_map(find)
                .map(|position| position + 1)
                .or_else(|| around[index + 1..].iter().find_map(find))
                .unwrap_or(inside.len());
            inside.insert(position, *id);
        }
    }
}
