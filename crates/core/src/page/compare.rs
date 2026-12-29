//! What differs between two versions of a page, per element and per word.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value as Json, json};

use super::effort::Effort;
use super::flat::{Places, places, slots};
use super::trace::{LinkChange, Trace};
use super::{BlockId, Element, Page, Text, style};

/// Comparing long texts word by word takes time and memory that grow with the product of their lengths. Above
/// this many pairs of words, what differs is shown as one replacement.
const MAX_PAIRS: usize = 1_000_000;

/// What happened to an element.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum What {
    /// It's new.
    Added,
    /// It's gone.
    Removed,
    /// Its text or the marks on it changed.
    Text,
    /// This setting changed. `style` is what the element is: its type and version.
    Setting(String),
    /// This part of its look changed, such as `phone.columns`.
    Style(String),
    /// It's in another place.
    Moved,
}

impl What {
    /// The name in JSON. A setting is `setting:level`, and a part of the look `style:phone.columns`.
    #[must_use]
    pub fn name(&self) -> String {
        match self {
            Self::Added => "added".into(),
            Self::Removed => "removed".into(),
            Self::Text => "text".into(),
            Self::Setting(name) => format!("setting:{name}"),
            Self::Style(name) => format!("style:{name}"),
            Self::Moved => "moved".into(),
        }
    }
}

/// One thing that differs between two versions.
#[derive(Debug, Clone, PartialEq)]
pub struct Difference {
    /// The element.
    pub block: BlockId,
    /// What happened to it.
    pub what: What,
    /// What the changed part was. The whole element when it's gone, and `null` when it's new.
    pub was: Json,
    /// What it is now.
    pub now: Json,
    /// Of a changed text: what differs, word by word.
    pub words: Vec<Word>,
    /// The links that differ.
    pub links: Vec<LinkChange>,
}

impl Difference {
    fn new(block: BlockId, what: What, was: Json, now: Json, effort: &Effort) -> Self {
        let text = |side: &Json| side.get("text").and_then(Json::as_str).unwrap_or_default().to_owned();
        let words = match what {
            What::Text => words_within(&text(&was), &text(&now), effort).0,
            _ => Vec::new(),
        };
        let links = links(&what, &was, &now, effort);
        Self {
            block,
            what,
            was,
            now,
            words,
            links,
        }
    }

    /// The difference as JSON. A changed text also has its `words`.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let mut json = json!({
            "block": self.block.as_str(), "what": self.what.name(), "was": self.was, "now": self.now,
        });
        if self.what == What::Text {
            json["words"] = self.words.iter().map(Word::to_json).collect();
        }
        if !self.links.is_empty() {
            json["links"] = self.links.iter().map(LinkChange::to_json).collect();
        }
        json
    }
}

/// The links that differ between two values of a part: of a text, or of a whole element without what is inside it.
fn links(what: &What, was: &Json, now: &Json, effort: &Effort) -> Vec<LinkChange> {
    let text = |side: &Json| {
        let props = match what {
            What::Text => side,
            What::Added | What::Removed => &side["props"],
            _ => &Json::Null,
        };
        props
            .as_object()
            .and_then(|props| Text::from_props(props).ok())
            .unwrap_or_default()
    };
    let (was, now) = (text(was), text(now));
    if !was.has_links() && !now.has_links() {
        return Vec::new();
    }
    Trace::links_between(&was, &now, effort)
}

/// A part of a text that both versions have, or only one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Word {
    /// In both.
    Same(String),
    /// Only in the first.
    Removed(String),
    /// Only in the second.
    Added(String),
}

impl Word {
    /// It as JSON, such as `{"what": "added", "text": "14"}`.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let (what, text) = match self {
            Self::Same(text) => ("same", text),
            Self::Removed(text) => ("removed", text),
            Self::Added(text) => ("added", text),
        };
        json!({ "what": what, "text": text })
    }
}

impl Page {
    /// Everything that differs in `now` from this page: first what is on `now`, in its order, and then what
    /// is gone.
    #[must_use]
    pub fn differences(&self, now: &Self) -> Vec<Difference> {
        self.differences_within(now, &Effort::default()).collect()
    }

