//! What people have written, kept or put somewhere themselves, worked out next to the marks and without them.
//!
//! Every word is written only once, and so is every link. So it's always known who a word is from, and [`Approved`]
//! needs only the pages to say what must be marked: whatever differs from what people made of it. It's the other way
//! round from how the core finds the marks, which goes by the history.

use std::collections::{BTreeMap, BTreeSet};

use componentor_core::operations::{EntryView, Mark, Marks, Place};
use componentor_core::page::{Element, MarkKind};
use serde_json::{Map, Value as Json, json};

/// What an element says, as separate facts: its type, each setting, each word, each link, and what it's inside.
type Facts = BTreeMap<String, String>;

/// What a place says. `None` when it isn't there.
type Said = BTreeMap<String, Facts>;

const TITLE: &str = "title";

/// What an element is, as a fact.
const TYPE: &str = "setting:style";

fn words(facts: &mut Facts, text: &str) {
    for word in text.split_whitespace() {
        facts.insert(format!("text {word}"), String::new());
    }
}

/// Everything an entry says, by the name of its place.
fn said(entry: &EntryView) -> Said {
    fn add(said: &mut Said, element: &Element, owner: &str) {
        let mut facts = Facts::from([
            (TYPE.to_owned(), element.ty().to_owned()),
            ("moved".to_owned(), owner.to_owned()),
        ]);
        for (name, value) in element.props() {
            if !matches!(name.as_str(), "text" | "marks") {
                facts.insert(format!("setting:{name}"), value.to_string());
            }
        }
        if let Some(text) = element.text() {
            words(&mut facts, text.as_str());
            let characters: Vec<char> = text.as_str().chars().collect();
            for mark in text.marks() {
                if let MarkKind::Link(to) = &mark.kind {
                    let on: String = characters[mark.from..mark.to].iter().collect();
                    facts.insert(format!("text link on {on}"), to.clone());
                }
            }
        }
        let id = element.id().to_string();
        for child in element.children() {
            add(said, child, &id);
        }
        said.insert(format!("block:{id}"), facts);
    }
    let mut all = Said::new();
    for element in entry.page.root() {
        add(&mut all, element, "the page");
    }
    let mut title = Facts::new();
    words(&mut title, &entry.title);
    all.insert(TITLE.into(), title);
    for (name, value) in &entry.fields {
        let facts = Facts::from([("value".to_owned(), value.to_string())]);
        all.insert(format!("field:{name}"), facts);
    }
    all
}

/// Something that isn't on the page now.
#[derive(Debug, Clone)]
struct Away {
    /// What it said when it was there last.
    last: Facts,
    /// What people had made of it. `None` when none of them ever said yes to it.
    approved: Option<Facts>,
    /// Whether a tool took it away, and nobody has said yes to that.
    by_tool: bool,
}

/// What people have made of an entry.
#[derive(Debug, Clone)]
pub struct Approved {
    said: Said,
    away: BTreeMap<String, Away>,
    /// New elements by tools that people have worked on since.
    shared: BTreeSet<String>,
}

/// The change from `before` to `after`, done to `facts`.
fn take_over(facts: &mut Facts, before: &Facts, after: &Facts) {
    for name in before.keys().filter(|name| !after.contains_key(*name)) {
        facts.remove(name);
    }
    // A word that someone writes has the link they give it, or none.
    for word in after.keys().filter(|name| !before.contains_key(*name)) {
        if let Some(word) = word.strip_prefix("text ") {
            facts.remove(&format!("text link on {word}"));
        }
    }
    for (name, value) in after.iter().filter(|(name, value)| before.get(*name) != Some(value)) {
        facts.insert(name.clone(), value.clone());
        // Only a heading has a level. Who chooses another one has chosen a heading.
        if name == "setting:level" {
            facts.insert(TYPE.into(), after[TYPE].clone());
        }
    }
}

/// Every place a mark is about.
fn places(mark: &Mark) -> Vec<String> {
    let inside = mark.inside.iter().map(|id| format!("block:{id}"));
    inside.chain([mark.place.to_string()]).collect()
}

impl Approved {
    /// People have seen all of `entry`.
    pub fn all_of(entry: &EntryView) -> Self {
        Self {
            said: said(entry),
            away: BTreeMap::new(),
            shared: BTreeSet::new(),
        }
    }

