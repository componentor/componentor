//! A page that elements come to over and over, while few or none of them leave it: everything that was ever on an entry.
//!
//! It says the same as doing it with [`Page::with_from`] and [`Page::without`], but the work is as much as what comes and
//! goes. Those put the whole page together again each time, and a page that is replaced a hundred times is a hundred
//! pages long by then.

use std::collections::{BTreeMap, BTreeSet};

use super::back::Arrangement;
use super::flat::{Flat, MOST_LEVELS, Places, Slot, places, slots};
use super::{BlockId, Element, Elements, Page};

/// Where an element is.
#[derive(Debug, Clone)]
struct Stand {
    slot: Slot,
    before: Option<BlockId>,
    after: Option<BlockId>,
}

/// Such a page. Every element in it is somewhere on the page, as on any other.
#[derive(Debug, Clone)]
pub struct Gathered {
    /// Every element, without what is inside it.
    elements: BTreeMap<BlockId, Element>,
    stands: BTreeMap<BlockId, Stand>,
    /// The first and the last element of each place that has any.
    ends: BTreeMap<Slot, (BlockId, BlockId)>,
    /// The set that the page was read with.
    set: Elements,
}

impl Gathered {
    pub(crate) fn of(page: &Page) -> Self {
        let Flat { elements, places, set } = Flat::new(page);
        let mut gathered = Self {
            elements,
            stands: BTreeMap::new(),
            ends: BTreeMap::new(),
            set,
        };
        for (slot, inside) in places {
            for id in inside {
                gathered.put_last(id, &slot);
            }
        }
        gathered
    }

    pub(crate) fn has(&self, id: BlockId) -> bool {
        self.elements.contains_key(&id)
    }

    /// What an element is directly inside. `None` also for one that isn't here.
    pub(crate) fn holder(&self, id: BlockId) -> Option<BlockId> {
        self.stands.get(&id)?.slot.as_ref().map(|(owner, _)| *owner)
    }

    /// Where everything is.
    pub(crate) fn arrangement(&self) -> Arrangement {
        Arrangement::from(self.places())
    }

    /// All of it as a page.
    pub(crate) fn page(&self) -> Page {
        let mut flat = Flat {
            elements: self.elements.clone(),
            places: self.places(),
            set: self.set.clone(),
        };
        flat.take_page()
    }

    fn places(&self) -> Places {
        let place = |(slot, (first, _)): (&Slot, &(BlockId, BlockId))| {
            let inside = std::iter::successors(Some(*first), |id| self.stands[id].after);
            (slot.clone(), inside.collect())
        };
        self.ends.iter().map(place).collect()
    }

    /// Put each of `ids` where it is on `page`, as [`Page::with_from`] does. Gives everything that may be somewhere else
    /// now, or not here any more.
    pub(crate) fn take_from(&mut self, page: &Page, ids: &BTreeSet<BlockId>) -> BTreeSet<BlockId> {
        let all: Vec<_> = ids.iter().map(|id| (*id, page)).collect();
        let along = self.put(&all, &Arrangement::default());
        let mut came: BTreeSet<BlockId> = ids.union(&along).copied().collect();
        // Something can have come inside itself, or be deeper than any page is. A page leaves that out.
        if !came.iter().all(|id| self.is_reached(*id)) {
            came.extend(self.elements.keys());
            *self = Self::of(&self.page());
        }
        came
    }

    /// Put each of `ids` as it is on the page next to it, and where it is in `had`. One that isn't there, or in something
    /// that is nowhere, is where it is on that page. One that is here already is only moved.
    ///
    /// Something that such an element was inside, and that isn't here, comes along. Those are given back.
    pub(super) fn put(&mut self, ids: &[(BlockId, &Page)], had: &Arrangement) -> BTreeSet<BlockId> {
        let wanted: BTreeSet<BlockId> = ids.iter().map(|(id, _)| *id).collect();
        let had_slots = slots(had.places());
        let mut placed: BTreeSet<BlockId> = BTreeSet::new();
        // Several often come from one page. In the order in which the pages are first said.
        let mut sources: Vec<(&Page, Vec<BlockId>)> = Vec::new();
        let mut known: BTreeMap<*const Page, usize> = BTreeMap::new();
        for id in &wanted {
            self.detach(*id);
        }
        for (id, page) in ids {
            match had_slots.get(id) {
                Some(Some((owner, _))) if !self.has(*owner) && !wanted.contains(owner) => {}
                Some(_) => drop(placed.insert(*id)),
                None => {}
            }
            let index = *known.entry(std::ptr::from_ref(*page)).or_insert(sources.len());
            match sources.get_mut(index) {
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
                    && !self.has(*owner)
                    && !wanted.contains(owner)
                    && coming.insert(*owner)
                {
                    along.insert(*owner);
                    waiting.push(*owner);
                }
            }
            for element in page.elements().filter(|element| coming.contains(&element.id)) {
                self.elements.entry(element.id).or_insert_with(|| element.bare());
            }
            coming.retain(|id| !placed.contains(id));
            others.push((here, coming));
        }
        self.put_in_place(had.places(), &placed);
        for (here, coming) in others {
            self.put_in_place(&here, &coming);
        }
        along
    }

