//! A third review of 0.2.2: taking back on pages with headings, lists and quotes, by several people and tools, with undo of an
//! undo, of a session, and while somebody else saves.
//!
//! `COMPONENTOR_DUMP=/some/file HISTORIES=2000 cargo test -p componentor-storage-conformance --test patch_2_review_3` writes what
//! came of each step, to compare with another version.

#[allow(dead_code, reason = "others use more of it")]
mod memory;

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::Arc;

use componentor_core::Error;
use componentor_core::access::{Caller, Permissions};
use componentor_core::operations::{Content, EntryEdit, EntryView, NewEntry, Place};
use componentor_core::page::{self, Effort};
use componentor_storage_conformance::World;
use componentor_storage_conformance::operations::{Office, ai};
use memory::{Memory, run};
use serde_json::{Value as Json, json};

const EVERYTHING: Permissions = Permissions {
    read: true,
    write: true,
    trash: true,
    types: true,
    upload: true,
    templates: true,
    css: true,
    plugins: true,
    publish: true,
};

/// The same in three ways each, as somebody who edits a text would write it.
const SENTENCES: [[&str; 3]; 12] = [
    [
        "We bake our bread every morning in the old mill by the river.",
        "Every morning we bake our bread in the old mill by the river.",
        "Our bread is baked fresh each morning in the old mill down by the river.",
    ],
    [
        "The shop is open from 8 to 16 on weekdays and from 9 to 14 on Saturdays.",
        "On weekdays the shop is open from 8 to 16, and on Saturdays from 9 to 14.",
        "We are open 8 to 16 on weekdays. On Saturdays we close at 14.",
    ],
    [
        "You can order a cake by phone or in the shop, at least two days before you need it.",
        "Order your cake at least two days ahead, by phone or in the shop.",
        "If you need a cake, please order it in the shop or by phone two days before.",
    ],
    [
        "All of our flour comes from farms in the valley.",
        "Our flour comes only from farms in the valley.",
        "We buy all of the flour from farmers here in the valley.",
    ],
    [
        "The rye bread has been made from the same sourdough since 1987.",
        "Since 1987, the rye bread has been made from the same sourdough.",
        "We have used the same sourdough for the rye bread since 1987.",
    ],
    [
        "If you have an allergy, ask us, and we will tell you what is in it.",
        "Ask us what is in it if you have an allergy.",
        "Do you have an allergy? Ask us, and we will be happy to help.",
    ],
    [
        "Vi baker brødet hver morgen i den gamle mølla ved elva.",
        "Hver morgen baker vi brødet i den gamle mølla ved elva.",
        "Brødet blir bakt på nytt hver morgen, i den gamle mølla nede ved elva.",
    ],
    [
        "Du kan bestille kake på telefon eller i butikken, senest to dager før du trenger den.",
        "Bestill kaken senest to dager før, på telefon eller i butikken.",
        "Trenger du en kake, kan du bestille den i butikken eller på telefon to dager før.",
    ],
    [
        "Melet kommer fra gårder i dalen, og vi maler det selv.",
        "Vi maler melet selv, og det kommer fra gårder i dalen.",
        "Alt melet er fra gårder her i dalen, og det males hos oss.",
    ],
    [
        "Parking is free behind the mill, but there is not much room on Saturdays.",
        "You can park for free behind the mill, but on Saturdays there is not much room.",
        "Behind the mill there is free parking. It fills up early on Saturdays.",
    ],
    [
        "The coffee is from a small roastery in Oslo.",
        "Our coffee comes from a small roastery in Oslo.",
        "We serve coffee from a small roastery in Oslo.",
    ],
    [
        "Children are welcome to see how the bread is made.",
        "Children may come and see how the bread is made.",
        "Bring the children, and they can see how we make the bread.",
    ],
];

struct Dice(Cell<u64>);

impl Dice {
    fn pick(&self, count: usize) -> usize {
        self.0.set(self.0.get().wrapping_add(0x9E37_79B9_7F4A_7C15));
        let mut word = self.0.get();
        word = (word ^ (word >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        word = (word ^ (word >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        usize::try_from((word ^ (word >> 31)) % count as u64).unwrap()
    }

    fn one<'a, T>(&self, all: &'a [T]) -> &'a T {
        &all[self.pick(all.len())]
    }
}

/// A request that may do so much work.
fn content<'a>(office: &'a Office<'a, Memory>, storage: &'a Memory, steps: usize) -> Content<'a, Memory, World> {
    Content::within(
        storage,
        office.world(),
        page::Elements::built_in(),
        Arc::new(Effort::with_only(steps)),
    )
}

fn words_of(text: &str) -> impl Iterator<Item = &str> {
    text.split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
}