    /// The same one by one, with what is left of the work for this request. When that is used up, the texts that come
    /// after it are changed as a whole.
    pub fn differences_within<'a>(&'a self, now: &'a Self, effort: &'a Effort) -> impl Iterator<Item = Difference> {
        let changes = self.compared(now).into_iter();
        changes.map(move |(block, what, was, now)| {
            let side = |element: Option<&Element>| match (element, &what) {
                (None, _) => Json::Null,
                // What is inside it has a difference of its own.
                (Some(element), What::Added | What::Removed) => element.bare().to_json(),
                (Some(element), what) => part(element, what),
            };
            let (was, now) = (side(was), side(now));
            Difference::new(block, what, was, now, effort)
        })
    }

    /// The same without what it was and is.
    pub(crate) fn changes(&self, now: &Self) -> Vec<(BlockId, What)> {
        let changes = self.compared(now).into_iter();
        changes.map(|(block, what, ..)| (block, what)).collect()
    }

    /// What happened to which element, with the element as it was and as it is.
    fn compared<'a>(&'a self, now: &'a Self) -> Vec<(BlockId, What, Option<&'a Element>, Option<&'a Element>)> {
        if self == now {
            return Vec::new();
        }
        let by_id = |page: &'a Self| page.elements().map(|one| (one.id, one)).collect::<BTreeMap<_, _>>();
        let (was_by_id, now_by_id) = (by_id(self), by_id(now));
        let moved = moved(&places(self), &places(now));
        let mut found = Vec::new();
        for element in now.elements() {
            let id = element.id;
            let Some(was) = was_by_id.get(&id).copied() else {
                found.push((id, What::Added, None, Some(element)));
                continue;
            };
            let is_moved = moved.contains(&id).then_some(What::Moved);
            let whats = is_moved.into_iter().chain(changed(was, element));
            found.extend(whats.map(|what| (id, what, Some(was), Some(element))));
        }
        let gone = self.elements().filter(|element| !now_by_id.contains_key(&element.id));
        found.extend(gone.map(|element| (element.id, What::Removed, Some(element), None)));
        found
    }
}

/// The parts of one element that differ, apart from its place and what is inside it.
pub(super) fn changed(was: &Element, now: &Element) -> Vec<What> {
    let mut found = Vec::new();
    if (&was.ty, was.version) != (&now.ty, now.version) {
        found.push(What::Setting("style".into()));
    }
    if was.style != now.style {
        let names: BTreeSet<String> = style::names(&was.style).chain(style::names(&now.style)).collect();
        let differs = names
            .into_iter()
            .filter(|name| style::get(&was.style, name) != style::get(&now.style, name));
        found.extend(differs.map(What::Style));
    }
    let names: BTreeSet<&String> = was.props.keys().chain(now.props.keys()).collect();
    for name in names {
        if was.props.get(name) == now.props.get(name) {
            continue;
        }
        let what = match name.as_str() {
            "text" | "marks" if now.is_known() => What::Text,
            _ => What::Setting(name.clone()),
        };
        if !found.contains(&what) {
            found.push(what);
        }
    }
    found
}

/// The part of an element that `what` is about.
pub(super) fn part(element: &Element, what: &What) -> Json {
    match what {
        What::Text => json!({
            "text": element.props.get("text"),
            "marks": element.props.get("marks").cloned().unwrap_or_else(|| json!([])),
        }),
        // What it is, too: a list can become a quote, and have no settings either time.
        What::Setting(name) if name == "style" => json!({
            "type": element.ty, "version": element.version,
        }),
        What::Style(name) => style::get(&element.style, name).cloned().unwrap_or_default(),
        What::Setting(name) => element.props.get(name).cloned().unwrap_or_default(),
        What::Added | What::Removed => element.to_json(),
        What::Moved => Json::Null,
    }
}

/// The elements in both that are in another place. As few as possible: when one of ten moves, it's that one
/// and not the nine others.
pub(super) fn moved(was: &Places, now: &Places) -> BTreeSet<BlockId> {
    let slots = slots(was);
    let mut moved = BTreeSet::new();
    for (slot, inside) in now {
        let was_inside = was.get(slot).map(Vec::as_slice).unwrap_or_default();
        let positions: BTreeMap<BlockId, usize> = was_inside.iter().enumerate().map(|(at, id)| (*id, at)).collect();
        let mut stayed = Vec::new();
        for id in inside {
            match (positions.get(id), slots.contains_key(id)) {
                (Some(position), _) => stayed.push((*id, *position)),
                (None, true) => drop(moved.insert(*id)),
                (None, false) => {}
            }
        }
        let in_order = longest_rising(&stayed.iter().map(|(_, position)| *position).collect::<Vec<_>>());
        for (index, (id, _)) in stayed.iter().enumerate() {
            if !in_order.contains(&index) {
                moved.insert(*id);
            }
        }
    }
    moved
}