    /// A person made `after` of `before`.
    pub fn person(&mut self, before: &EntryView, after: &EntryView) {
        let (mut before, mut after) = (said(before), said(after));
        // A field is whatever the last one made it.
        let fields: BTreeSet<String> = before.keys().chain(after.keys()).cloned().collect();
        for field in fields.into_iter().filter(|place| place.starts_with("field:")) {
            let (was, is) = (before.remove(&field), after.remove(&field));
            match is {
                _ if was == is => {}
                Some(is) => drop(self.said.insert(field, is)),
                None => drop(self.said.remove(&field)),
            }
        }
        for (place, was) in &before {
            match (after.get(place), self.said.get_mut(place)) {
                (Some(is), _) if is == was => {}
                (Some(is), Some(approved)) => take_over(approved, was, is),
                // It's new, by a tool, and nobody has kept it yet.
                (Some(_), None) => drop(self.shared.insert(place.clone())),
                (None, _) => {
                    let approved = self.said.remove(place);
                    self.away.insert(
                        place.clone(),
                        Away {
                            last: was.clone(),
                            approved,
                            by_tool: false,
                        },
                    );
                }
            }
        }
        for (place, is) in after.iter().filter(|(place, _)| !before.contains_key(*place)) {
            match self.away.remove(place) {
                None => drop(self.said.insert(place.clone(), is.clone())),
                Some(Away { last, approved, .. }) => match approved {
                    Some(mut approved) => {
                        take_over(&mut approved, &last, is);
                        // Who puts it back also decides where.
                        approved.insert("moved".into(), is["moved"].clone());
                        self.said.insert(place.clone(), approved);
                    }
                    None => drop(self.shared.insert(place.clone())),
                },
            }
        }
    }

    /// A tool made `after` of `before`. That approves nothing.
    pub fn tool(&mut self, before: &EntryView, after: &EntryView) {
        let (before, after) = (said(before), said(after));
        for (place, was) in before.iter().filter(|(place, _)| !after.contains_key(*place)) {
            let approved = self.said.get(place).cloned();
            if approved.is_some() || self.shared.contains(place) {
                let last = was.clone();
                self.away.insert(
                    place.clone(),
                    Away {
                        last,
                        approved,
                        by_tool: true,
                    },
                );
            }
        }
        for place in after.keys().filter(|place| !before.contains_key(*place)) {
            if self.away.get(place).is_some_and(|away| away.by_tool) {
                self.away.remove(place);
            } else {
                // What a person took away and a tool puts there again is only the tool's.
                self.shared.remove(place);
            }
        }
    }

    /// Someone said yes to these marks, while the entry was `now`.
    pub fn keep(&mut self, marks: &[&Mark], now: &EntryView) {
        let now = said(now);
        for place in marks.iter().flat_map(|mark| places(mark)) {
            if let Some(away) = self.away.get_mut(&place) {
                away.approved = Some(away.last.clone());
                away.by_tool = false;
            }
            self.shared.remove(&place);
            match now.get(&place) {
                Some(is) => drop(self.said.insert(place, is.clone())),
                None => drop(self.said.remove(&place)),
            }
        }
    }

    /// Someone said yes to everything, while the entry was `now`.
    pub fn keep_all(&mut self, now: &EntryView) {
        self.said = said(now);
        self.shared.clear();
        for away in self.away.values_mut() {
            away.approved = Some(away.last.clone());
        }
    }

    /// Someone took marks back, and the entry was `before` and is `after`. What people made of it is the same. But
    /// what they know of now, and is there or isn't, is up to them. So are the settings of an element that goes back
    /// to another type, which can't have those of the one it was.
    pub fn undone(&mut self, marks: &[&Mark], before: &EntryView, after: &EntryView) {
        let (was, is) = (said(before), said(after));
        for mark in marks {
            self.take_back_words(mark, &is);
            let is_back = mark.did.iter().any(|did| did["what"] == "removed");
            for place in places(mark) {
                if is.contains_key(&place) {
                    if is_back && !self.said.contains_key(&place) {
                        // They had worked on it, and have now brought it back.
                        self.said.insert(place.clone(), is[&place].clone());
                    }
                    self.away.remove(&place);
                    if let Some(approved) = self.said.get_mut(&place)
                        && approved.get(TYPE) == is[&place].get(TYPE)
                    {
                        let its = |(name, _): &(&String, &String)| name.starts_with("setting:");
                        approved.retain(|name, _| !name.starts_with("setting:") || is[&place].contains_key(name));
                        for (name, value) in is[&place].iter().filter(its) {
                            approved.entry(name.clone()).or_insert_with(|| value.clone());
                        }
                    }
                } else if let Some(last) = was.get(&place) {
                    let (last, approved) = (last.clone(), Some(last.clone()));
                    self.away.insert(
                        place,
                        Away {
                            last,
                            approved,
                            by_tool: false,
                        },
                    );
                }
            }
        }
    }

