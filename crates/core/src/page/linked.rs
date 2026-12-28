//! Which links in a text were put there by others than the traced ones, whether or not it's known who wrote each word.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use super::counted::compare;
use super::text::{MarkKind, Text};
use super::trace::LinkChange;

/// Where a link goes. In tests, it's counted how often two are compared.
#[derive(Debug, Clone, Eq)]
struct Address(String);

impl PartialEq for Address {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl PartialOrd for Address {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Address {
    fn cmp(&self, other: &Self) -> Ordering {
        compare(&self.0, &other.0)
    }
}

/// The words of a link, and where it goes.
type Link = (String, Address);

/// The links that others may have made. Every other one in the text must be from the traced ones.
#[derive(Debug, Clone)]
pub(super) struct Linked {
    others: BTreeSet<Link>,
}

/// The links of a text in order. One that goes on with another look is one link.
fn links_of(text: &Text) -> Vec<Link> {
    let mut marks = text.marks().iter().filter_map(|mark| match &mark.kind {
        MarkKind::Link(to) => Some((mark.from, mark.to, to)),
        _ => None,
    });
    let mut next = marks.next();
    let mut found: Vec<Link> = Vec::new();
    for (index, character) in text.as_str().chars().enumerate() {
        let Some((from, to, href)) = next else { break };
        if index < from {
            continue;
        }
        if index == from {
            found.push((String::new(), Address(href.clone())));
        }
        if let Some((words, _)) = found.last_mut() {
            words.push(character);
        }
        if index + 1 == to {
            next = marks.next();
        }
    }
    found
}

fn counted(links: Vec<Link>) -> BTreeMap<Link, usize> {
    let mut counts = BTreeMap::new();
    links.into_iter().for_each(|link| *counts.entry(link).or_default() += 1);
    counts
}

/// How many links go to each address.
fn by_address(links: &BTreeMap<Link, usize>) -> BTreeMap<&Address, usize> {
    let mut counts = BTreeMap::new();
    links
        .iter()
        .for_each(|((_, to), count)| *counts.entry(to).or_default() += count);
    counts
}

impl Linked {
    pub fn new(text: &Text) -> Self {
        Self {
            others: links_of(text).into_iter().collect(),
        }
    }

    /// The text was `was`, and is `now` because of the traced ones or of someone else.
    pub fn change(&mut self, was: &Text, now: &Text, traced: bool) {
        if !now.has_links() {
            return;
        }
        let was = counted(links_of(was));
        let now = counted(links_of(now));
        let new = now
            .iter()
            .filter(|(link, count)| was.get(link).is_none_or(|was| was < count));
        let new: Vec<Link> = new.map(|(link, _)| link.clone()).collect();
        // Other words in a link that goes where one of somebody else goes are no change of it.
        let theirs = was.keys().filter(|link| self.others.contains(link));
        let known: BTreeSet<&Address> = theirs.map(|(_, to)| to).collect();
        let new: Vec<Link> = if traced {
            new.into_iter().filter(|(_, to)| known.contains(to)).collect()
        } else {
            // And neither are they of one of the traced ones, when there are no more links to there than before.
            let (before, after) = (by_address(&was), by_address(&now));
            let is_same = |to: &Address| !known.contains(to) && after.get(to) <= before.get(to);
            new.into_iter().filter(|(_, to)| !is_same(to)).collect()
        };
        self.others.extend(new);
    }

    /// The links in `now` that nobody but the traced ones can have put there.
    pub fn of_the_traced(&self, now: &Text) -> Vec<LinkChange> {
        let links = links_of(now).into_iter().filter(|link| !self.others.contains(link));
        let change = |(text, to): Link| LinkChange {
            text,
            was: None,
            now: Some(to.0),
        };
        links.map(change).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{Linked, Text};
    use crate::page::counted;
    use crate::page::text::{Mark, MarkKind};

    /// `count` links on the same word, each to a page of its own.
    fn full(count: usize, site: &str) -> Text {
        let marks = (0..count).map(|index| Mark {
            from: 2 * index,
            to: 2 * index + 1,
            kind: MarkKind::Link(format!("https://{site}.example/{index}")),
        });
        Text::new("a ".repeat(count), marks.collect()).unwrap()
    }

    /// Each link is looked up. It isn't compared with every other one.
    #[test]
    fn twice_as_many_links_are_twice_as_much_work() {
        let work = |count: usize| {
            let (was, now) = (full(count, "one"), full(count, "two"));
            let mut linked = Linked::new(&was);
            let (links, compared) = counted::count(|| {
                linked.change(&was, &now, true);
                linked.change(&now, &full(count, "two"), false);
                linked.of_the_traced(&now).len()
            });
            assert_eq!(links, count);
            compared
        };
        let (half, all) = (work(1_000), work(2_000));
        assert!(all < 3 * half && all < 300 * 2_000, "{half} and {all}");
    }
}
