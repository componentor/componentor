//! Putting the changes of two people together.
//!
//! Someone looked at `base` and wants it to be `wanted`, and meanwhile it has become `now`. What they changed is done to
//! `now`, and everything else stays as it is there. Taking a change back is the same: from what it made, to what was
//! before it.
//!
//! Only what they really moved counts as moved. Of `1 2 3 4` that becomes `4 1 2 3`, that is only 4.

use std::collections::{BTreeMap, BTreeSet};

use super::extras::{Extras, Texts};
use super::tree::MenuItem;
use crate::Id;

/// A tree taken apart.
#[derive(Debug, Clone, Default)]
struct Parts {
    /// From the top down.
    order: Vec<Id>,
    /// Without those under it.
    items: BTreeMap<Id, MenuItem>,
    parent: BTreeMap<Id, Option<Id>>,
    under: BTreeMap<Option<Id>, Vec<Id>>,
}

impl Parts {
    fn of(items: &[MenuItem]) -> Self {
        fn add(items: &[MenuItem], parent: Option<Id>, parts: &mut Parts) {
            for item in items {
                parts.order.push(item.id);
                let bare = MenuItem {
                    items: Vec::new(),
                    ..item.clone()
                };
                parts.items.insert(item.id, bare);
                parts.parent.insert(item.id, parent);
                parts.under.entry(parent).or_default().push(item.id);
                add(&item.items, Some(item.id), parts);
            }
        }
        let mut parts = Self::default();
        add(items, None, &mut parts);
        parts
    }

    fn has(&self, id: Id) -> bool {
        self.items.contains_key(&id)
    }

    fn under(&self, parent: Option<Id>) -> &[Id] {
        self.under.get(&parent).map_or(&[], Vec::as_slice)
    }

    fn detach(&mut self, id: Id) {
        for under in self.under.values_mut() {
            under.retain(|other| *other != id);
        }
    }

    /// Put the tree together. `None` when some of it isn't under the top.
    fn together(mut self) -> Option<Vec<MenuItem>> {
        fn build(parts: &mut Parts, parent: Option<Id>) -> Vec<MenuItem> {
            let under = parts.under.remove(&parent).unwrap_or_default();
            let mut items = Vec::new();
            for id in under {
                if let Some(mut item) = parts.items.remove(&id) {
                    item.items = build(parts, Some(id));
                    items.push(item);
                }
            }
            items
        }
        let items = build(&mut self, None);
        self.items.is_empty().then_some(items)
    }
}

/// `now` with what was changed from `base` to `wanted`. `None` when it was changed in another way since.
fn either<T: PartialEq + Clone>(base: &T, wanted: &T, now: &T) -> Option<T> {
    if base == wanted || now == wanted {
        Some(now.clone())
    } else {
        (now == base).then(|| wanted.clone())
    }
}

/// The same for texts, each language by itself.
fn texts(base: &Texts, wanted: &Texts, now: &Texts) -> Option<Texts> {
    let mut texts = now.clone();
    let tags: BTreeSet<_> = base.keys().chain(wanted.keys()).collect();
    for tag in tags {
        match either(&base.get(tag), &wanted.get(tag), &now.get(tag))? {
            Some(text) => texts.insert(tag.clone(), text.clone()),
            None => texts.remove(tag),
        };
    }
    Some(texts)
}

fn item(base: &MenuItem, wanted: &MenuItem, now: &MenuItem) -> Option<MenuItem> {
    let [old, new, is] = [&base.extras, &wanted.extras, &now.extras];
    Some(MenuItem {
        id: now.id,
        to: either(&base.to, &wanted.to, &now.to)?,
        names: texts(&base.names, &wanted.names, &now.names)?,
        extras: Extras {
            about: texts(&old.about, &new.about, &is.about)?,
            picture: either(&old.picture, &new.picture, &is.picture)?,
            icon: either(&old.icon, &new.icon, &is.icon)?,
            icon_only: either(&old.icon_only, &new.icon_only, &is.icon_only)?,
            new_tab: either(&old.new_tab, &new.new_tab, &is.new_tab)?,
            opens: either(&old.opens, &new.opens, &is.opens)?,
            seen_by: either(&old.seen_by, &new.seen_by, &is.seen_by)?,
        },
        items: Vec::new(),
    })
}