    /// Put each of `ids`, which are nowhere here, next to the ones it is next to in `before`.
    fn put_in_place(&mut self, before: &Places, ids: &BTreeSet<BlockId>) {
        if ids.is_empty() {
            return;
        }
        for (slot, around) in before {
            // The nearest one before it that is here, which can have come just now.
            let mut last = None;
            for (index, id) in around.iter().enumerate() {
                if ids.contains(id) {
                    let next = || around[index + 1..].iter().find(|id| self.is_in(**id, slot));
                    match last {
                        Some(last) => self.put_after(*id, last),
                        None => match next().copied() {
                            Some(next) => self.put_before(*id, next),
                            None => self.put_last(*id, slot),
                        },
                    }
                } else if !self.is_in(*id, slot) {
                    continue;
                }
                last = Some(*id);
            }
        }
    }

    /// Take away each of `ids`, except those that hold something else, as [`Page::without`] does.
    pub(crate) fn remove(&mut self, ids: &BTreeSet<BlockId>) {
        // What is inside others goes first, which can leave those empty.
        let here = ids.iter().filter(|id| self.has(**id));
        let mut deepest_first: Vec<_> = here.map(|id| (self.level(*id), *id)).collect();
        deepest_first.sort_unstable_by(|one, other| other.cmp(one));
        for (_, id) in deepest_first {
            if self.inside(id).next().is_none() {
                self.detach(id);
                self.elements.remove(&id);
            }
        }
    }

    fn is_in(&self, id: BlockId, slot: &Slot) -> bool {
        self.stands.get(&id).is_some_and(|stand| stand.slot == *slot)
    }

    /// How deep an element is, or a number above [`MOST_LEVELS`] for one that is in a circle.
    fn level(&self, id: BlockId) -> usize {
        let around = std::iter::successors(Some(id), |id| self.holder(*id));
        around.take(MOST_LEVELS + 1).count()
    }

    /// Whether a page made from here has this element and everything inside it.
    fn is_reached(&self, id: BlockId) -> bool {
        let mut waiting = vec![(id, self.level(id))];
        while let Some((id, level)) = waiting.pop() {
            if level > MOST_LEVELS || !self.stands.contains_key(&id) {
                return false;
            }
            waiting.extend(self.inside(id).map(|id| (id, level + 1)));
        }
        true
    }

    /// Everything directly inside an element.
    fn inside(&self, id: BlockId) -> impl Iterator<Item = BlockId> {
        let slots = self.ends.range(Some((id, String::new()))..);
        let its = slots.take_while(move |(slot, _)| slot.as_ref().is_some_and(|(owner, _)| *owner == id));
        its.flat_map(|(_, (first, _))| std::iter::successors(Some(*first), |id| self.stands[id].after))
    }

    fn detach(&mut self, id: BlockId) {
        let Some(Stand { slot, before, after }) = self.stands.remove(&id) else {
            return;
        };
        if let Some(stand) = before.and_then(|before| self.stands.get_mut(&before)) {
            stand.after = after;
        }
        if let Some(stand) = after.and_then(|after| self.stands.get_mut(&after)) {
            stand.before = before;
        }
        match (before, after) {
            (None, None) => drop(self.ends.remove(&slot)),
            (None, Some(first)) => drop(self.ends.entry(slot).and_modify(|ends| ends.0 = first)),
            (Some(last), None) => drop(self.ends.entry(slot).and_modify(|ends| ends.1 = last)),
            (Some(_), Some(_)) => {}
        }
    }

