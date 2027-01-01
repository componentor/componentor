//! The two rules of marks and undo (record 0006, "As built"), over many random histories, with every size of what may be
//! spent on comparing.
//!
//! `HISTORIES=20000 cargo test --release -p componentor-storage-conformance --test marks_and_undo` tries that many.

#[allow(dead_code, reason = "others use more of it")]
mod memory;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use componentor_core::access::{Caller, Permissions};
use componentor_core::operations::{Content, EntryEdit, EntryView};
use componentor_core::page::{Effort, Elements};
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
/// So many that they can't all be compared one by one when the first and the last differ.
const LONG: usize = 520;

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

fn words_of(text: &str) -> impl Iterator<Item = &str> {
    let words = text.split(|character: char| !character.is_alphanumeric());
    words.filter(|word| !word.is_empty())
}

/// The words and marks of each paragraph.
fn texts(entry: &EntryView) -> Vec<(String, Json)> {
    let page = entry.page.to_json();
    let root = page["root"].as_array().unwrap().iter();
    root.map(|one| {
        let mut props = one["props"].clone();
        if props["marks"].is_null() {
            props["marks"] = json!([]);
        }
        (
            one["id"].as_str().unwrap().to_owned(),
            json!({ "text": props["text"], "marks": props["marks"] }),
        )
    })
    .collect()
}

struct History<'a> {
    dice: Dice,
    next: Cell<usize>,
    /// Whether everybody writes words that nobody else does, so that it's known whose each one is.
    is_known: bool,
    storage: &'a Memory,
    office: &'a Office<'a, Memory>,
    /// All that each paragraph has been.
    been: RefCell<BTreeMap<String, Vec<Json>>>,
}

impl History<'_> {
    /// A request, with one of many amounts of work that it may do.
    fn content(&self, steps: usize) -> Content<'_, Memory, World> {
        Content::within(
            self.storage,
            self.office.world(),
            Elements::built_in(),
            Arc::new(Effort::with_only(steps)),
        )
    }

    fn steps(&self) -> usize {
        *self
            .dice
            .one(&[0, 0, 10, 100, 1_000, 10_000, 1_000_000, Effort::most(), Effort::most()])
    }

    fn word(&self, who: char) -> String {
        if self.is_known {
            self.next.set(self.next.get() + 1);
            return format!("{who}{}x", self.next.get());
        }
        (*self.dice.one(&["a", "the", "bread", "ø", "p-1", "p-2", "14", "x,y"])).to_owned()
    }

    fn text(&self, who: char, count: usize) -> Json {
        let words: Vec<String> = (0..count).map(|_| self.word(who)).collect();
        json!({ "text": words.join(" "), "marks": [] })
    }

    /// The same text after somebody has worked on it.
    fn worked_on(&self, who: char, id: &str, was: &Json) -> Json {
        let dice = &self.dice;
        if dice.pick(4) == 0 {
            // Back to something that it was before.
            return dice.one(&self.been.borrow()[id]).clone();
        }
        let mut words: Vec<String> = was["text"].as_str().unwrap().split(' ').map(str::to_owned).collect();
        for _ in 0..=dice.pick(3) {
            // The ends often, so that much is between them.
            let at = [0, words.len().saturating_sub(1), dice.pick(words.len() + 1)][dice.pick(3)];
            match dice.pick(4) {
                0 if at < words.len() => drop(words.remove(at)),
                1 if at < words.len() => {
                    let word = words.remove(at);
                    words.insert(dice.pick(words.len() + 1), word);
                }
                2 if at < words.len() => words[at] = self.word(who),
                _ => words.insert(at, self.word(who)),
            }
        }
        let text = words.join(" ");
        let length = text.chars().count();
        let mut marks = Vec::new();
        for kind in ["bold", "link"] {
            if length > 3 && dice.pick(4) == 0 {
                let from = dice.pick(length - 1);
                let mut mark = json!({ "type": kind, "from": from, "to": (from + 1 + dice.pick(12)).min(length) });
                if kind == "link" {
                    mark["href"] = format!("https://{who}{}.example", dice.pick(2)).into();
                }
                marks.push(mark);
            }
        }
        json!({ "text": text, "marks": marks })
    }

    async fn edit(&self, by: &Caller, who: char, entry: &EntryView) -> EntryView {
        let mut edits = Vec::new();
        let there = texts(entry);
        for _ in 0..=self.dice.pick(2) {
            let (id, was) = self.dice.one(&there);
            let at = json!({ "after": self.dice.one(&there).0 });
            if there.len() > 2 && self.dice.pick(8) == 0 {
                edits.push(json!({ "do": "remove", "block": id }));
                break;
            }
            edits.push(match self.dice.pick(8) {
                0 if at["after"] != *id => json!({ "do": "move", "block": id, "at": at }),
                1 => {
                    let props = self.text(who, 5);
                    json!({ "do": "insert", "block": { "type": "core/paragraph", "props": props }, "at": at })
                }
                _ => {
                    let new = self.worked_on(who, id, was);
                    json!({ "do": "replace_text", "block": id, "text": new["text"], "marks": new["marks"] })
                }
            });
        }
        let edits = EntryEdit::list_from_json(&edits.into()).unwrap();
        let edited = self.office.content().edit(by, entry.id, entry.version, &edits).await;
        let entry = edited.unwrap().entry;
        self.remember(&entry);
        entry
    }

    fn remember(&self, entry: &EntryView) {
        let mut been = self.been.borrow_mut();
        for (id, text) in texts(entry) {
            been.entry(id).or_default().push(text);
        }
    }
}

