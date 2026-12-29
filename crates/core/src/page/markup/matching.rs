//! Which elements of a text without ids are the ones that were on the page.
//!
//! Whatever this finds, the page ends as the text says. What it's for is that an element that is still there goes on
//! being the same one, for its history, its translations and what others write in it at the same time.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};

use crate::page::{BlockId, Element, Page};

/// How many characters at the start of a text say that it's a new version of the same one.
const START: usize = 16;

/// What an element is like, in numbers that are quick to compare.
struct Shape {
    children: Vec<BlockId>,
    /// Everything about it and what is inside it, except ids and versions.
    all: u64,
    text: Option<u64>,
    start: Option<u64>,
    settings: u64,
    style: u64,
    /// What must be the same in both: the type, and everything about one that the site doesn't know.
    kind: u64,
}

type Shapes = BTreeMap<BlockId, Shape>;

fn hash(value: &impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

fn shapes(elements: &[Element], shapes: &mut Shapes) -> Vec<u64> {
    let mut all = Vec::with_capacity(elements.len());
    for element in elements {
        let mut inside = Vec::new();
        for (name, elements) in &element.slots {
            inside.push((name, self::shapes(elements, shapes)));
        }
        let text = element.plain().filter(|text| !text.trim().is_empty());
        let mut settings = element.props.clone();
        if text.is_some() {
            settings.remove("text");
            settings.remove("marks");
        }
        let props = super::same_order(element.props.clone());
        let style = hash(&super::same_order(element.style.clone()));
        let own = element
            .definition()
            .is_none()
            .then_some((element.version, &props, style));
        let kind = hash(&(&element.ty, own));
        let shape = Shape {
            kind,
            children: element.children().map(Element::id).collect(),
            all: hash(&(kind, &props, style, inside)),
            text: text.map(|text| hash(&text)),
            start: text.map(|text| hash(&text.chars().take(START).collect::<String>())),
            settings: hash(&super::same_order(settings)),
            style,
        };
        all.push(shape.all);
        shapes.insert(element.id, shape);
    }
    all
}

/// For each element of `new` that is one of `old`: its id there. `written` are the ids that somebody wrote.
pub(super) fn same(old: &Page, new: &Page, written: &BTreeSet<BlockId>) -> BTreeMap<BlockId, BlockId> {
    let (mut was, mut is) = (Shapes::new(), Shapes::new());
    shapes(&old.root, &mut was);
    shapes(&new.root, &mut is);
    let parents = was.iter();
    let parents = parents.flat_map(|(id, shape)| shape.children.iter().map(move |child| (*child, *id)));
    let parents = parents.collect();
    let mut matching = Matching {
        parents,
        was,
        is,
        found: BTreeMap::new(),
        taken: BTreeSet::new(),
        fixed: written,
    };
    for id in written.iter().filter(|id| matching.was.contains_key(id)) {
        matching.found.insert(*id, *id);
        matching.taken.insert(*id);
    }
    let order: Vec<BlockId> = new.elements().map(Element::id).collect();
    // First those that nobody can take for another, wherever they are now.
    matching.exact(&order, true);
    let top = |page: &Page| page.root.iter().map(Element::id).collect::<Vec<_>>();
    matching.beside(&top(new), &top(old));
    matching.inside(&order);
    matching.exact(&order, false);
    matching.around(&order);
    matching.found
}

/// The new elements that this site doesn't know, each with an old one that says exactly the same: nobody can make one
/// here, but anyone can copy one.
pub(super) fn copies(old: &Page, new: &Page) -> BTreeMap<BlockId, BlockId> {
    let is_unknown = |element: &&Element| element.definition().is_none();
    if !new.elements().any(|element| is_unknown(&element)) {
        return BTreeMap::new();
    }
    let (mut was, mut is) = (Shapes::new(), Shapes::new());
    shapes(&old.root, &mut was);
    shapes(&new.root, &mut is);
    let there = old.elements().filter(is_unknown).map(Element::id);
    let there: HashMap<u64, BlockId> = there.map(|id| (was[&id].all, id)).collect();
    let mut copies = BTreeMap::new();
    let mut inside = BTreeSet::new();
    // Each element comes before those inside it, and those inside a copy come with it.
    for element in new.elements() {
        let id = element.id;
        let copied = there
            .get(&is[&id].all)
            .filter(|_| is_unknown(&element) && !was.contains_key(&id));
        if !inside.contains(&id) {
            let Some(copied) = copied else { continue };
            copies.insert(id, *copied);
        }
        inside.extend(is[&id].children.iter().copied());
    }
    copies
}

struct Matching<'a> {
    was: Shapes,
    is: Shapes,
    /// The old one of each new one.
    found: BTreeMap<BlockId, BlockId>,
    /// The old ones that are found.
    taken: BTreeSet<BlockId>,
    fixed: &'a BTreeSet<BlockId>,
    /// What each old one was in.
    parents: BTreeMap<BlockId, BlockId>,
}