    /// Someone saw these words as a tool's, and took them back. They can have written the same themselves, right after
    /// taking it away: the history keeps only the last of two saves, and then the word was there all the time.
    fn take_back_words(&mut self, mark: &Mark, after: &Said) {
        let place = mark.place.to_string();
        let (Some(approved), Some(is)) = (self.said.get_mut(&place), after.get(&place)) else {
            return;
        };
        let words = mark.did.iter().filter_map(|did| did["words"].as_array()).flatten();
        let added = words.filter(|word| word["what"] == "added");
        for word in added.flat_map(|word| word["text"].as_str().expect("it's text").split_whitespace()) {
            for name in [format!("text {word}"), format!("text link on {word}")] {
                if !is.contains_key(&name) {
                    approved.remove(&name);
                }
            }
        }
    }

    /// Whatever differs from what people made of the entry has a mark, for just that.
    pub fn check(&self, entry: &EntryView, marks: &Marks, context: &str) {
        let now = said(entry);
        let mut did: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
        for mark in &marks.marks {
            let whats = mark.did.iter().map(|did| did["what"].as_str().expect("it's text"));
            let whats: BTreeSet<&str> = whats.collect();
            for place in places(mark) {
                did.entry(place).or_default().extend(&whats);
            }
        }
        if did.contains_key(&Place::Entry.to_string()) {
            return;
        }
        let nothing = BTreeSet::new();
        let all: BTreeSet<&String> = now.keys().chain(self.said.keys()).collect();
        for place in all {
            let whats = did.get(place).unwrap_or(&nothing);
            let (is, was) = (now.get(place), self.said.get(place));
            let is_block = place.starts_with("block:");
            let wanted: BTreeSet<&str> = match (was, is) {
                (Some(_), None) if is_block => ["removed"].into(),
                (None, Some(_)) if is_block => ["added"].into(),
                (Some(was), Some(is)) => {
                    // Only a heading has a level, and what someone chose for another type goes with it.
                    let is_heading = |facts: &Facts| facts.get(TYPE).is_some_and(|ty| ty == "core/heading");
                    let has_level = is_heading(was) || is_heading(is);
                    let names = was.keys().chain(is.keys());
                    // A link that someone puts on a tool's word goes with the word, when nobody has kept that.
                    let is_on_nothing = |name: &str| {
                        let word = name.strip_prefix("text link on ").map(|word| format!("text {word}"));
                        word.is_some_and(|word| !was.contains_key(&word) && !is.contains_key(&word))
                    };
                    let names = names.filter(|name| has_level || *name != "setting:level");
                    let names: BTreeSet<&String> = names.filter(|name| !is_on_nothing(name)).collect();
                    let differ = names.into_iter().filter(|name| was.get(*name) != is.get(*name));
                    let what = |name: &str| match name.split(' ').next() {
                        Some("text") if place == TITLE => "value",
                        _ if name.starts_with("text") => "text",
                        _ => "",
                    };
                    differ
                        .map(|name| match what(name) {
                            "" => name.as_str(),
                            what => what,
                        })
                        .collect()
                }
                _ => ["value"].into(),
            };
            let missing: Vec<_> = wanted.difference(whats).collect();
            assert!(
                missing.is_empty(),
                "{context}: {place} has no mark for {missing:?}, only {whats:?}\npeople: {was:?}\nnow:    {is:?}\n\
                 marks: {:#}",
                marks.to_json()
            );
        }
    }
}

