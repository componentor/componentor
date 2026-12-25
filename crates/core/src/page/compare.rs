//! What differs between two versions of a page, per element and per word.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value as Json, json};

use super::flat::{Places, place, places, slots};
use super::trace::{LinkChange, Trace};
use super::{BlockId, Element, Page, Text};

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
    /// This setting changed.
    Setting(String),
    /// It's in another place.
    Moved,
}

impl What {
    /// The name in JSON. A setting is `setting:level`.
    #[must_use]
    pub fn name(&self) -> String {
        match self {
            Self::Added => "added".into(),
            Self::Removed => "removed".into(),
            Self::Text => "text".into(),
            Self::Setting(name) => format!("setting:{name}"),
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
}

impl Difference {
    /// The difference as JSON. A changed text also has its `words`.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let mut json = json!({
            "block": self.block.as_str(), "what": self.what.name(), "was": self.was, "now": self.now,
        });
        let text = |side: &Json| side.get("text").and_then(Json::as_str).unwrap_or_default().to_owned();
        if self.what == What::Text {
            json["words"] = words(&text(&self.was), &text(&self.now))
                .iter()
                .map(Word::to_json)
                .collect();
        }
        let links = links(&self.what, &self.was, &self.now);
        if !links.is_empty() {
            json["links"] = links.iter().map(LinkChange::to_json).collect();
        }
        json
    }
}

/// The links that differ between two values of a part: of a text, or of a whole element without what is inside it.
fn links(what: &What, was: &Json, now: &Json) -> Vec<LinkChange> {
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
    let mut trace = Trace::new(&text(was));
    trace.change(&text(now), true);
    trace.links()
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
        let changes = self.compared(now).into_iter();
        changes
            .map(|(block, what, was, now)| {
                let side = |element: Option<&Element>| match (element, &what) {
                    (None, _) => Json::Null,
                    // What is inside it has a difference of its own.
                    (Some(element), What::Added | What::Removed) => element.bare().to_json(),
                    (Some(element), what) => part(element, what),
                };
                let (was, now) = (side(was), side(now));
                Difference { block, what, was, now }
            })
            .collect()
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
    if (&was.ty, was.version, &was.style) != (&now.ty, now.version, &now.style) {
        found.push(What::Setting("style".into()));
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
            "type": element.ty, "version": element.version, "style": element.style,
        }),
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
    let (was, now) = (split(was), split(now));
    let start = was.iter().zip(&now).take_while(|(one, other)| one == other).count();
    let (was_rest, now_rest) = (&was[start..], &now[start..]);
    let pairs = was_rest.iter().rev().zip(now_rest.iter().rev());
    let end = pairs.take_while(|(one, other)| one == other).count();
    let (was_middle, now_middle) = (&was_rest[..was_rest.len() - end], &now_rest[..now_rest.len() - end]);

    let mut found = Vec::new();
    was[..start].iter().for_each(|word| push(&mut found, Word::Same, word));
    middle(was_middle, now_middle, &mut found);
    was[was.len() - end..]
        .iter()
        .for_each(|word| push(&mut found, Word::Same, word));
    put_at_words(&mut found);
    found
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

fn middle(was: &[&str], now: &[&str], found: &mut Vec<Word>) {
    let width = now.len() + 1;
    let mut common = Vec::new();
    if was.len().saturating_mul(now.len()) <= MAX_PAIRS {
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
        self.get(id).map_or(Json::Null, |element| match what {
            // For someone who has to choose, where it is now says nothing. What it is does.
            What::Moved => element.to_json(),
            what => part(element, what),
        })
    }
}

impl Page {
    /// The element that each element is directly inside. The ones on the page itself aren't in it.
    pub(crate) fn holders(&self) -> BTreeMap<BlockId, BlockId> {
        self.arrangement().holders()
    }

    /// Whether `id` is where it was on `was`: in the same place, with those that are still around it on the same
    /// sides of it.
    pub(crate) fn is_in_place(&self, id: BlockId, was: &Self) -> bool {
        let (now, was) = (places(self), places(was));
        let (Some((slot, at)), Some((was_slot, was_at))) = (place(&now, id), place(&was, id)) else {
            return false;
        };
        let (around, was_around) = (&now[slot], &was[was_slot]);
        let before: BTreeSet<&BlockId> = was_around[..was_at].iter().collect();
        let after: BTreeSet<&BlockId> = was_around[was_at..].iter().collect();
        slot == was_slot
            && !around[..at].iter().any(|other| after.contains(other))
            && !around[at..].iter().any(|other| before.contains(other))
    }

    /// Where `id`, which was on this page, would be on `now`: next to what it stood next to.
    pub(crate) fn place_on(&self, id: BlockId, now: &Self) -> Json {
        let was = places(self);
        let Some((slot, at)) = place(&was, id) else {
            return json!({ "end_of": null });
        };
        let there = |other: &&BlockId| now.get(**other).is_some();
        let around = &was[slot];
        let owner = slot.as_ref().map(|(owner, _)| *owner);
        if let Some(before) = around[..at].iter().rev().find(there) {
            json!({ "after": before.as_str() })
        } else if let Some(after) = around[at + 1..].iter().find(there) {
            json!({ "before": after.as_str() })
        } else {
            json!({ "end_of": owner.as_ref().filter(|owner| now.get(**owner).is_some()).map(BlockId::as_str) })
        }
    }
}