/// Each element: its type, its settings without the text, and its text with marks.
type Elements = BTreeMap<String, (Json, Option<Json>)>;

fn elements(entry: &EntryView) -> Elements {
    let mut found = Elements::new();
    let page = entry.page.to_json();
    let mut waiting = vec![&page];
    while let Some(next) = waiting.pop() {
        match next {
            Json::Array(all) => waiting.extend(all),
            Json::Object(one) => {
                if let Some(id) = one.get("id").and_then(Json::as_str) {
                    let mut props = one.get("props").cloned().unwrap_or_default();
                    let mut text = None;
                    if let Some(props) = props.as_object_mut()
                        && let Some(said) = props.remove("text")
                    {
                        let marks = props.remove("marks").unwrap_or(json!([]));
                        text = Some(json!({ "text": said, "marks": marks }));
                    }
                    found.insert(id.to_owned(), (json!([one["type"], props]), text));
                }
                waiting.extend(one.iter().filter(|(key, _)| *key != "props").map(|(_, value)| value));
            }
            _ => {}
        }
    }
    found.insert(
        "title".into(),
        (Json::Null, Some(json!({ "text": entry.title, "marks": [] }))),
    );
    found
}

fn all_words(entry: &EntryView) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for (_, text) in elements(entry).values() {
        if let Some(text) = text {
            found.extend(words_of(text["text"].as_str().unwrap()).map(str::to_owned));
        }
    }
    found
}

struct Writer {
    dice: Dice,
    next: Cell<usize>,
    is_ordinary: bool,
    /// Whether texts are full of links, of which several go to the same place.
    has_links: bool,
    /// How many edits there are at once.
    edits: usize,
}

impl Writer {
    fn word(&self, who: char) -> String {
        self.next.set(self.next.get() + 1);
        format!("{who}{}x", self.next.get())
    }

    fn text(&self, who: char, count: usize) -> String {
        if self.is_ordinary {
            let some: Vec<&str> = (0..=count / 4)
                .map(|_| self.dice.one(self.dice.one(&SENTENCES)))
                .copied()
                .collect();
            return some.join(" ");
        }
        (0..count).map(|_| self.word(who)).collect::<Vec<_>>().join(" ")
    }

    fn rewritten(&self, who: char, was: &str) -> String {
        let dice = &self.dice;
        if self.is_ordinary {
            let mut now = was.to_owned();
            for _ in 0..=dice.pick(3) {
                let all = dice.one(&SENTENCES);
                if let Some(one) = all.iter().find(|one| now.contains(**one)) {
                    let other = dice.one(all);
                    now = now.replacen(one, other, 1);
                } else if dice.pick(4) == 0 {
                    now = format!("{now} {}", dice.one(all));
                } else if dice.pick(3) == 0 && was.contains("bread") {
                    now = now.replacen("bread", "loaves", 1);
                }
            }
            return now;
        }
        let mut words: Vec<String> = was.split(' ').map(str::to_owned).collect();
        for _ in 0..=dice.pick(3) {
            let at = [0, words.len().saturating_sub(1), dice.pick(words.len() + 1)][dice.pick(3)];
            match dice.pick(5) {
                0 if at < words.len() && words.len() > 1 => drop(words.remove(at)),
                1 if at < words.len() => {
                    let word = words.remove(at);
                    words.insert(dice.pick(words.len() + 1), word);
                }
                2 | 3 if at < words.len() => words[at] = self.word(who),
                _ => words.insert(at, self.word(who)),
            }
        }
        words.join(" ")
    }

    fn marks(&self, who: char, text: &str) -> Json {
        let length = text.chars().count();
        if self.has_links {
            let ends = text.chars().chain([' ']).enumerate();
            let ends = ends.filter(|(_, character)| *character == ' ').map(|(index, _)| index);
            let (mut from, mut marks) = (0, Vec::new());
            for to in ends {
                if to > from && self.dice.pick(3) > 0 {
                    let href = format!("https://{}.example", self.dice.pick(4));
                    marks.push(json!({ "type": "link", "from": from, "to": to, "href": href }));
                }
                from = to + 1;
            }
            return marks.into();
        }
        let mut marks = Vec::new();
        for kind in ["bold", "link"] {
            if length > 3 && self.dice.pick(5) == 0 {
                let from = self.dice.pick(length - 1);
                let mut mark = json!({ "type": kind, "from": from, "to": (from + 1 + self.dice.pick(12)).min(length) });
                if kind == "link" {
                    mark["href"] = format!("https://{who}{}.example", self.dice.pick(2)).into();
                }
                marks.push(mark);
            }
        }
        marks.into()
    }

