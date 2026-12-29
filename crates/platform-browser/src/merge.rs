//! What one person did to a page, done to the page as somebody else has made it meanwhile.
//!
//! Nothing of it goes away in silence. What can't be where it was goes to the nearest place that is left, and what can't be
//! done at all, such as a new text in something that somebody took away, is named in the answer.

use std::collections::{BTreeMap, BTreeSet};

use componentor_core::Result;
use componentor_core::page::{At, BlockId, Edit, Element, Page};
use componentor_core::ports::Rng;
use serde_json::Value as Json;

/// A page with what two people did.
#[derive(Debug)]
pub struct Merged {
    /// The page.
    pub page: Page,
    /// The elements in which something was changed that isn't on the page, because they are gone or there's no room.
    pub left_out: BTreeSet<BlockId>,
    /// The elements that are somewhere else than they were put, because what they were in is gone.
    pub elsewhere: BTreeSet<BlockId>,
}

/// `edits`, which lead from the page `base` to `mine`, done to `page`.
pub fn apply(page: &Page, edits: &[Edit], (base, mine): (&Page, &Page), rng: &impl Rng) -> Result<Merged> {
    let mut merged = Merged {
        page: page.clone(),
        left_out: BTreeSet::new(),
        elsewhere: BTreeSet::new(),
    };
    // What somebody else has put in something that is taken away here: something new, or something that is still on the page of
    // whoever takes that away.
    let is_unseen = |id: BlockId| base.get(id).is_none() || mine.get(id).is_some();
    let holds_unseen = |page: &Page, edit: &Edit| match edit {
        Edit::Remove { block } => page.get(*block).is_some_and(|block| holds(block, &is_unseen)),
        _ => false,
    };
    if let Some(edited) = page
        .edited(edits, rng)
        .ok()
        .filter(|_| !edits.iter().any(|edit| holds_unseen(page, edit)))
    {
        merged.page = edited.page;
        return Ok(merged);
    }
    let homes = Homes::new(mine);
    for edit in edits {
        if let Edit::Remove { block } = edit
            && holds_unseen(&merged.page, edit)
        {
            // Only what whoever took it away knew of goes.
            let mut known = Vec::new();
            if let Some(element) = merged.page.get(*block) {
                without_unseen(element, &is_unseen, &mut known);
            }
            let removes: Vec<Edit> = known.into_iter().map(|block| Edit::Remove { block }).collect();
            merged.page = merged.page.edited(&removes, rng)?.page;
            merged.elsewhere.insert(*block);
            continue;
        }
        if let Ok(edited) = merged.page.edited(std::slice::from_ref(edit), rng) {
            merged.page = edited.page;
            continue;
        }
        match edit {
            Edit::Insert { block, .. } => {
                let Some(id) = block["id"].as_str().and_then(|id| id.parse().ok()) else {
                    continue;
                };
                let placed = homes.put(&merged.page, id, rng, &|at| Edit::Insert {
                    block: block.clone(),
                    at,
                })?;
                merged.took(id, placed);
            }
            Edit::Move { block, .. } if merged.page.get(*block).is_some() => {
                let placed = homes.put(&merged.page, *block, rng, &|at| Edit::Move { block: *block, at })?;
                merged.took(*block, placed);
            }
            Edit::ReplaceText { block, .. }
            | Edit::SetMarks { block, .. }
            | Edit::Set { block, .. }
            | Edit::SetStyle { block, .. }
            | Edit::Move { block, .. } => {
                merged.left_out.insert(*block);
            }
            // Both took it away.
            Edit::Remove { .. } => {}
            Edit::Duplicate { .. } | Edit::Wrap { .. } => {
                merged.left_out.extend(mentioned(edit));
            }
        }
    }
    // Something new can have been put in what couldn't be put anywhere.
    merged.left_out.retain(|id| mine.get(*id).is_some());
    Ok(merged)
}

/// Elements of `from` that aren't on `page`, put where they belong there. Those that can't be are left out.
pub fn put_back(page: &Page, from: &Page, ids: &[BlockId], rng: &impl Rng) -> Result<Merged> {
    let mut merged = Merged {
        page: page.clone(),
        left_out: BTreeSet::new(),
        elsewhere: BTreeSet::new(),
    };
    let homes = Homes::new(from);
    for id in ids {
        // It can have come back in another one already.
        let Some(element) = from.get(*id).filter(|_| merged.page.get(*id).is_none()) else {
            continue;
        };
        let block = without(&element.to_json(), &merged.page);
        let placed = homes.put(&merged.page, *id, rng, &|at| Edit::Insert {
            block: block.clone(),
            at,
        })?;
        merged.took(*id, placed);
    }
    Ok(merged)
}

/// Whether there's anything in `element` that `is_unseen`.
fn holds(element: &Element, is_unseen: &dyn Fn(BlockId) -> bool) -> bool {
    element
        .children()
        .any(|one| is_unseen(one.id()) || holds(one, is_unseen))
}

/// The outermost elements in `element` that have nothing unseen in them.
fn without_unseen(element: &Element, is_unseen: &dyn Fn(BlockId) -> bool, found: &mut Vec<BlockId>) {
    for one in element.children().filter(|one| !is_unseen(one.id())) {
        if holds(one, is_unseen) {
            without_unseen(one, is_unseen, found);
        } else {
            found.push(one.id());
        }
    }
}