/// Someone who changes a page in every way there is, also with ids that were used before.
pub struct Writer<'p> {
    /// What their words start with, so that everybody's words are their own.
    pub letter: char,
    pub pick: &'p dyn Fn(usize) -> usize,
}

/// Elements and texts that were on the page once.
#[derive(Debug, Default)]
pub struct Before {
    elements: Vec<Json>,
    texts: Vec<(String, Json)>,
    words: usize,
}

impl Before {
    /// Remember everything on the page.
    pub fn remember(&mut self, entry: &EntryView) {
        for element in entry.page.elements() {
            let json = element.to_json();
            if element.text().is_some() {
                self.texts.push((element.id().to_string(), json["props"].clone()));
            }
            if self.elements.last() != Some(&json) {
                self.elements.push(json);
            }
        }
        let first = self.elements.len().saturating_sub(120);
        self.elements.drain(..first);
        let first = self.texts.len().saturating_sub(120);
        self.texts.drain(..first);
    }
}

impl Writer<'_> {
    fn word(&self, before: &mut Before) -> String {
        before.words += 1;
        format!("{}{}", self.letter, before.words)
    }

    /// Some of the words, and new ones among them. Sometimes one becomes a link.
    fn write(&self, props: &Map<String, Json>, before: &mut Before) -> (String, Json) {
        let pick = self.pick;
        let text = props.get("text").and_then(Json::as_str).unwrap_or_default();
        let mut words: Vec<String> = text.split_whitespace().map(str::to_owned).collect();
        let mut links: BTreeMap<String, Json> = BTreeMap::new();
        let characters: Vec<char> = text.chars().collect();
        for mark in props.get("marks").and_then(Json::as_array).into_iter().flatten() {
            let at = |name: &str| usize::try_from(mark[name].as_u64().unwrap()).unwrap();
            let on: String = characters[at("from")..at("to")].iter().collect();
            links.insert(on, mark["href"].clone());
        }
        for _ in 0..=pick(2) {
            match pick(5) {
                0 if !words.is_empty() => drop(words.remove(pick(words.len()))),
                1 if !words.is_empty() => {
                    let on = &words[pick(words.len())];
                    if pick(3) == 0 {
                        links.remove(on);
                    } else {
                        let to = format!("https://{}.example", self.word(before));
                        links.insert(on.clone(), to.into());
                    }
                }
                _ => words.insert(pick(words.len() + 1), self.word(before)),
            }
        }
        let mut at = 0;
        let mut marks = Vec::new();
        for word in &words {
            let to = at + word.len();
            if let Some(href) = links.get(word) {
                marks.push(json!({ "type": "link", "from": at, "to": to, "href": href }));
            }
            at = to + 1;
        }
        (words.join(" "), marks.into())
    }

    fn new_text(&self, ty: &str, before: &mut Before) -> Json {
        let (text, marks) = self.write(&Map::new(), before);
        let mut props = json!({ "text": text, "marks": marks });
        if ty == "core/heading" {
            props["level"] = (1 + (self.pick)(6)).into();
        }
        json!({ "type": ty, "props": props })
    }

    fn new_element(&self, before: &mut Before) -> Json {
        let pick = self.pick;
        match pick(5) {
            0 => {
                let items: Vec<Json> = (0..=pick(2)).map(|_| self.new_text("core/list-item", before)).collect();
                json!({ "type": "core/list", "props": { "ordered": pick(2) == 0 }, "slots": { "default": items } })
            }
            1 => {
                let inside = [self.new_text("core/paragraph", before)];
                json!({ "type": "core/quote", "slots": { "default": inside } })
            }
            2 => self.new_text("core/heading", before),
            _ => self.new_text("core/paragraph", before),
        }
    }

    /// The same element with something else in it: other words or settings, another type, or without something
    /// that was inside it.
    fn changed(&self, element: &mut Json, before: &mut Before) {
        let pick = self.pick;
        let inside = element["slots"]["default"].as_array().map_or(0, Vec::len);
        if element["slots"].is_null() {
            element.as_object_mut().unwrap().remove("slots");
        }
        if inside > 0 && pick(3) > 0 {
            let children = element["slots"]["default"].as_array_mut().unwrap();
            let index = pick(inside);
            match pick(4) {
                0 => drop(children.remove(index)),
                1 => children.rotate_left(1),
                _ => self.changed(&mut children[index], before),
            }
            return;
        }
        let ty = element["type"].as_str().unwrap().to_owned();
        match (ty.as_str(), pick(3)) {
            ("core/paragraph", 0) => {
                element["type"] = "core/heading".into();
                element["props"]["level"] = (1 + pick(6)).into();
            }
            ("core/heading", 0) => {
                element["type"] = "core/paragraph".into();
                element["props"].as_object_mut().unwrap().remove("level");
            }
            ("core/heading", 1) => element["props"]["level"] = (1 + pick(6)).into(),
            ("core/list", _) => element["props"]["ordered"] = (pick(2) == 0).into(),
            ("core/quote", _) => {}
            _ => {
                let (text, marks) = self.write(element["props"].as_object().unwrap(), before);
                element["props"]["text"] = text.into();
                element["props"]["marks"] = marks;
            }
        }
    }

    /// One to three things to do with `entry`. Not all of them are possible.
    pub fn edits(&self, entry: &EntryView, before: &mut Before) -> Json {
        let pick = self.pick;
        let ids: Vec<String> = entry.page.elements().map(|one| one.id().to_string()).collect();
        let any = || ids.get(pick(ids.len().max(1))).cloned().unwrap_or("zzzzzzzzzz".into());
        let at = || match pick(6) {
            0 | 1 => json!({ "after": any() }),
            2 | 3 => json!({ "before": any() }),
            4 => json!({ "start_of": any() }),
            _ => json!({ "end_of": null }),
        };
        let mut edits = Vec::new();
        for _ in 0..=pick(3) {
            let id = any();
            let element = entry.page.elements().find(|one| one.id().as_str() == id);
            match pick(14) {
                0 => {
                    let (title, _) = self.write(json!({ "text": entry.title }).as_object().unwrap(), before);
                    edits.push(json!({ "do": "set_title", "title": title }));
                }
                1 => edits.push(json!({ "do": "set_field", "field": "price", "value": pick(5) })),
                2 => edits.push(json!({ "do": "insert", "block": self.new_element(before), "at": at() })),
                3 | 4 => edits.push(json!({ "do": "remove", "block": id })),
                // Taken away and put back, with the same id and something else in it.
                5 | 6 => {
                    let Some(element) = element else { continue };
                    let mut again = element.to_json();
                    self.changed(&mut again, before);
                    let place = json!({ "after": id });
                    edits.push(json!({ "do": "insert", "block": paragraph_here(), "at": place }));
                    edits.push(json!({ "do": "remove", "block": id }));
                    edits.push(json!({ "do": "insert", "block": again, "at": { "after": HERE } }));
                    edits.push(json!({ "do": "remove", "block": HERE }));
                }
                // Something that was there once.
                7 | 8 if !before.elements.is_empty() => {
                    let mut again = before.elements[pick(before.elements.len())].clone();
                    if pick(2) == 0 {
                        self.changed(&mut again, before);
                    }
                    edits.push(json!({ "do": "insert", "block": again, "at": at() }));
                }
                9 => edits.push(json!({ "do": "move", "block": id, "at": at() })),
                10 => {
                    let settings = json!({ "level": 1 + pick(6) });
                    edits.push(json!({ "do": "set", "block": id, "settings": settings }));
                }
                11 => {
                    // A text it had before.
                    let texts: Vec<_> = before.texts.iter().filter(|(one, _)| *one == id).collect();
                    if texts.is_empty() {
                        continue;
                    }
                    let props = &texts[pick(texts.len())].1;
                    let marks = props.get("marks").cloned().unwrap_or(json!([]));
                    edits.push(json!({ "do": "replace_text", "block": id, "text": props["text"], "marks": marks }));
                }
                _ => {
                    let Some(element) = element.filter(|element| element.text().is_some()) else {
                        continue;
                    };
                    let (text, marks) = self.write(element.props(), before);
                    edits.push(json!({ "do": "replace_text", "block": id, "text": text, "marks": marks }));
                }
            }
        }
        edits.into()
    }
}

/// A paragraph that holds a place for a moment.
const HERE: &str = "placeplace";

fn paragraph_here() -> Json {
    json!({ "id": HERE, "type": "core/paragraph", "props": { "text": "" } })
}