/// The items that are under the same one in both, and that aren't in their old order any more: as few as possible.
fn out_of_order(before: &[Id], after: &[Id]) -> Vec<Id> {
    let old = |id: &Id| before.iter().position(|other| other == id);
    let both: Vec<(Id, usize)> = after.iter().filter_map(|id| Some((*id, old(id)?))).collect();
    // The longest part of the list that still goes upwards. For each place: how long it is there, and where it came from.
    let mut best: Vec<(usize, Option<usize>)> = Vec::new();
    for (index, (_, place)) in both.iter().enumerate() {
        let from = (0..index)
            .filter(|other| both[*other].1 < *place)
            .max_by_key(|other| (best[*other].0, std::cmp::Reverse(*other)));
        best.push((from.map_or(1, |from| best[from].0 + 1), from));
    }
    let mut stays = BTreeSet::new();
    let mut at = (0..both.len()).max_by_key(|index| (best[*index].0, std::cmp::Reverse(*index)));
    while let Some(index) = at {
        stays.insert(both[index].0);
        at = best[index].1;
    }
    both.into_iter()
        .map(|(id, _)| id)
        .filter(|id| !stays.contains(id))
        .collect()
}

/// `now` with everything that was changed from `base` to `wanted`. `None` when both changed the same item in ways that
/// don't go together. The result can have too many levels or items, so it's to be [checked](super::check).
#[must_use]
pub fn merge(base: &[MenuItem], wanted: &[MenuItem], now: &[MenuItem]) -> Option<Vec<MenuItem>> {
    let (base, wanted, now) = (Parts::of(base), Parts::of(wanted), Parts::of(now));
    let mut done = now.clone();

    for id in base.order.iter().filter(|id| wanted.has(**id)) {
        let (before, after) = (&base.items[id], &wanted.items[id]);
        if before != after {
            let changed = item(before, after, now.items.get(id)?)?;
            done.items.insert(*id, changed);
        }
    }

    let removed: Vec<Id> = base.order.iter().copied().filter(|id| !wanted.has(*id)).collect();
    for id in &removed {
        // What somebody else has worked on since isn't thrown away with the rest.
        if now.items.get(id).is_some_and(|item| *item != base.items[id]) {
            return None;
        }
        done.detach(*id);
        done.items.remove(id);
    }

    let mut moved = BTreeSet::new();
    for id in &wanted.order {
        let Some(before) = base.parent.get(id) else {
            // Added. Somebody may have brought it back already.
            if !now.has(*id) {
                moved.insert(*id);
                done.items.insert(*id, wanted.items[id].clone());
            }
            continue;
        };
        let after = wanted.parent[id];
        if *before != after {
            let is_now = now.parent.get(id)?;
            if is_now != before && *is_now != after {
                return None;
            }
            moved.insert(*id);
        }
    }
    for (parent, after) in &wanted.under {
        for id in out_of_order(base.under(*parent), after) {
            now.parent.get(&id)?;
            moved.insert(id);
        }
    }

    for id in &moved {
        done.detach(*id);
    }
    // From the top down, so that each finds the one it's under, and those before it.
    for id in wanted.order.iter().filter(|id| moved.contains(id)) {
        let parent = wanted.parent[id];
        if parent.is_some_and(|parent| !done.has(parent)) {
            return None;
        }
        let beside = wanted.under(parent);
        let at = beside.iter().position(|other| other == id)?;
        let under = done.under.entry(parent).or_default();
        let place = |other: &Id| under.iter().position(|one| one == other);
        let before = beside[..at].iter().rev().find_map(place).map(|before| before + 1);
        let index = before.or_else(|| beside[at..].iter().find_map(place)).unwrap_or(0);
        under.insert(index, *id);
    }
    // Something is under what was removed, or two were moved under each other.
    done.together()
}