/// What tools did to one paragraph and nobody has kept.
#[derive(Default)]
struct Touched {
    /// What it was before the first of it, when nobody else has changed it since.
    was: Option<Json>,
    /// Words of people that a tool put there again after a person took them away: those are the tool's.
    again: BTreeSet<String>,
}

/// How often each thing happened, so that it's known that they do.
#[derive(Debug, Default)]
struct Seen {
    undone: usize,
    exactly: usize,
    refused: usize,
    marked: usize,
    unknown: usize,
    was: usize,
}

/// Each text that a mark says was there before was there.
fn check_was(marks: &Json, been: &BTreeMap<String, Vec<Json>>, seen: &mut Seen, why: &str) {
    for mark in marks["marks"].as_array().unwrap() {
        let place = mark["place"].as_str().unwrap();
        let Some(id) = place.strip_prefix("block:") else {
            continue;
        };
        for did in mark["did"].as_array().unwrap() {
            let was = match did["what"].as_str().unwrap() {
                "text" => &did["was"],
                "removed" => &did["was"]["props"],
                _ => continue,
            };
            let marks = if was["marks"].is_null() {
                json!([])
            } else {
                was["marks"].clone()
            };
            let was = json!({ "text": was["text"], "marks": marks });
            assert!(been[id].contains(&was), "{why}: {was} was never there: {did}");
            seen.was += 1;
        }
    }
}

fn check_marks(marks: &Json, now: &EntryView, touched: &BTreeMap<String, Touched>, seen: &mut Seen, why: &str) {
    let there: BTreeMap<String, Json> = texts(now).into_iter().collect();
    for mark in marks["marks"].as_array().unwrap() {
        let place = mark["place"].as_str().unwrap();
        let Some(id) = place.strip_prefix("block:") else {
            continue;
        };
        let Some(text) = there.get(id) else { continue };
        for words in mark["did"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|did| did["words"].as_array())
        {
            let is = |word: &Json, what: &str| word["what"] == what;
            let said = |word: &Json| word["text"].as_str().unwrap().to_owned();
            let now: String = words.iter().filter(|word| !is(word, "removed")).map(said).collect();
            assert_eq!(text["text"], now, "{why}");
            seen.unknown += usize::from(words.iter().all(|word| is(word, "same")));
            for text in words.iter().filter(|word| is(word, "added")).map(said) {
                for word in words_of(&text) {
                    seen.marked += 1;
                    let is_again = touched.get(id).is_some_and(|touched| touched.again.contains(word));
                    assert!(
                        word.starts_with('t') || is_again,
                        "{why}: {word} is a person's, in {words:?}"
                    );
                }
            }
        }
    }
}