    fn edits(&self, who: char, entry: &EntryView, been: &BTreeMap<String, Vec<Json>>) -> Json {
        let dice = &self.dice;
        let there = elements(entry);
        let ids: Vec<&String> = there.keys().filter(|id| *id != "title").collect();
        let is = |id: &str, ty: &str| there[id].0[0] == ty;
        let paragraph = |text: String| json!({ "type": "core/paragraph", "props": { "text": text } });
        let mut edits = Vec::new();
        for _ in 0..=dice.pick(self.edits) {
            let Some(id) = (!ids.is_empty()).then(|| *dice.one(&ids)) else {
                edits.push(json!({ "do": "insert", "block": paragraph(self.text(who, 5)), "at": { "end_of": null } }));
                break;
            };
            let next_to = json!({ (["after", "before"][dice.pick(2)]): dice.one(&ids) });
            let at = if dice.pick(4) == 0 {
                json!({ "end_of": null })
            } else {
                next_to
            };
            edits.push(match dice.pick(14) {
                0 => json!({ "do": "set_title", "title": self.rewritten(who, &entry.title) }),
                1 => json!({ "do": "remove", "block": id }),
                2 | 3 => json!({ "do": "move", "block": id, "at": at }),
                4 => json!({ "do": "insert", "block": paragraph(self.text(who, 5)), "at": at }),
                5 => {
                    let item = |text| json!({ "type": "core/list-item", "props": { "text": text } });
                    let items = json!([item(self.text(who, 2)), item(self.text(who, 3))]);
                    json!({ "do": "insert", "block": { "type": "core/list", "slots": { "default": items } }, "at": at })
                }
                6 if is(id, "core/heading") => {
                    json!({ "do": "set", "block": id, "settings": { "level": 2 + dice.pick(3) } })
                }
                6 if is(id, "core/list") => {
                    json!({ "do": "set", "block": id, "settings": { "ordered": dice.pick(2) == 0 } })
                }
                _ => {
                    let Some(text) = &there[id].1 else { continue };
                    let old = been.get(id.as_str()).filter(|_| dice.pick(5) == 0);
                    let new = old.map(|old| dice.one(old).clone()).unwrap_or_else(|| {
                        let text = self.rewritten(who, text["text"].as_str().unwrap());
                        json!({ "marks": self.marks(who, &text), "text": text })
                    });
                    json!({ "do": "replace_text", "block": id, "text": new["text"], "marks": new["marks"] })
                }
            });
        }
        edits.into()
    }
}

#[derive(Debug, Default)]
struct Seen {
    taken_back: usize,
    refused: usize,
    all_back: usize,
    alone: usize,
    changes: usize,
    sessions: usize,
    meanwhile: usize,
    shown_otherwise: usize,
    marks: usize,
    never_was: usize,
    never_was_ordinary: usize,
    shown: usize,
}

struct Known {
    been: BTreeMap<String, Vec<Json>>,
    /// Who put each word there last: whether it was a tool.
    by_tool: BTreeMap<String, bool>,
    /// The same for elements, and for those that aren't there now, whether a tool took them away.
    made_by_tool: BTreeMap<String, bool>,
    gone_by_tool: BTreeMap<String, bool>,
}

impl Known {
    fn see(&mut self, was: Option<&EntryView>, now: &EntryView, tool: Option<bool>) {
        let words = was.map(all_words).unwrap_or_default();
        for word in all_words(now).difference(&words) {
            let by = tool.or_else(|| self.by_tool.get(word).copied()).unwrap_or(false);
            self.by_tool.insert(word.clone(), by);
        }
        let before = was.map(elements).unwrap_or_default();
        let after = elements(now);
        for (id, (_, text)) in &after {
            if let Some(text) = text {
                self.been.entry(id.clone()).or_default().push(text.clone());
            }
            if !before.contains_key(id) {
                let by = tool.or_else(|| self.made_by_tool.get(id).copied()).unwrap_or(false);
                self.made_by_tool.insert(id.clone(), by);
                self.gone_by_tool.remove(id);
            }
        }
        for id in before.keys().filter(|id| !after.contains_key(*id)) {
            self.gone_by_tool.insert(id.clone(), tool.unwrap_or(false));
        }
    }

    /// `now` came of taking back what tools did in `was`.
    fn check(&self, was: &EntryView, now: &EntryView, why: &str) -> Result<(), String> {
        for (id, (_, text)) in elements(now) {
            if let Some(text) = text
                && !self.been.get(&id).is_some_and(|been| been.contains(&text))
            {
                return Err(format!("{why}: {id} never said {text}, only {:?}", self.been.get(&id)));
            }
        }
        if let Some(word) = all_words(was)
            .difference(&all_words(now))
            // A tool's word that a person wrote again goes with it, because the text is what the tool made of it.
            .find(|word| !self.by_tool[*word] && word.starts_with('p'))
        {
            return Err(format!(
                "{why}: the person's word {word} is lost\n was {}\n now {}",
                was.page.to_json(),
                now.page.to_json()
            ));
        }
        let there = elements(now);
        if let Some(id) = elements(was)
            .keys()
            .find(|id| !there.contains_key(*id) && !self.made_by_tool[*id])
        {
            return Err(format!("{why}: the person's element {id} is lost"));
        }
        Ok(())
    }
}