impl Merged {
    fn took(&mut self, id: BlockId, placed: Option<(Page, bool)>) {
        match placed {
            Some((page, is_elsewhere)) => {
                self.page = page;
                if is_elsewhere {
                    self.elsewhere.insert(id);
                }
            }
            None => {
                self.left_out.insert(id);
            }
        }
    }
}

fn mentioned(edit: &Edit) -> Vec<BlockId> {
    match edit {
        Edit::Duplicate { block, .. } => vec![*block],
        Edit::Wrap { blocks, .. } => blocks.clone(),
        _ => Vec::new(),
    }
}

/// `block` without those in it that are on `page`: somebody has moved them out of it.
fn without(block: &Json, page: &Page) -> Json {
    let mut block = block.clone();
    let slots = block.get_mut("slots").and_then(Json::as_object_mut).into_iter();
    let slots = slots.flat_map(|slots| slots.values_mut());
    for inside in slots.filter_map(Json::as_array_mut) {
        inside.retain(|child| {
            let id = child["id"].as_str().and_then(|id| id.parse().ok());
            id.is_none_or(|id: BlockId| page.get(id).is_none())
        });
        for child in inside {
            *child = without(child, page);
        }
    }
    block
}

/// Where each element is on a page: what it's in, and those beside it.
struct Homes<'a> {
    page: &'a Page,
    owners: BTreeMap<BlockId, Option<BlockId>>,
}

impl<'a> Homes<'a> {
    fn new(page: &'a Page) -> Self {
        fn walk<'a>(
            elements: impl Iterator<Item = &'a Element>,
            owner: Option<BlockId>,
            owners: &mut BTreeMap<BlockId, Option<BlockId>>,
        ) {
            for element in elements {
                owners.insert(element.id(), owner);
                walk(element.children(), Some(element.id()), owners);
            }
        }
        let mut owners = BTreeMap::new();
        walk(page.root().iter(), None, &mut owners);
        Self { page, owners }
    }

    fn inside(&self, owner: Option<BlockId>) -> Vec<BlockId> {
        match owner {
            None => self.page.root().iter().map(Element::id).collect(),
            Some(owner) => self
                .page
                .get(owner)
                .map(|owner| owner.children().map(Element::id).collect())
                .unwrap_or_default(),
        }
    }

    /// The places beside `id` that are left on `page`, the nearest first, and then last in what it's in.
    fn beside(&self, page: &Page, id: BlockId) -> Vec<At> {
        let owner = self.owners.get(&id).copied().flatten();
        let all = self.inside(owner);
        let at = all.iter().position(|one| *one == id).unwrap_or(all.len());
        let is_there = |one: &&BlockId| page.get(**one).is_some();
        let before = all[..at].iter().rev().filter(is_there).map(|one| At::After(*one));
        let after = all.iter().skip(at + 1).filter(is_there).map(|one| At::Before(*one));
        let last = owner
            .is_none_or(|owner| page.get(owner).is_some())
            .then_some(At::EndOf(owner));
        // One that is left can be somewhere else now. Those that are still in the same are nearer than any of them.
        let homes = Homes::new(page);
        let is_home = |at: &At| match at {
            At::After(one) | At::Before(one) => homes.owners.get(one).copied().flatten() == owner,
            At::StartOf(_) | At::EndOf(_) => true,
        };
        before.chain(after).chain(last).filter(is_home).collect()
    }

    /// Do `edit` with the first place for `id` that takes it. Gives the page, and whether it's in something else than before.
    fn put(&self, page: &Page, id: BlockId, rng: &impl Rng, edit: &dyn Fn(At) -> Edit) -> Result<Option<(Page, bool)>> {
        let first = |places: Vec<At>| {
            places
                .into_iter()
                .find_map(|at| Some(page.edited(&[edit(at)], rng).ok()?.page))
        };
        if let Some(page) = first(self.beside(page, id)) {
            return Ok(Some((page, false)));
        }
        // What it's in is gone. Then it goes beside that, or beside what that was in.
        let above: Vec<BlockId> = std::iter::successors(self.owners.get(&id).copied().flatten(), |one| {
            self.owners.get(one).copied().flatten()
        })
        .collect();
        for one in above
            .iter()
            .filter(|one| self.owners.get(one).copied().flatten().is_some())
        {
            if let Some(page) = first(self.beside(page, *one)) {
                return Ok(Some((page, true)));
            }
        }
        // Not on the page itself, as long as what it was in can be made again: a point needs its list, and a text its section.
        if let Some(home) = above.first().and_then(|home| self.page.get(*home)) {
            let again = BlockId::generate(rng)?;
            let mut shell = home.to_json();
            if let Some(shell) = shell.as_object_mut() {
                shell.remove("slots");
                shell.insert("id".into(), again.as_str().into());
            }
            let with_shell = self.put(page, home.id(), rng, &|at| Edit::Insert {
                block: shell.clone(),
                at,
            })?;
            let filled =
                with_shell.and_then(|(page, _)| Some(page.edited(&[edit(At::EndOf(Some(again)))], rng).ok()?.page));
            if let Some(page) = filled {
                return Ok(Some((page, true)));
            }
        }
        let last = above.last().map(|one| self.beside(page, *one)).unwrap_or_default();
        Ok(first(last).map(|page| (page, true)))
    }
}