async fn history(seed: u64, seen: &mut Seen) {
    let storage = Memory::default();
    let office = Office::open(&storage).await;
    let (ada, ben) = (office.person("editor").await, office.person("administrator").await);
    let tools = [ai(&ada, "one", EVERYTHING), ai(&ben, "two", EVERYTHING)];
    let history = History {
        dice: Dice(Cell::new(seed.wrapping_mul(0xD1B5_4A32_D192_ED03))),
        next: Cell::new(0),
        is_known: !seed.is_multiple_of(3),
        storage: &storage,
        office: &office,
        been: RefCell::default(),
    };
    let dice = &history.dice;
    let long = if seed.is_multiple_of(4) { LONG } else { 9 };
    let first: Vec<String> = [long, 6, 3]
        .map(|count| history.text('p', count)["text"].as_str().unwrap().to_owned())
        .into();
    let mut now = office
        .post(&ada, "The title", &first.iter().map(String::as_str).collect::<Vec<_>>())
        .await;
    history.remember(&now);
    let id = now.id;
    let mut touched: BTreeMap<String, Touched> = BTreeMap::new();
    for step in 0..10 {
        let why = format!("seed {seed} step {step}");
        office.world().pass(*dice.one(&[1_000, 3_600_000]));
        let person = [&ada, &ben][dice.pick(2)];
        let before: BTreeMap<String, Json> = texts(&now).into_iter().collect();
        let by_tool = dice.pick(2) == 0;
        if by_tool {
            now = history.edit(dice.one(&tools), 't', &now).await;
        } else if dice.pick(3) > 0 {
            now = history.edit(person, 'p', &now).await;
        } else {
            // Take it back, all of it or one place.
            let steps = history.steps();
            let marks = history.content(steps).marks(person, id).await.unwrap();
            let one = (!marks.marks.is_empty() && dice.pick(4) > 0).then(|| [dice.one(&marks.marks).place.clone()]);
            let undone = history
                .content(steps)
                .undo_marks(person, id, now.version, one.as_ref().map(|one| one.as_slice()))
                .await;
            match undone {
                Ok(undone) => {
                    let after = texts(&undone.entry);
                    for (id, text) in &after {
                        // Rule 1: it's exactly something that it was.
                        assert!(
                            history.been.borrow()[id].contains(text),
                            "{why}: {text} was never there. It was {:?}",
                            history.been.borrow()[id]
                        );
                        if before.get(id) == Some(text) {
                            continue;
                        }
                        seen.undone += 1;
                        if let Some(was) = touched.get(id).and_then(|touched| touched.was.as_ref()) {
                            assert_eq!(text, was, "{why}: nobody else has changed it since");
                            seen.exactly += 1;
                        }
                    }
                    let is_taken_back = |id: &String| {
                        let there = after.iter().find(|(one, _)| one == id).map(|(_, text)| text);
                        there != before.get(id) || one.is_none()
                    };
                    touched.retain(|id, _| !is_taken_back(id));
                    if let Some([one]) = &one {
                        let one = one.to_string();
                        touched.retain(|id, _| format!("block:{id}") != one);
                    }
                    now = undone.entry;
                    history.remember(&now);
                }
                Err(componentor_core::Error::Overtaken(_)) => {
                    seen.refused += 1;
                    let entry = office.content().get(&ada, id).await.unwrap();
                    assert_eq!(texts(&entry), texts(&now), "{why}: nothing is stored when it's refused");
                }
                Err(error) => panic!("{why}: {error}"),
            }
        }
        for (id, text) in texts(&now) {
            let Some(was) = before.get(&id).filter(|was| **was != text) else {
                continue;
            };
            let said = |text: &Json| -> BTreeSet<String> {
                words_of(text["text"].as_str().unwrap()).map(str::to_owned).collect()
            };
            let new: BTreeSet<String> = said(&text).difference(&said(was)).cloned().collect();
            if by_tool {
                let touched = touched.entry(id).or_insert_with(|| Touched {
                    was: Some(was.clone()),
                    again: BTreeSet::new(),
                });
                touched.again.extend(new);
            } else if let Some(touched) = touched.get_mut(&id) {
                touched.was = None;
                touched.again.retain(|word| !new.contains(word));
            }
        }

        // Rule 2, with every size of what is left, and the same answer twice.
        for steps in [history.steps(), history.steps()] {
            let marks = history.content(steps).marks(&ada, id).await.unwrap().to_json();
            let again = history.content(steps).marks(&ada, id).await.unwrap().to_json();
            assert_eq!(marks, again, "{why}");
            check_was(&marks, &history.been.borrow(), seen, &why);
            if history.is_known {
                check_marks(&marks, &now, &touched, seen, &why);
            }
        }
        if dice.pick(8) == 0 {
            let marks = office.content().marks(person, id).await.unwrap();
            let one = (!marks.marks.is_empty()).then(|| [dice.one(&marks.marks).place.clone()]);
            let kept = office
                .content()
                .keep(person, id, now.version, one.as_ref().map(|one| one.as_slice()))
                .await;
            let after = office.content().marks(person, id).await.unwrap();
            assert_eq!(kept.unwrap().to_json(), after.to_json(), "{why}");
            match one {
                Some([one]) => touched.retain(|id, _| format!("block:{id}") != one.to_string()),
                None => touched.clear(),
            }
        }
    }
}

#[test]
fn marks_name_nobody_wrongly_and_undo_stores_only_what_was_there() {
    let histories = std::env::var("HISTORIES").map_or(150, |text| text.parse().unwrap());
    let mut seen = Seen::default();
    run(async {
        for seed in 0..histories {
            history(seed, &mut seen).await;
        }
    });
    eprintln!("{seen:?}");
    let Seen {
        undone,
        exactly,
        refused,
        marked,
        unknown,
        was,
    } = seen;
    assert!(
        [undone, exactly, refused, marked, unknown, was]
            .iter()
            .all(|count| *count > 10),
        "it has to happen"
    );
}