async fn edit(office: &Office<'_, Memory>, by: &Caller, entry: &EntryView, edits: &Json) -> Option<EntryView> {
    let edits = EntryEdit::list_from_json(edits).ok()?;
    let edited = office.content().edit(by, entry.id, entry.version, &edits).await;
    edited.ok().map(|edited| edited.entry)
}

fn outcome(done: &Result<EntryView, Error>) -> String {
    match done {
        Ok(entry) => format!("ok {} {}", entry.title, entry.page.to_json()),
        Err(Error::Overtaken(_)) => "overtaken".into(),
        Err(error) => format!("error {error}"),
    }
}

async fn history(seed: u64, seen: &mut Seen, wrong: &mut Vec<String>, out: &mut String) {
    let storage = Memory::default();
    let office = Office::open(&storage).await;
    let (ada, ben) = (office.person("editor").await, office.person("administrator").await);
    let tools = [ai(&ada, "one", EVERYTHING), ai(&ben, "two", EVERYTHING)];
    let is_ordinary = seed % 3 == 2;
    let writer = Writer {
        dice: Dice(Cell::new(seed.wrapping_mul(0xA076_1D64_78BD_642F))),
        next: Cell::new(0),
        is_ordinary,
        has_links: seed % 5 == 4,
        edits: if seed % 5 == 3 { 12 } else { 2 },
    };
    let dice = &writer.dice;
    let long = if seed % 8 == 1 { 520 } else { 8 };
    let of = |ty: &str, count| json!({ "type": ty, "props": { "text": writer.text('p', count) } });
    let root = json!([
        { "type": "core/heading", "props": { "text": writer.text('p', 2), "level": 2 } },
        of("core/paragraph", long),
        { "type": "core/list", "slots": { "default": [of("core/list-item", 3), of("core/list-item", 3)] } },
        { "type": "core/quote", "slots": { "default": [of("core/paragraph", 5)] } },
        of("core/paragraph", 6),
    ]);
    let new = NewEntry {
        post_type: "post".into(),
        title: writer.text('p', 3),
        content: Some(json!({ "root": root })),
        ..NewEntry::default()
    };
    let mut now = office.content().create(&ada, &new).await.unwrap();
    let (id, first_version) = (now.id, now.version);
    let mut known = Known {
        been: BTreeMap::new(),
        by_tool: BTreeMap::new(),
        made_by_tool: BTreeMap::new(),
        gone_by_tool: BTreeMap::new(),
    };
    known.see(None, &now, Some(false));
    // The page before the first tool, while only tools have worked on it since.
    let mut untouched: Option<EntryView> = None;
    let (mut has_kept, mut has_tools) = (false, false);
    for step in 0..12 {
        let why = format!("seed {seed} step {step}");
        office.world().pass(*dice.one(&[1_000, 60_000, 3_600_000]));
        let person = [&ada, &ben][dice.pick(2)];
        let steps = *dice.one(&[0, 100, 10_000, Effort::most(), Effort::most(), Effort::most()]);
        if std::env::var("COMPONENTOR_DUMP").is_ok() {
            for steps in [0, 300, 5_000, 100_000, Effort::most()] {
                let marks = content(&office, &storage, steps)
                    .marks(&ada, id)
                    .await
                    .unwrap()
                    .to_json();
                let _ = writeln!(out, "{seed} {step} marks {steps} {marks}");
            }
            let compared = office.content().compare(&ada, id, first_version, now.version).await;
            let _ = writeln!(out, "{seed} {step} compared {}", compared.unwrap_or_default());
        }
        match dice.pick(20) {
            0..=6 => {
                let edits = writer.edits('t', &now, &known.been);
                let Some(next) = edit(&office, dice.one(&tools), &now, &edits).await else {
                    continue;
                };
                if untouched.is_none() {
                    untouched = (!has_tools && !has_kept).then(|| now.clone());
                }
                has_tools = true;
                known.see(Some(&now), &next, Some(true));
                now = next;
                let _ = writeln!(out, "{seed} {step} tool {}", now.page.to_json());
            }
            7..=11 => {
                let edits = writer.edits('p', &now, &known.been);
                let Some(next) = edit(&office, person, &now, &edits).await else {
                    continue;
                };
                known.see(Some(&now), &next, Some(false));
                now = next;
                untouched = None;
                let _ = writeln!(out, "{seed} {step} person {}", now.page.to_json());
            }
            12..=16 => {
                let ids: Vec<Place> = now.page.elements().map(|one| Place::Block(one.id())).collect();
                let one = (dice.pick(3) > 0 && !ids.is_empty()).then(|| [dice.one(&ids).clone()]);
                let looked_at = now.version;
                let marks = content(&office, &storage, steps).marks(person, id).await.unwrap();
                // Mostly one that is marked. Not when it's to be compared with another version, which can mark others.
                let marked: Vec<Place> = marks.marks.iter().map(|mark| mark.place.clone()).collect();
                let is_marked = one.is_some() && seed.is_multiple_of(2) && !marked.is_empty();
                let one = if is_marked {
                    Some([dice.one(&marked).clone()])
                } else {
                    one
                };
                let marks = marks.to_json();
                for mark in marks["marks"].as_array().unwrap() {
                    let place = mark["place"].as_str().unwrap().trim_start_matches("block:");
                    for did in mark["did"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|did| did["what"] == "text")
                    {
                        seen.marks += 1;
                        if !known.been[place].iter().any(|been| been["text"] == did["was"]["text"]) {
                            seen.never_was += 1;
                            seen.never_was_ordinary += usize::from(is_ordinary);
                            if is_ordinary && seen.never_was_ordinary < 6 {
                                eprintln!("NEVER {why}: {}", did["was"]["text"]);
                            }
                        }
                    }
                }
                // Somebody else saves while this is taken back.
                let meanwhile = dice.pick(3) == 0;
                if meanwhile {
                    let was = storage.now();
                    let edits = writer.edits('p', &now, &known.been);
                    if let Some(next) = edit(&office, [&ada, &ben][dice.pick(2)], &now, &edits).await {
                        known.see(Some(&now), &next, Some(false));
                        now = next;
                        untouched = None;
                        storage.come_between(was);
                        seen.meanwhile += 1;
                    }
                }
                let places = one.as_ref().map(<[Place; 1]>::as_slice);
                let done = content(&office, &storage, steps)
                    .undo_marks(person, id, looked_at, places)
                    .await;
                storage.all_is_said();
                // When there was nothing to take back, the answer is from before the other one saved.
                let done = match done {
                    Ok(_) => office.content().get(&ada, id).await,
                    Err(error) => Err(error),
                };
                let _ = writeln!(out, "{seed} {step} undo {places:?} {}", outcome(&done));
                let Ok(next) = done else {
                    assert!(matches!(done, Err(Error::Overtaken(_))), "{why}: {done:?}");
                    let still = office.content().get(&ada, id).await.unwrap();
                    assert!(
                        still.page == now.page && still.title == now.title,
                        "{why}: it was refused and still stored"
                    );
                    seen.refused += 1;
                    // Then something a person did must be in the way, not only tools.
                    if let Some(first) = &untouched {
                        wrong.push(format!("{why}: refused with only tools since {}", first.page.to_json()));
                    }
                    continue;
                };
                seen.taken_back += 1;
                if !is_ordinary && let Err(error) = known.check(&now, &next, &why) {
                    wrong.push(error);
                    return;
                }
                if is_ordinary {
                    for (id, (_, text)) in elements(&next) {
                        if text.as_ref().is_some_and(|text| !known.been[&id].contains(text)) {
                            wrong.push(format!("{why}: {id} never said {text:?}"));
                            return;
                        }
                    }
                }
                let left = office.content().marks(&ada, id).await.unwrap().to_json();
                match &one {
                    None => {
                        seen.all_back += 1;
                        has_tools = false;
                        if left["marks"] != json!([]) {
                            wrong.push(format!("{why}: all is taken back and this is marked: {left}"));
                        }
                        if !has_kept && !is_ordinary {
                            let theirs = all_words(&next)
                                .into_iter()
                                .find(|word| word.starts_with('t') && known.by_tool[word]);
                            if let Some(word) = theirs {
                                wrong.push(format!("{why}: all is taken back, and the tool's {word} is there"));
                                return;
                            }
                            let there = elements(&next);
                            let gone = known.gone_by_tool.iter();
                            if let Some((id, _)) = gone
                                .clone()
                                .find(|(id, by)| **by && !there.contains_key(*id) && !known.made_by_tool[*id])
                            {
                                wrong.push(format!(
                                    "{why}: all is taken back, and {id} that a tool took away isn't there"
                                ));
                                return;
                            }
                        }
                        if let Some(first) = &untouched {
                            seen.alone += 1;
                            if first.page.to_json()["root"] != next.page.to_json()["root"] || first.title != next.title
                            {
                                wrong.push(format!(
                                    "{why}: only tools did something, and it isn't as before\n {}\n {}",
                                    first.page.to_json(),
                                    next.page.to_json()
                                ));
                            }
                        }
                    }
                    Some([place]) => {
                        let place = place.to_string();
                        let is_there = |marks: &Json| {
                            marks["marks"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .any(|mark| mark["place"] == *place)
                        };
                        // What had no mark isn't taken back, also when it gets one meanwhile.
                        if is_there(&left) && is_there(&marks) {
                            wrong.push(format!(
                                "{why}: {place} is taken back and marked: {left}\n was {}\n now {}\n looked {marks}",
                                now.page.to_json(),
                                next.page.to_json()
                            ));
                        }
                        // What the mark said it was, if it said so.
                        let mark = marks["marks"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .find(|mark| mark["place"] == *place);
                        let did = mark.into_iter().flat_map(|mark| mark["did"].as_array().unwrap());
                        let said = did
                            .filter(|did| did["what"] == "text")
                            .map(|did| did["was"]["text"].clone())
                            .next();
                        let there = elements(&next);
                        if let Some(said) = said.filter(|_| !meanwhile)
                            && let Some((_, Some(text))) = there.get(place.trim_start_matches("block:"))
                        {
                            seen.shown += 1;
                            if text["text"] != said {
                                seen.shown_otherwise += 1;
                                if seen.shown_otherwise < 6 {
                                    eprintln!(
                                        "{why} ({steps} steps): the mark says it was {said}, and it became {}",
                                        text["text"]
                                    );
                                }
                            }
                        }
                    }
                }
                known.see(Some(&now), &next, None);
                untouched = None;
                now = next;
            }
            17 | 18 => {
                let all = office.content().history(person, id).await.unwrap();
                let one = dice.one(&all);
                if all.iter().position(|other| other.change == one.change) == Some(all.len() - 1) {
                    continue;
                }
                let is_tools = one.to_json().to_string().contains("Claude") && one.action.as_deref() != Some("undo");
                let done = if dice.pick(3) == 0 {
                    seen.sessions += 1;
                    let done = office.content().undo_session(person, one.change).await;
                    match done {
                        Ok(_) => office.content().get(&ada, id).await,
                        Err(error) => Err(error),
                    }
                } else {
                    seen.changes += 1;
                    office.content().undo(person, id, one.change).await
                };
                let _ = writeln!(out, "{seed} {step} change {}", outcome(&done));
                let still = office.content().get(&ada, id).await.unwrap();
                match done {
                    Ok(next) => {
                        if is_tools
                            && !is_ordinary
                            && let Err(error) = known.check(&now, &next, &why)
                        {
                            wrong.push(format!("a change: {error}"));
                            return;
                        }
                        for (id, (_, text)) in elements(&next) {
                            if text.as_ref().is_some_and(|text| !known.been[&id].contains(text)) {
                                wrong.push(format!("{why}: {id} never said {text:?}"));
                                return;
                            }
                        }
                        if next.page.elements().count() == 0 {
                            return;
                        }
                        known.see(Some(&now), &next, None);
                        now = next;
                    }
                    Err(_) => {
                        let same = still.page == now.page && still.title == now.title;
                        assert!(
                            same,
                            "{why}: {:?}\n{}\n{}",
                            outcome(&done),
                            now.to_json(),
                            still.to_json()
                        );
                    }
                }
                untouched = None;
                has_kept = true;
            }
            _ => {
                let marks = office.content().marks(person, id).await.unwrap().marks;
                if !marks.is_empty() && dice.pick(2) == 0 {
                    let one = [dice.one(&marks).place.clone()];
                    let kept = office
                        .content()
                        .keep(person, id, now.version, Some(&one))
                        .await
                        .unwrap();
                    let _ = writeln!(out, "{seed} {step} kept {one:?} {}", kept.to_json());
                    has_kept = true;
                    untouched = None;
                } else if dice.pick(3) == 0 {
                    let kept = office.content().keep(person, id, now.version, None).await.unwrap();
                    let _ = writeln!(out, "{seed} {step} kept {}", kept.to_json());
                    has_kept = true;
                    untouched = None;
                }
            }
        }
    }
}

#[test]
fn taking_back_is_right_on_pages_of_every_shape() {
    let histories = std::env::var("HISTORIES").map_or(100, |text| text.parse().unwrap());
    let (mut seen, mut wrong, mut out) = (Seen::default(), Vec::new(), String::new());
    run(async {
        for seed in 0..histories {
            history(seed, &mut seen, &mut wrong, &mut out).await;
        }
    });
    eprintln!("{seen:?}");
    if let Ok(path) = std::env::var("COMPONENTOR_DUMP") {
        std::fs::write(path, out).unwrap();
    }
    wrong.sort_by_key(String::len);
    let short = |text: &String| text.chars().take(1_500).collect::<String>();
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.iter().take(6).map(short).collect::<Vec<_>>().join("\n\n")
    );
}

fn links_to(text: &Json) -> BTreeSet<String> {
    let marks = text["marks"].as_array().unwrap().iter();
    marks
        .filter_map(|mark| Some(mark["href"].as_str()?.to_owned()))
        .collect()
}

/// A link that a person made is never said to be a tool's, and one that only a tool can have made is always named, however
/// much work may be done.
#[test]
fn links_are_named_as_whose_they_are() {
    let histories = std::env::var("HISTORIES").map_or(100, |text| text.parse().unwrap());
    let (mut named, mut hidden, mut wrong) = ([0; 2], [0; 2], Vec::new());
    run(async {
        for seed in 0..histories {
            let storage = Memory::default();
            let office = Office::open(&storage).await;
            let ada = office.person("editor").await;
            let tool = ai(&ada, "one", EVERYTHING);
            let writer = Writer {
                dice: Dice(Cell::new(seed)),
                next: Cell::new(0),
                is_ordinary: false,
                has_links: false,
                edits: 2,
            };
            let start = writer.text('p', if seed % 4 == 0 { 520 } else { 8 });
            let mut now = office.post(&ada, "Links", &[&start]).await;
            let block = now.page.root()[0].id().to_string();
            // Whether a person has ever put a link to there in the text.
            let mut by_person = BTreeSet::new();
            let mut said = json!({ "text": start, "marks": [] });
            for step in 0..6 {
                office.world().pass(3_600_000);
                let who = if step == 0 || writer.dice.pick(2) == 0 {
                    't'
                } else {
                    'p'
                };
                let text = writer.rewritten(who, said["text"].as_str().unwrap());
                let length = text.chars().count();
                // The links stay where the same words are, and there may be a new one.
                let mut marks: Vec<Json> = Vec::new();
                for mark in said["marks"].as_array().unwrap() {
                    let words: String = said["text"].as_str().unwrap().chars().collect::<Vec<_>>()
                        [mark["from"].as_u64().unwrap() as usize..mark["to"].as_u64().unwrap() as usize]
                        .iter()
                        .collect();
                    if let Some(at) = text.find(&words) {
                        let from = text[..at].chars().count();
                        marks.push(json!({ "type": "link", "from": from, "to": from + words.chars().count(), "href": mark["href"] }));
                    }
                }
                let from = writer.dice.pick(length);
                let to = (from + 1 + writer.dice.pick(12)).min(length);
                let is_free = marks.iter().all(|mark| {
                    mark["to"].as_u64().unwrap() < from as u64 || mark["from"].as_u64().unwrap() > to as u64
                });
                if is_free && writer.dice.pick(2) == 0 {
                    marks.push(json!({ "type": "link", "from": from, "to": to, "href": format!("https://{who}{step}.example") }));
                }
                marks.sort_by_key(|mark| mark["from"].as_u64());
                let new = json!({ "text": text, "marks": marks });
                let edits =
                    json!([{ "do": "replace_text", "block": block, "text": new["text"], "marks": new["marks"] }]);
                let Some(next) = edit(&office, if who == 't' { &tool } else { &ada }, &now, &edits).await else {
                    continue;
                };
                now = next;
                if who == 'p' {
                    by_person.extend(links_to(&new).difference(&links_to(&said)).cloned());
                }
                said = new;
                for (index, steps) in [0, Effort::most()].into_iter().enumerate() {
                    let marks = content(&office, &storage, steps)
                        .marks(&ada, now.id)
                        .await
                        .unwrap()
                        .to_json();
                    let did = marks["marks"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .flat_map(|mark| mark["did"].as_array().unwrap());
                    let links: Vec<Json> = did
                        .flat_map(|did| did["links"].as_array().cloned().unwrap_or_default())
                        .collect();
                    let to: BTreeSet<&str> = links.iter().filter_map(|link| link["now"].as_str()).collect();
                    if let Some(link) = to.iter().find(|to| to.starts_with("https://p")) {
                        wrong.push(format!(
                            "seed {seed} step {step} {steps}: {link} is a person's {links:?} {said}"
                        ));
                    }
                    for link in links_to(&said)
                        .iter()
                        .filter(|link| link.starts_with("https://t") && !by_person.contains(*link))
                    {
                        if to.contains(link.as_str()) {
                            named[index] += 1;
                        } else {
                            hidden[index] += 1;
                            if hidden[index] < 3 {
                                eprintln!("seed {seed} step {step} {steps}: {link} isn't named in {marks}");
                            }
                        }
                    }
                }
            }
        }
    });
    eprintln!("with no work and with all: named {named:?} hidden {hidden:?}");
    wrong.sort_by_key(String::len);
    assert!(wrong.is_empty(), "{} wrong: {}", wrong.len(), wrong[0]);
}

/// A person puts back what was there before a tool and writes a little more. Then nothing of the tool is left, also when the
/// paragraph is long.
#[test]
#[ignore = "it only tells what happens"]
fn what_a_person_puts_back_with_a_word_more_is_not_marked() {
    for (count, steps) in [(100, Effort::most()), (100, 0), (600, Effort::most())] {
        let storage = Memory::default();
        run(async {
            let office = Office::open(&storage).await;
            let ada = office.person("editor").await;
            let tool = ai(&ada, "one", EVERYTHING);
            let mut words: Vec<String> = (0..count).map(|word| format!("p{word}")).collect();
            let start = office.post(&ada, "Long", &[&words.join(" ")]).await;
            let block = start.page.root()[0].id().to_string();
            let write = |text: String| json!([{ "do": "replace_text", "block": block, "text": text }]);
            let back = format!("{} more", words.join(" "));
            words[1] = "tool".into();
            words[count - 2] = "tool".into();
            let now = edit(&office, &tool, &start, &write(words.join(" "))).await.unwrap();
            office.world().pass(3_600_000);
            let now = edit(&office, &ada, &now, &write(back)).await.unwrap();
            let marks = content(&office, &storage, steps).marks(&ada, now.id).await.unwrap();
            let undone = content(&office, &storage, steps)
                .undo_marks(&ada, now.id, now.version, None)
                .await;
            eprintln!(
                "{count} words, {steps} steps: {} marks, undo works: {}",
                marks.marks.len(),
                undone.is_ok()
            );
        });
    }
}

/// Somebody links words that a tool wrote. The words are the tool's, and the link isn't.
#[test]
fn a_persons_link_on_a_tools_words_is_the_persons() {
    let storage = Memory::default();
    run(async {
        let office = Office::open(&storage).await;
        let ada = office.person("editor").await;
        let tool = ai(&ada, "one", EVERYTHING);
        let start = office.post(&ada, "Bread", &["We bake bread."]).await;
        let block = start.page.root()[0].id().to_string();
        let text = "We bake bread. Order it in our shop.";
        let write = |marks: Json| json!([{ "do": "replace_text", "block": block, "text": text, "marks": marks }]);
        let now = edit(&office, &tool, &start, &write(json!([]))).await.unwrap();
        office.world().pass(3_600_000);
        let link = json!([{ "type": "link", "from": 27, "to": 35, "href": "https://shop.example" }]);
        edit(&office, &ada, &now, &write(link)).await.unwrap();
        for steps in [0, Effort::most()] {
            let marks = content(&office, &storage, steps)
                .marks(&ada, start.id)
                .await
                .unwrap()
                .to_json();
            let did = &marks["marks"][0]["did"][0];
            assert!(
                did["links"].is_null() || did["links"] == json!([]),
                "{steps} steps: {did}"
            );
        }
    });
}

/// What the marks say after a tool has written an ordinary sentence in another way.
#[test]
fn marks_of_an_ordinary_text_say_most_of_what_a_tool_wrote() {
    let (mut all, mut marked) = (0, 0);
    for paragraph in SENTENCES.chunks(3) {
        for way in 1..3 {
            let storage = Memory::default();
            run(async {
                let office = Office::open(&storage).await;
                let ada = office.person("editor").await;
                let tool = ai(&ada, "one", EVERYTHING);
                let was = paragraph.iter().map(|one| one[0]).collect::<Vec<_>>().join(" ");
                let now = paragraph.iter().map(|one| one[way]).collect::<Vec<_>>().join(" ");
                let start = office.post(&ada, "Bread", &[&was]).await;
                let block = start.page.root()[0].id().to_string();
                let edits = json!([{ "do": "replace_text", "block": block, "text": now }]);
                edit(&office, &tool, &start, &edits).await.unwrap();
                let marks = office.content().marks(&ada, start.id).await.unwrap().to_json();
                let mut line = String::new();
                let had: BTreeSet<&str> = words_of(&was).collect();
                for word in marks["marks"][0]["did"][0]["words"].as_array().unwrap() {
                    let text = word["text"].as_str().unwrap();
                    match word["what"].as_str().unwrap() {
                        "added" => {
                            line += &format!("[+{text}]");
                            marked += words_of(text).filter(|word| !had.contains(word)).count();
                        }
                        "removed" => line += &format!("[-{text}]"),
                        _ => line += text,
                    }
                }
                all += words_of(&now).filter(|word| !had.contains(word)).count();
                eprintln!("{line}\n");
            });
        }
    }
    eprintln!("{marked} of {all} words that weren't there are marked");
    assert!(marked * 10 >= all * 9);
}
