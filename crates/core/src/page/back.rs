//! Elements of an older version on a newer page, to see what became of one that went and came back, or that stands
//! somewhere else now (record 0006, decision 17).
//!
//! These pages are only for comparing. They can hold more than a page may.

use std::collections::{BTreeMap, BTreeSet};

use super::flat::{Flat, Places, places, slots};
use super::gathered::Gathered;
use super::revert::restore;
use super::{BlockId, Page, What};

/// Where every element of a page is, without what they say.
#[derive(Debug, Clone, Default)]
pub struct Arrangement(Places);

impl From<Places> for Arrangement {
    fn from(places: Places) -> Self {
        Self(places)
    }
}

impl Arrangement {
    pub(super) const fn places(&self) -> &Places {
        &self.0
    }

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
        let mut page = Gathered::of(self);
        let along = page.put(ids, had);
        (page.page(), along)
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

    /// This page with other parts of its elements: each as on the page next to it.
    pub(crate) fn with_parts(&self, parts: &[(BlockId, &What, &Self)]) -> Self {
        let mut flat = Flat::new(self);
        for (id, what, page) in parts {
            if let (Some(now), Some(before)) = (flat.elements.get_mut(id), page.get(*id)) {
                restore(now, before, what);
            }
        }
        Self { root: flat.take(&None) }
    }
}

/// Put each of `ids`, which are nowhere in `now`, next to the ones it is next to in `before`: after the nearest one before
/// it that is there, or else before the nearest one after it.
pub(super) fn put_in_place(now: &mut Places, before: &Places, ids: &BTreeSet<BlockId>) {
    for (slot, around) in before {
        if !around.iter().any(|id| ids.contains(id)) {
            continue;
        }
        let inside = now.entry(slot.clone()).or_default();
        let here: BTreeSet<BlockId> = inside.iter().copied().collect();
        // Those that come after each one, and those that come before the first one.
        let mut after: BTreeMap<BlockId, Vec<BlockId>> = BTreeMap::new();
        let (mut first, mut coming) = (None, Vec::new());
        let mut last = None;
        for id in around {
            if ids.contains(id) {
                match last {
                    Some(last) => after.entry(last).or_default().push(*id),
                    None => coming.push(*id),
                }
            } else if here.contains(id) {
                first = first.or(Some(*id));
                last = Some(*id);
            }
        }
        let mut all = Vec::with_capacity(inside.len() + ids.len());
        for id in inside.iter() {
            if first == Some(*id) {
                all.append(&mut coming);
            }
            all.push(*id);
            all.extend(after.remove(id).into_iter().flatten());
        }
        all.append(&mut coming);
        *inside = all;
    }
}