/// The indexes of a longest rising series in `numbers`.
fn longest_rising(numbers: &[usize]) -> BTreeSet<usize> {
    // `ends[n]` is the index of the smallest number that ends a series of n + 1.
    let mut ends: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = vec![None; numbers.len()];
    for (index, number) in numbers.iter().enumerate() {
        let length = ends.partition_point(|end| numbers[*end] < *number);
        before[index] = length.checked_sub(1).map(|shorter| ends[shorter]);
        if length == ends.len() {
            ends.push(index);
        } else {
            ends[length] = index;
        }
    }
    let mut series = BTreeSet::new();
    let mut next = ends.last().copied();
    while let Some(index) = next {
        series.insert(index);
        next = before[index];
    }
    series
}

/// What differs between two texts, word by word. The same and removed parts together are `was`, and the same
/// and added ones are `now`.
#[must_use]
pub fn words(was: &str, now: &str) -> Vec<Word> {
    words_within(was, now, &Effort::default()).0
}

/// The same with what is left of the work, and whether each word was looked at. When there isn't enough left, or a text
/// is very long, everything between the first and the last word that differ is one replacement.
pub(super) fn words_within(was: &str, now: &str, effort: &Effort) -> (Vec<Word>, bool) {
    let (was, now) = (split(was), split(now));
    let start = was.iter().zip(&now).take_while(|(one, other)| one == other).count();
    let (was_rest, now_rest) = (&was[start..], &now[start..]);
    let pairs = was_rest.iter().rev().zip(now_rest.iter().rev());
    let end = pairs.take_while(|(one, other)| one == other).count();
    let (was_middle, now_middle) = (&was_rest[..was_rest.len() - end], &now_rest[..now_rest.len() - end]);

    let mut found = Vec::new();
    was[..start].iter().for_each(|word| push(&mut found, Word::Same, word));
    let is_exact = middle(was_middle, now_middle, &mut found, effort);
    was[was.len() - end..]
        .iter()
        .for_each(|word| push(&mut found, Word::Same, word));
    put_at_words(&mut found);
    (found, is_exact)
}

/// Between `p-1` and `p-2`, new is `p-1 ` before the other and not `1 p-` in the middle of it, though both say the
/// same.
fn put_at_words(found: &mut Vec<Word>) {
    let ends_well = |text: &str| text.is_empty() || text.ends_with(char::is_whitespace);
    for index in 2..found.len() {
        let [
            Word::Same(before),
            Word::Added(changed) | Word::Removed(changed),
            Word::Same(after),
        ] = &mut found[index - 2..=index]
        else {
            continue;
        };
        if ends_well(before) {
            continue;
        }
        // A space goes with the word before it: after `a`, new is `b ` and not ` b`.
        let space = |text: &str| text.len() - text.trim_start().len();
        let (own, next) = (space(changed), space(after));
        if own > 0 && own < changed.len() && changed[..own] == after[..next] {
            let moved: String = after.drain(..next).collect();
            before.push_str(&moved);
            changed.drain(..own);
            changed.push_str(&moved);
            continue;
        }
        let mut length = 0;
        let same = before.chars().rev().zip(changed.chars().rev());
        let place = same.take_while(|(one, other)| one == other).find_map(|(one, _)| {
            length += one.len_utf8();
            let (start, own) = (&before[..before.len() - length], &changed[..changed.len() - length]);
            (ends_well(start) && !own.is_empty() && ends_well(own)).then_some((start.len(), own.len()))
        });
        if let Some((start, own)) = place {
            let moved = before.split_off(start);
            changed.truncate(own);
            changed.insert_str(0, &moved);
            after.insert_str(0, &moved);
        }
    }
    found.retain(|word| {
        let (Word::Same(text) | Word::Added(text) | Word::Removed(text)) = word;
        !text.is_empty()
    });
}