impl Matching<'_> {
    fn is_free(&self, new: BlockId) -> bool {
        !self.found.contains_key(&new) && !self.fixed.contains(&new)
    }

    fn pair(&mut self, new: BlockId, old: BlockId) {
        self.found.insert(new, old);
        self.taken.insert(old);
    }

    /// Two that say the same, and so do those inside them.
    fn pair_all(&mut self, new: BlockId, old: BlockId) {
        if self.is_free(new) && !self.taken.contains(&old) {
            self.pair(new, old);
        }
        let both = (self.is[&new].children.clone(), self.was[&old].children.clone());
        for (new, old) in both.0.into_iter().zip(both.1) {
            self.pair_all(new, old);
        }
    }

    /// Those that say exactly the same. With `only_one`, only where there's no other like it.
    fn exact(&mut self, order: &[BlockId], only_one: bool) {
        let mut old: HashMap<u64, Vec<BlockId>> = HashMap::new();
        let free = self.was.iter().filter(|(id, _)| !self.taken.contains(id));
        free.for_each(|(id, shape)| old.entry(shape.all).or_default().push(*id));
        let mut new: HashMap<u64, usize> = HashMap::new();
        for id in order.iter().filter(|id| self.is_free(**id)) {
            *new.entry(self.is[id].all).or_default() += 1;
        }
        for id in order {
            let all = self.is[id].all;
            let Some(candidates) = old.get(&all).filter(|_| self.is_free(*id)) else {
                continue;
            };
            if only_one && (candidates.len() > 1 || new.get(&all) != Some(&1)) {
                continue;
            }
            if let Some(old) = candidates.iter().find(|old| !self.taken.contains(old)).copied() {
                self.pair_all(*id, old);
            }
        }
    }

    /// Go through those that are found, and compare what is inside them.
    fn inside(&mut self, order: &[BlockId]) {
        for id in order {
            if let Some(old) = self.found.get(id).copied() {
                self.beside(&self.is[id].children.clone(), &self.was[&old].children.clone());
            }
        }
    }

    /// One that holds what was in another of its kind is that one.
    fn around(&mut self, order: &[BlockId]) {
        for id in order {
            if let Some(old) = self.held(*id)
                && self.is_free(*id)
                && !self.taken.contains(&old)
                && self.is[id].kind == self.was[&old].kind
            {
                self.pair(*id, old);
                self.beside(&self.is[id].children.clone(), &self.was[&old].children.clone());
            }
        }
    }

    /// The old element that most of what is in `new` was in.
    fn held(&self, new: BlockId) -> Option<BlockId> {
        let mut votes: BTreeMap<BlockId, usize> = BTreeMap::new();
        let children = self.is[&new].children.iter();
        for old in children.filter_map(|child| self.parents.get(self.found.get(child)?)) {
            *votes.entry(*old).or_default() += 1;
        }
        votes.into_iter().max_by_key(|(_, count)| *count).map(|(id, _)| id)
    }

    /// Those that stand beside each other, in the same order as before: the choice where most of them are most alike.
    fn beside(&mut self, new: &[BlockId], old: &[BlockId]) {
        let new: Vec<_> = new.iter().copied().filter(|id| self.is_free(*id)).collect();
        let old: Vec<_> = old.iter().copied().filter(|id| !self.taken.contains(id)).collect();
        if new.is_empty() || old.is_empty() {
            return;
        }
        let held: Vec<_> = new.iter().map(|id| self.held(*id)).collect();
        let is_here: Vec<_> = new.iter().map(|id| &self.is[id]).collect();
        let was_here: Vec<_> = old.iter().map(|id| &self.was[id]).collect();
        let alike = |one: usize, other: usize| {
            let (is, was) = (is_here[one], was_here[other]);
            if is.kind != was.kind {
                return 0;
            }
            let same = |is: Option<u64>, was: Option<u64>| is.is_some() && is == was;
            1 + 40 * u32::from(is.all == was.all)
                + 20 * u32::from(same(is.text, was.text))
                + 6 * u32::from(same(is.start, was.start))
                + 15 * u32::from(held[one] == Some(old[other]))
                + 2 * u32::from(is.settings == was.settings)
                + u32::from(is.style == was.style)
        };
        let width = old.len() + 1;
        let mut best = vec![0_u32; (new.len() + 1) * width];
        for one in (0..new.len()).rev() {
            for other in (0..old.len()).rev() {
                let score = alike(one, other);
                let together = if score > 0 {
                    score + best[(one + 1) * width + other + 1]
                } else {
                    0
                };
                let apart = best[(one + 1) * width + other].max(best[one * width + other + 1]);
                best[one * width + other] = together.max(apart);
            }
        }
        let mut pairs = Vec::new();
        let (mut one, mut other) = (0, 0);
        while one < new.len() && other < old.len() {
            let score = alike(one, other);
            let now = best[one * width + other];
            if score > 0 && now == score + best[(one + 1) * width + other + 1] {
                pairs.push((new[one], old[other]));
                one += 1;
                other += 1;
            } else if now == best[(one + 1) * width + other] {
                one += 1;
            } else {
                other += 1;
            }
        }
        for (new, old) in pairs {
            self.pair(new, old);
        }
    }
}