/// How many items somebody added, removed, moved and changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Summary {
    /// New ones.
    pub added: usize,
    /// Those that are gone, with those that were under them.
    pub removed: usize,
    /// Those in another place. What came along under them doesn't count.
    pub moved: usize,
    /// Those that lead elsewhere, or have another name or anything else that is their own.
    pub changed: usize,
}

/// What somebody did who made `after` out of `before`.
#[must_use]
pub fn compare(before: &[MenuItem], after: &[MenuItem]) -> Summary {
    let (before, after) = (Parts::of(before), Parts::of(after));
    let both = || before.order.iter().filter(|id| after.has(**id));
    let shuffled = after
        .under
        .iter()
        .map(|(parent, under)| out_of_order(before.under(*parent), under).len());
    Summary {
        added: after.order.iter().filter(|id| !before.has(**id)).count(),
        removed: before.order.iter().filter(|id| !after.has(**id)).count(),
        moved: both().filter(|id| before.parent[id] != after.parent[id]).count() + shuffled.sum::<usize>(),
        changed: both().filter(|id| before.items[id] != after.items[id]).count(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::tree::tests::{id, text, tree};
    use super::super::tree::{Goes, places, put, take};
    use super::*;

    fn merged(base: &str, wanted: &str, now: &str) -> Option<String> {
        merge(&tree(base), &tree(wanted), &tree(now)).map(|items| text(&items))
    }

    #[test]
    fn two_people_change_different_items() {
        for (base, wanted, now, after) in [
            // One adds, the other moves.
            ("1 2 3", "1 2 3 4", "3 1 2", "3 4 1 2"),
            ("1 2 3", "1 4 2 3", "1 2 3 5", "1 4 2 3 5"),
            // Both add at the same place.
            ("1", "1 2", "1 3", "1 2 3"),
            // One removes, the other adds.
            ("1 2(3) 4", "1 4", "1 2(3) 4 5", "1 4 5"),
            // Under another one, while that one is moved.
            ("1 2 3", "1(3) 2", "2 1 3", "2 1(3)"),
            // Only 4 was moved.
            ("1 2 3 4", "4 1 2 3", "3 1 2 4", "3 4 1 2"),
            // Both did the same.
            ("1 2 3", "1(2) 3", "1(2) 3", "1(2) 3"),
            ("1 2 3", "1 3", "1 3", "1 3"),
            ("", "1", "", "1"),
        ] {
            assert_eq!(
                merged(base, wanted, now).as_deref(),
                Some(after),
                "{base} -> {wanted}, {now}"
            );
        }
    }

    #[test]
    fn what_does_not_go_together_is_not_done() {
        for (base, wanted, now) in [
            // It was removed meanwhile.
            ("1 2 3", "1 3 2(4)", "1 3"),
            ("1 2 3", "3 1 2", "1 2"),
            // Something was put under what is removed.
            ("1 2", "1", "1 2(3)"),
            // Each is put under the other.
            ("1 2", "1(2)", "2(1)"),
            // It was moved somewhere else.
            ("1 2 3", "1(3) 2", "1 2(3)"),
        ] {
            assert_eq!(merged(base, wanted, now), None, "{base} -> {wanted}, {now}");
        }
    }

    #[test]
    fn names_and_addresses_are_put_together_too() {
        let tag = |tag: &str| tag.parse::<crate::LanguageTag>().unwrap();
        let base = tree("1 2");
        let (mut mine, mut theirs) = (base.clone(), base.clone());
        mine[0].names.insert(tag("en"), "Bread".into());
        theirs[0].names.insert(tag("nb"), "Brød".into());
        theirs[0].to = Goes::Address("/bread".into());
        let both = merge(&base, &mine, &theirs).unwrap();
        assert_eq!(both[0].names.len(), 2);
        assert_eq!(both[0].to, theirs[0].to);
        // And back.
        assert_eq!(merge(&mine, &base, &both).unwrap(), theirs);

        theirs[0].names.insert(tag("en"), "Loaf".into());
        assert_eq!(merge(&base, &mine, &theirs), None);
        // What somebody else has changed isn't removed.
        assert_eq!(merge(&base, &base[1..], &theirs), None);
    }

    #[test]
    fn each_choice_of_an_item_is_put_together_by_itself() {
        let base = tree("1 2");
        let (mut mine, mut theirs) = (base.clone(), base.clone());
        mine[0].extras.icon = Some("star".into());
        mine[0].extras.about.insert("en".parse().unwrap(), "Fresh".into());
        theirs[0].extras.new_tab = true;
        theirs[0].extras.about.insert("nb".parse().unwrap(), "Ferskt".into());
        let both = merge(&base, &mine, &theirs).unwrap();
        let extras = &both[0].extras;
        assert!(extras.new_tab && extras.icon.is_some() && extras.about.len() == 2);
        assert_eq!(merge(&mine, &base, &both).unwrap(), theirs);

        theirs[0].extras.icon = Some("heart".into());
        assert_eq!(merge(&base, &mine, &theirs), None);
    }

    #[test]
    fn a_summary_counts_what_was_done() {
        let of = |before: &str, after: &str| {
            let did = compare(&tree(before), &tree(after));
            (did.added, did.removed, did.moved, did.changed)
        };
        assert_eq!(of("1 2 3", "1 2 3"), (0, 0, 0, 0));
        assert_eq!(of("", "1 2(3)"), (3, 0, 0, 0));
        assert_eq!(of("1 2(3 4) 5", "5 1"), (0, 3, 1, 0));
        assert_eq!(of("1 2(3) 4", "1(2(3)) 4 6"), (1, 0, 1, 0));
    }

    /// Any change and any other: alone it's done exactly, and taking it back gives what was there.
    #[test]
    fn changes_are_done_exactly_and_can_be_taken_back() {
        let mut state = 7_u64;
        let mut next = move |most: usize| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            usize::try_from(state >> 33).unwrap() % most
        };
        let mut change = |items: &mut Vec<MenuItem>, new: u8| {
            let ids: Vec<Id> = places(items).iter().map(|place| place.item.id).collect();
            let item = match next(4) {
                0 => tree(&new.to_string()).remove(0),
                _ => match ids.get(next(ids.len().max(1))) {
                    Some(one) => take(items, *one).unwrap(),
                    None => return,
                },
            };
            if next(5) == 0 {
                return;
            }
            let ids: Vec<Id> = places(items).iter().map(|place| place.item.id).collect();
            let parent = ids.get(next(ids.len() + 2)).copied();
            put(items, parent, next(4), item).unwrap();
        };
        for _ in 0..3_000 {
            let base = tree("1 2(3 4(5)) 6 7(8)");
            let (mut wanted, mut now) = (base.clone(), base.clone());
            for new in 0..3 {
                change(&mut wanted, 20 + new);
                change(&mut now, 30 + new);
            }
            let says = || format!("{} -> {}, {}", text(&base), text(&wanted), text(&now));
            assert_eq!(merge(&base, &wanted, &base).as_ref(), Some(&wanted), "{}", says());
            assert_eq!(merge(&base, &base, &now).as_ref(), Some(&now), "{}", says());
            assert_eq!(merge(&base, &wanted, &wanted).as_ref(), Some(&wanted), "{}", says());
            if let Some(both) = merge(&base, &wanted, &now) {
                let ids: BTreeSet<Id> = places(&both).iter().map(|place| place.item.id).collect();
                assert_eq!(ids.len(), places(&both).len(), "{}", says());
                for new in 0..3 {
                    let is_in = |items: &[MenuItem], number| places(items).iter().any(|one| one.item.id == id(number));
                    assert_eq!(is_in(&wanted, 20 + new), is_in(&both, 20 + new), "{}", says());
                    assert_eq!(is_in(&now, 30 + new), is_in(&both, 30 + new), "{}", says());
                }
            }
        }
    }
}