/// Words, with the space between them as words of its own.
fn split(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut kind = None;
    for (index, character) in text.char_indices() {
        // Letters and digits stay together, and so do spaces. Anything else is on its own.
        let this = if character.is_alphanumeric() {
            Some(0)
        } else if character.is_whitespace() {
            Some(1)
        } else {
            None
        };
        if index > 0 && (this.is_none() || this != kind) {
            parts.push(&text[start..index]);
            start = index;
        }
        kind = this;
    }
    if start < text.len() {
        parts.push(&text[start..]);
    }
    parts
}

/// Whether each word was looked at.
fn middle(was: &[&str], now: &[&str], found: &mut Vec<Word>, effort: &Effort) -> bool {
    let width = now.len() + 1;
    let mut common = Vec::new();
    let pairs = was.len().saturating_mul(now.len());
    let is_exact = pairs <= MAX_PAIRS && effort.spend(pairs);
    if is_exact {
        // `common[i][j]` is the most words that was[i..] and now[j..] have in common, in order.
        common = vec![0_u32; (was.len() + 1) * width];
        for i in (0..was.len()).rev() {
            for j in (0..now.len()).rev() {
                common[i * width + j] = if was[i] == now[j] {
                    common[(i + 1) * width + j + 1] + 1
                } else {
                    common[(i + 1) * width + j].max(common[i * width + j + 1])
                };
            }
        }
    }
    let (mut i, mut j) = (0, 0);
    while !common.is_empty() && i < was.len() && j < now.len() {
        if was[i] == now[j] {
            push(found, Word::Same, was[i]);
            (i, j) = (i + 1, j + 1);
        } else if common[(i + 1) * width + j] >= common[i * width + j + 1] {
            push(found, Word::Removed, was[i]);
            i += 1;
        } else {
            push(found, Word::Added, now[j]);
            j += 1;
        }
    }
    was[i..].iter().for_each(|word| push(found, Word::Removed, word));
    now[j..].iter().for_each(|word| push(found, Word::Added, word));
    is_exact
}

/// Add `word`, to the last part if that is of the same sort.
pub(super) fn push(found: &mut Vec<Word>, sort: fn(String) -> Word, word: &str) {
    let new = sort(word.to_owned());
    match (found.last_mut(), &new) {
        (Some(Word::Same(last)), Word::Same(_))
        | (Some(Word::Removed(last)), Word::Removed(_))
        | (Some(Word::Added(last)), Word::Added(_)) => last.push_str(word),
        _ => found.push(new),
    }
}

impl Page {
    /// What a part of an element says: its text and marks, a setting, or the whole element with what is inside
    /// it. `null` when the element isn't there.
    pub(crate) fn part(&self, id: BlockId, what: &What) -> Json {
        said_by(self.get(id), what)
    }

    /// Its elements by their ids, for whoever asks for many. [`get`](Self::get) goes through the page each time.
    pub(crate) fn by_id(&self) -> ById<'_> {
        ById(self.elements().map(|element| (element.id, element)).collect())
    }
}

/// The elements of a page by their ids.
pub(crate) struct ById<'a>(BTreeMap<BlockId, &'a Element>);

impl<'a> ById<'a> {
    pub(crate) fn get(&self, id: BlockId) -> Option<&'a Element> {
        self.0.get(&id).copied()
    }

    /// The same as [`Page::part`].
    pub(crate) fn part(&self, id: BlockId, what: &What) -> Json {
        said_by(self.get(id), what)
    }
}

fn said_by(element: Option<&Element>, what: &What) -> Json {
    element.map_or(Json::Null, |element| match what {
        // For someone who has to choose, where it is now says nothing. What it is does.
        What::Moved => element.to_json(),
        what => part(element, what),
    })
}

impl Page {
    /// The element that each element is directly inside. The ones on the page itself aren't in it.
    pub(crate) fn holders(&self) -> BTreeMap<BlockId, BlockId> {
        self.arrangement().holders()
    }