    fn put_after(&mut self, id: BlockId, before: BlockId) {
        let Some(stand) = self.stands.get_mut(&before) else {
            return;
        };
        let (slot, after) = (stand.slot.clone(), stand.after.replace(id));
        self.stand(id, slot, Some(before), after);
    }

    fn put_before(&mut self, id: BlockId, after: BlockId) {
        let Some(stand) = self.stands.get_mut(&after) else {
            return;
        };
        let (slot, before) = (stand.slot.clone(), stand.before.replace(id));
        if let Some(stand) = before.and_then(|before| self.stands.get_mut(&before)) {
            stand.after = Some(id);
        }
        self.stand(id, slot, before, Some(after));
    }

    fn put_last(&mut self, id: BlockId, slot: &Slot) {
        match self.ends.get(slot) {
            Some((_, last)) => self.put_after(id, *last),
            None => self.stand(id, slot.clone(), None, None),
        }
    }

    /// `id` is between these two, of which the first knows it already.
    fn stand(&mut self, id: BlockId, slot: Slot, before: Option<BlockId>, after: Option<BlockId>) {
        if let Some(stand) = after.and_then(|after| self.stands.get_mut(&after)) {
            stand.before = Some(id);
        }
        let ends = self.ends.entry(slot.clone()).or_insert((id, id));
        if before.is_none() {
            ends.0 = id;
        }
        if after.is_none() {
            ends.1 = id;
        }
        self.stands.insert(id, Stand { slot, before, after });
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::collections::{BTreeMap, BTreeSet};

    use serde_json::Value as Json;

    use super::Gathered;
    use crate::page::back::Arrangement;
    use crate::page::flat::{Flat, MOST_LEVELS, Places, place, places};
    use crate::page::{BlockId, Element, Known, Page};

    /// Numbers that look random, and are the same each time.
    struct Dice(Cell<u64>);

    impl Dice {
        fn pick(&self, below: usize) -> usize {
            self.0.set(
                self.0
                    .get()
                    .wrapping_mul(0x5851_F42D_4C95_7F2D)
                    .wrapping_add(0x1405_7B7E_F767_814F),
            );
            usize::try_from(self.0.get() >> 33).unwrap() % below
        }
    }

    fn id(number: usize) -> BlockId {
        format!("a{number:09}").parse().unwrap()
    }

    fn element(number: usize, text: &str) -> Element {
        Element {
            id: id(number),
            ty: "core/paragraph".into(),
            version: 1,
            props: [("text".to_owned(), Json::from(text))].into_iter().collect(),
            style: serde_json::Map::new(),
            slots: BTreeMap::new(),
            known: Known::default(),
        }
    }

    /// Some of a few elements in any order, inside each other, as if everybody had moved them.
    fn any_page(dice: &Dice, of: usize) -> Page {
        let mut flat = Flat::new(&Page::default());
        flat.places.insert(None, Vec::new());
        let mut numbers: Vec<usize> = (0..of).collect();
        while !numbers.is_empty() {
            let number = numbers.swap_remove(dice.pick(numbers.len()));
            if dice.pick(4) == 0 {
                continue;
            }
            let there: Vec<BlockId> = flat.elements.keys().copied().collect();
            let slot = match dice.pick(3) {
                0 if !there.is_empty() => {
                    let slot = ["default", "aside"][dice.pick(2)];
                    Some((there[dice.pick(there.len())], slot.to_owned()))
                }
                _ => None,
            };
            let inside = flat.places.entry(slot).or_default();
            inside.insert(dice.pick(inside.len() + 1), id(number));
            flat.elements
                .insert(id(number), element(number, &dice.pick(99).to_string()));
        }
        flat.take_page()
    }

    /// Put each of `ids` next to its neighbour, one at a time, as it was done before pages were gathered.
    fn put_one_by_one(now: &mut Places, before: &Places, ids: &BTreeSet<BlockId>) {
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

    /// The whole page put together again, for elements that all come from `page` and are where they are there.
    fn put_together(now: &Page, page: &Page, ids: &BTreeSet<BlockId>) -> Page {
        let mut flat = Flat::new(now);
        flat.detach_all(ids);
        let here = places(page);
        let mut coming = ids.clone();
        let mut waiting: Vec<BlockId> = ids.iter().copied().collect();
        while let Some(id) = waiting.pop() {
            if let Some((Some((owner, _)), _)) = place(&here, id)
                && !flat.elements.contains_key(owner)
                && coming.insert(*owner)
            {
                waiting.push(*owner);
            }
        }
        for element in page.elements().filter(|element| coming.contains(&element.id)) {
            flat.elements.entry(element.id).or_insert_with(|| element.bare());
        }
        put_one_by_one(&mut flat.places, &here, &coming);
        flat.take_page()
    }

    fn some_of(dice: &Dice, page: &Page, one_in: usize) -> BTreeSet<BlockId> {
        let ids = page.elements().map(|element| element.id);
        ids.filter(|_| dice.pick(one_in) == 0).collect()
    }

    #[test]
    fn it_is_the_page_put_together_again_each_time() {
        let mut circles = 0;
        for seed in 0..400 {
            let dice = Dice(Cell::new(seed * 7_919 + 1));
            let of = [4, 9, 25][dice.pick(3)];
            let mut page = any_page(&dice, of);
            let mut gathered = Gathered::of(&page);
            for _ in 0..12 {
                let next = any_page(&dice, of);
                let one_in = [1, 2, 5][dice.pick(3)];
                let ids = some_of(&dice, &next, one_in);
                let before = page.elements().count();
                page = put_together(&page, &next, &ids);
                circles += usize::from(page.elements().count() < before);
                gathered.take_from(&next, &ids);
                assert_eq!(gathered.page(), page, "seed {seed}");
                let gone = some_of(&dice, &page, 4);
                page = page.without(&gone);
                gathered.remove(&gone);
                assert_eq!(gathered.page(), page, "seed {seed}");
                let there: BTreeSet<_> = page.elements().map(|element| element.id).collect();
                assert_eq!(gathered.places(), places_with_any(&page));
                let holders = page.holders();
                for number in 0..of {
                    assert_eq!(gathered.has(id(number)), there.contains(&id(number)));
                    assert_eq!(gathered.holder(id(number)), holders.get(&id(number)).copied());
                }
            }
        }
        assert!(circles > 20, "only {circles} had something inside itself");
    }

    /// Where everything is, without places that have nothing.
    fn places_with_any(page: &Page) -> Places {
        let mut places = places(page);
        places.retain(|_, inside| !inside.is_empty());
        places
    }

    /// Elements that go inside each other from both ends can be deeper than any page.
    #[test]
    fn what_is_too_deep_is_left_out_as_from_any_page() {
        let inside_each_other = |numbers: std::ops::Range<usize>| {
            let mut root: Vec<Element> = Vec::new();
            for number in numbers.rev() {
                let mut around = element(number, "");
                if !root.is_empty() {
                    around.slots.insert("default".into(), std::mem::take(&mut root));
                }
                root = vec![around];
            }
            Page {
                root,
                ..Page::default()
            }
        };
        let mut page = inside_each_other(0..MOST_LEVELS - 2);
        let mut gathered = Gathered::of(&page);
        let next = inside_each_other(MOST_LEVELS - 3..MOST_LEVELS + 4);
        let ids: BTreeSet<_> = (MOST_LEVELS - 2..MOST_LEVELS + 4).map(id).collect();
        page = put_together(&page, &next, &ids);
        gathered.take_from(&next, &ids);
        assert_eq!(gathered.page(), page);
        assert_eq!(page.elements().count(), MOST_LEVELS);
        assert!(!gathered.has(id(MOST_LEVELS + 3)));
    }

    /// Many at once from several pages are where one after the other would be.
    #[test]
    fn a_page_with_elements_from_others_has_each_next_to_its_neighbours() {
        for seed in 0..400 {
            let dice = Dice(Cell::new(seed * 104_729 + 5));
            let (now, before) = (any_page(&dice, 20), any_page(&dice, 20));
            let ids = some_of(&dice, &before, 2);
            let mut flat = Flat::new(&now);
            flat.detach_all(&ids);
            let (mut one_by_one, mut at_once) = (flat.places.clone(), flat.places);
            put_one_by_one(&mut one_by_one, &places(&before), &ids);
            super::super::back::put_in_place(&mut at_once, &places(&before), &ids);
            assert_eq!(at_once, one_by_one, "seed {seed}");
            let pairs: Vec<_> = ids.iter().map(|id| (*id, &before)).collect();
            let (page, _) = now.with_from(&pairs, &Arrangement::default());
            assert_eq!(page, put_together(&now, &before, &ids), "seed {seed}");
        }
    }
}