    /// The elements that are where they were on `was`: in the same place, with those that are still around them on the
    /// same sides of them.
    pub(crate) fn in_place(&self, was: &Self) -> BTreeSet<BlockId> {
        let (now, was) = (places(self), places(was));
        let mut found = BTreeSet::new();
        for (slot, around) in &now {
            let Some(was_around) = was.get(slot) else { continue };
            let positions: BTreeMap<&BlockId, usize> = was_around.iter().zip(0..).collect();
            let known: Vec<(BlockId, usize)> = around
                .iter()
                .filter_map(|id| Some((*id, *positions.get(id)?)))
                .collect();
            // The first of those from here on.
            let mut first_after = vec![usize::MAX; known.len() + 1];
            for (index, (_, position)) in known.iter().enumerate().rev() {
                first_after[index] = first_after[index + 1].min(*position);
            }
            let mut last_before = None;
            for (index, (id, position)) in known.iter().enumerate() {
                if last_before < Some(*position) && first_after[index + 1] > *position {
                    found.insert(*id);
                }
                last_before = last_before.max(Some(*position));
            }
        }
        found
    }

    /// Where each element that is on this page and not on `now` would be there: next to what it stood next to. All at once,
    /// because each of thousands can have thousands of others around it that are gone too.
    pub(crate) fn places_on(&self, now: &Self, effort: &Effort) -> BTreeMap<BlockId, Json> {
        let there: BTreeSet<BlockId> = now.elements().map(Element::id).collect();
        effort.looks(there.len());
        let mut found = BTreeMap::new();
        for (slot, around) in places(self) {
            effort.looks(2 * around.len());
            let owner = slot.map(|(owner, _)| owner).filter(|owner| there.contains(owner));
            // The first one after each that is there.
            let mut next = None;
            let mut after = Vec::with_capacity(around.len());
            for id in around.iter().rev() {
                after.push(next);
                if there.contains(id) {
                    next = Some(*id);
                }
            }
            let mut before = None;
            for (id, after) in around.iter().zip(after.into_iter().rev()) {
                if there.contains(id) {
                    before = Some(*id);
                    continue;
                }
                let place = match (before, after) {
                    (Some(before), _) => json!({ "after": before.as_str() }),
                    (None, Some(after)) => json!({ "before": after.as_str() }),
                    (None, None) => json!({ "end_of": owner.as_ref().map(BlockId::as_str) }),
                };
                found.insert(*id, place);
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value as Json, json};

    use crate::page::{Effort, Elements, Page, counted};

    /// `count` paragraphs, with ids that begin with `letter`.
    fn full(count: usize, letter: char) -> Page {
        let one = |index: usize| json!({ "id": format!("{letter}{index:09}"), "type": "core/paragraph", "version": 1, "props": { "text": "" } });
        Page::from_json(
            &json!({ "format": 1, "root": (0..count).map(one).collect::<Json>() }),
            &Elements::built_in(),
        )
        .unwrap()
    }

    /// When a whole page is replaced, no element is looked for by going through all of the page once more for each other one.
    #[test]
    fn twice_as_many_elements_are_twice_as_much_work() {
        let work = |count: usize| {
            let (was, now) = (full(count, 'a'), full(count, 'b'));
            let (places, compared) = counted::count(|| was.places_on(&now, &Effort::default()));
            assert_eq!(places.len(), count);
            assert!(places.values().all(|place| *place == json!({ "end_of": null })));
            compared
        };
        let (half, all) = (work(1_000), work(2_000));
        assert!(all < 3 * half && all < 200 * 2_000, "{half} and {all}");
    }

    /// What is gone goes next to what it stood next to, first after what was before it.
    #[test]
    fn what_is_gone_has_a_place_next_to_what_is_left() {
        let was = full(5, 'a');
        let left = was
            .elements()
            .map(|one| one.id())
            .filter(|id| "a000000001 a000000003".contains(id.as_str()));
        let left = left.collect();
        let gone = was
            .elements()
            .map(|one| one.id())
            .collect::<std::collections::BTreeSet<_>>();
        let now = was.without(&gone.difference(&left).copied().collect());
        let places: Vec<(String, Json)> = was
            .places_on(&now, &Effort::default())
            .into_iter()
            .map(|(id, place)| (id.to_string(), place))
            .collect();
        let wanted = [
            ("a000000000", json!({ "before": "a000000001" })),
            ("a000000002", json!({ "after": "a000000001" })),
            ("a000000004", json!({ "after": "a000000003" })),
        ];
        assert_eq!(places, wanted.map(|(id, place)| (id.to_owned(), place)));
    }
}
