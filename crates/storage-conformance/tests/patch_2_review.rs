//! A review of 0.2.2: whether marks, comparing and taking back say the same as in 0.2.1.
//!
//! `COMPONENTOR_DUMP=/some/file cargo test -p componentor-storage-conformance --test patch_2_review dump` writes what random
//! histories lead to. This file and `memory` use only what 0.2.1 has too, so they run there as well, and the two files
//! must be equal.

#[allow(dead_code, reason = "others use more of it")]
mod memory;

use std::cell::Cell;
use std::fmt::Write as _;

use componentor_core::access::{Caller, Permissions};
use componentor_core::operations::{EntryEdit, EntryView};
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

struct Dice(Cell<u64>);

impl Dice {
    fn pick(&self, count: usize) -> usize {
        self.0.set(self.0.get().wrapping_add(0x9E37_79B9_7F4A_7C15));
        let mut word = self.0.get();
        word = (word ^ (word >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        word = (word ^ (word >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        usize::try_from((word ^ (word >> 31)) % count as u64).unwrap()
    }

    /// Few different words, so that there are many ways to compare.
    fn word(&self) -> &'static str {
        [
            "a",
            "the",
            "bread",
            "ø",
            "p-1",
            "p-2",
            "14",
            "rye",
            "...",
            "Ærlig",
            "x,y",
            "no\u{a0}w",
        ][self.pick(12)]
    }

    fn words(&self, most: usize) -> String {
        let count = self.pick(most + 1);
        (0..count)
            .map(|_| self.word())
            .collect::<Vec<_>>()
            .join([" ", " ", "  ", ". "][self.pick(4)])
    }

    /// The text with a few words changed, moved, added or taken away.
    fn edited(&self, text: &str) -> String {
        let mut words: Vec<String> = text.split(' ').map(str::to_owned).collect();
        for _ in 0..=self.pick(4) {
            let at = self.pick(words.len().max(1)).min(words.len());
            match self.pick(5) {
                0 if at < words.len() => drop(words.remove(at)),
                1 if at < words.len() => words[at] = self.word().to_owned(),
                2 if at < words.len() => {
                    let word = words.remove(at);
                    words.insert(self.pick(words.len() + 1), word);
                }
                3 if at < words.len() => {
                    let to = (at + 1 + self.pick(5)).min(words.len());
                    let part: Vec<_> = words.drain(at..to).collect();
                    let at = self.pick(words.len() + 1);
                    words.splice(at..at, part);
                }
                _ => words.insert(at, self.word().to_owned()),
            }
        }
        words.join(" ")
    }

    fn marks(&self, text: &str) -> Json {
        let length = text.chars().count();
        if length < 2 {
            return json!([]);
        }
        let mut all = Vec::new();
        for kind in ["bold", "italic", "link"] {
            if self.pick(3) > 0 {
                continue;
            }
            let from = self.pick(length - 1);
            let to = from + 1 + self.pick(length - from);
            let mut mark = json!({ "from": from, "to": to.min(length), "type": kind });
            if kind == "link" {
                mark["href"] = format!("https://example.com/{}", self.pick(3)).into();
            }
            all.push(mark);
        }
        all.into()
    }

    fn edits(&self, entry: &EntryView, most: usize) -> Json {
        let ids: Vec<String> = entry.page.elements().map(|one| one.id().to_string()).collect();
        let mut edits = Vec::new();
        for _ in 0..=self.pick(3) {
            let id = (!ids.is_empty()).then(|| ids[self.pick(ids.len())].clone());
            let at = match &id {
                Some(id) if self.pick(3) > 0 => json!({ (["after", "before"][self.pick(2)]): id }),
                _ => json!({ "end_of": null }),
            };
            match (self.pick(12), id) {
                (0, _) => edits.push(json!({ "do": "set_title", "title": self.edited(&entry.title) })),
                (1 | 2, _) | (_, None) => {
                    let text = self.words(most);
                    let props = json!({ "text": text, "marks": self.marks(&text) });
                    edits.push(
                        json!({ "do": "insert", "block": { "type": "core/paragraph", "props": props }, "at": at }),
                    );
                }
                (3, Some(id)) => edits.push(json!({ "do": "remove", "block": id })),
                (4, Some(_)) => {
                    let other = &ids[self.pick(ids.len())];
                    edits.push(json!({ "do": "move", "block": other, "at": at }));
                }
                (choice, Some(id)) => {
                    let element = entry.page.elements().find(|one| one.id().as_str() == id).unwrap();
                    let Some(text) = element.text() else { continue };
                    let new = if choice == 5 {
                        self.words(most)
                    } else {
                        self.edited(text.as_str())
                    };
                    let mut edit = json!({ "do": "replace_text", "block": id, "text": new });
                    if self.pick(3) == 0 {
                        edit["marks"] = self.marks(&new);
                    }
                    edits.push(edit);
                }
            }
        }
        edits.into()
    }
}

async fn edit(office: &Office<'_, Memory>, by: &Caller, entry: &EntryView, edits: Json) -> Result<EntryView, String> {
    let edits = EntryEdit::list_from_json(&edits).map_err(|error| error.to_string())?;
    let edited = office.content().edit(by, entry.id, entry.version, &edits).await;
    edited.map(|edited| edited.entry).map_err(|error| error.to_string())
}

/// What a random history leads to, step by step. With `long`, one of the texts has so many words that they are more than
/// can be compared one by one when something at its beginning and something at its end differ, and fewer when not.
fn history(seed: u64, steps: usize, most: usize, long: bool) -> String {
    let mut out = String::new();
    let dice = Dice(Cell::new(seed.wrapping_mul(0xD1B5_4A32_D192_ED03)));
    let storage = Memory::default();
    run(async {
        let office = Office::open(&storage).await;
        let (ada, ben) = (office.person("editor").await, office.person("administrator").await);
        let tools = [ai(&ada, "one", EVERYTHING), ai(&ben, "two", EVERYTHING)];
        let mut texts: Vec<String> = (0..4).map(|_| dice.words(most)).collect();
        if long {
            let count = 501 + dice.pick(300);
            texts[1] = (0..count).map(|_| dice.word()).collect::<Vec<_>>().join(" ");
        }
        let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
        let start = office.post(&ada, "the title of it", &texts).await;
        for step in 0..steps {
            let entry = office.content().get(&ada, start.id).await.unwrap();
            // Each is a request of its own, so each has all there is to spend.
            let marks = office.content().marks(&ada, start.id).await.unwrap();
            let compared = office
                .content()
                .compare(&ada, start.id, start.version, entry.version)
                .await;
            writeln!(out, "{seed} {step} page {}", entry.to_json()).unwrap();
            writeln!(out, "{seed} {step} marks {}", marks.to_json()).unwrap();
            writeln!(out, "{seed} {step} compared {}", compared.unwrap_or_default()).unwrap();
            let one = (!marks.marks.is_empty()).then(|| marks.marks[dice.pick(marks.marks.len())].place.clone());
            let one = one.as_ref().map(std::slice::from_ref);
            let person = [&ada, &ben][dice.pick(2)];
            office.world().pass([1_000, 60_000, 3_600_000][dice.pick(3)]);
            let done = match (dice.pick(20), one) {
                (0, _) => format!(
                    "keep {:?}",
                    office
                        .content()
                        .keep(person, start.id, entry.version, None)
                        .await
                        .map(|marks| marks.to_json())
                ),
                (1, Some(one)) => format!(
                    "keep {one:?} {:?}",
                    office
                        .content()
                        .keep(person, start.id, entry.version, Some(one))
                        .await
                        .map(|marks| marks.to_json())
                ),
                (2..=4, Some(one)) => format!(
                    "undo {one:?} {:?}",
                    office
                        .content()
                        .undo_marks(person, start.id, entry.version, Some(one))
                        .await
                        .map(|undone| undone.to_json())
                ),
                (5, _) => format!(
                    "undo {:?}",
                    office
                        .content()
                        .undo_marks(person, start.id, entry.version, None)
                        .await
                        .map(|undone| undone.to_json())
                ),
                (6, _) => {
                    let all = office.content().history(person, start.id).await.unwrap();
                    let change = all[dice.pick(all.len())].change;
                    format!(
                        "undo of a change {:?}",
                        office
                            .content()
                            .undo(person, start.id, change)
                            .await
                            .map(|entry| entry.to_json())
                    )
                }
                (7..=12, _) => format!(
                    "person {:?}",
                    edit(&office, person, &entry, dice.edits(&entry, most))
                        .await
                        .map(|entry| entry.to_json())
                ),
                _ => format!(
                    "tool {:?}",
                    edit(&office, &tools[dice.pick(2)], &entry, dice.edits(&entry, most))
                        .await
                        .map(|entry| entry.to_json())
                ),
            };
            writeln!(out, "{seed} {step} {done}").unwrap();
        }
    });
    out
}

#[test]
fn dump() {
    let number = |name: &str, usual: usize| std::env::var(name).map_or(usual, |text| text.parse().unwrap());
    let (rounds, steps, most) = (number("ROUNDS", 6), number("STEPS", 25), number("MOST", 14));
    // Fewer steps with a long text, so that one request can always compare all of them.
    let long = (0..rounds).map(|seed| history(seed as u64 + 1, steps.min(8), most, true));
    let short = (0..rounds).map(|seed| history(seed as u64 + 1, steps, most, false));
    let out: String = short.chain(long).collect();
    // The history has to be worth comparing.
    assert!(out.contains("\"removed\"") && out.contains("undo ["));
    if let Ok(path) = std::env::var("COMPONENTOR_DUMP") {
        std::fs::write(path, out).unwrap();
    }
}

fn say(entry: &EntryView, index: usize, text: &str) -> Json {
    json!({ "do": "replace_text", "block": entry.page.root()[index].id().as_str(), "text": text })
}

fn text(entry: &EntryView, index: usize) -> String {
    entry.page.root()[index].text().unwrap().as_str().to_owned()
}

/// `count` words that are all different.
fn numbered(letter: char, count: usize) -> Vec<String> {
    (0..count).map(|number| format!("{letter}{number}")).collect()
}

/// The words of a mark that are `what`.
fn said(marks: &Json, index: usize, what: &str) -> String {
    let words = marks["marks"][index]["did"][0]["words"].as_array().unwrap().iter();
    words
        .filter(|word| word["what"] == what)
        .map(|word| word["text"].as_str().unwrap())
        .collect()
}

/// One paragraph of 600 words. A tool changes one word in the middle, and then a person the first and the last. The person's
/// words aren't the tool's. That is far from all the work that a request may do.
#[test]
fn a_persons_words_in_one_long_paragraph_stay_theirs() {
    let storage = Memory::default();
    run(async {
        let office = Office::open(&storage).await;
        let ada = office.person("editor").await;
        let tool = ai(&ada, "one", EVERYTHING);
        let mut words = numbered('w', 600);
        let start = office.post(&ada, "Long", &[&words.join(" ")]).await;
        words[300] = "tool".into();
        let by_tool = edit(&office, &tool, &start, json!([say(&start, 0, &words.join(" "))]))
            .await
            .unwrap();
        words[0] = "mine-first".into();
        words[599] = "mine-last".into();
        let by_ada = edit(&office, &ada, &by_tool, json!([say(&start, 0, &words.join(" "))]))
            .await
            .unwrap();
        let marks = office.content().marks(&ada, start.id).await.unwrap();
        // Whatever is marked, taking it back is refused, because she wrote there since.
        let place = [marks.marks[0].place.clone()];
        let refused = office
            .content()
            .undo_marks(&ada, start.id, by_ada.version, Some(&place))
            .await;
        assert!(matches!(refused, Err(componentor_core::Error::Overtaken(_))));
        assert_eq!(
            text(&office.content().get(&ada, start.id).await.unwrap(), 0),
            words.join(" ")
        );
        let added = said(&marks.to_json(), 0, "added");
        assert!(
            !added.contains("mine"),
            "{} bytes are marked as the tool's, with the words of a person",
            added.len()
        );
    });
}

/// When a person has written all of a paragraph anew, a tool can still have taken words away, but it wrote none of these.
#[test]
fn a_long_paragraph_that_a_person_wrote_anew_is_theirs() {
    for count in [300, 500, 501, 600] {
        let storage = Memory::default();
        run(async {
            let office = Office::open(&storage).await;
            let ada = office.person("editor").await;
            let tool = ai(&ada, "one", EVERYTHING);
            let mut words = numbered('w', count);
            let start = office.post(&ada, "Long", &[&words.join(" ")]).await;
            words[count / 2] = "tool".into();
            let by_tool = edit(&office, &tool, &start, json!([say(&start, 0, &words.join(" "))]))
                .await
                .unwrap();
            let mine = numbered('m', count).join(" ");
            edit(&office, &ada, &by_tool, json!([say(&start, 0, &mine)]))
                .await
                .unwrap();
            let marks = office.content().marks(&ada, start.id).await.unwrap();
            let added = said(&marks.to_json(), 0, "added");
            assert!(
                added.is_empty(),
                "{count} words: {} bytes by a person are marked as the tool's",
                added.len()
            );
        });
    }
}

/// A page where following the marks takes more than half of the work that one request may do: a tool wrote 10 long
/// paragraphs anew. In an eleventh, a tool changed one word and a person changed others.
async fn costly(office: &Office<'_, Memory>, ada: &Caller) -> EntryView {
    let tool = ai(ada, "one", EVERYTHING);
    let long: Vec<String> = (0..11).map(|_| numbered('w', 480).join(" ")).collect();
    let start = office
        .post(ada, "Long", &long.iter().map(String::as_str).collect::<Vec<_>>())
        .await;
    let new = numbered('n', 480).join(" ");
    let mut words = numbered('w', 480);
    words[200] = "tool".into();
    let mut edits: Vec<Json> = (0..10).map(|index| say(&start, index, &new)).collect();
    edits.push(say(&start, 10, &words.join(" ")));
    let by_tool = edit(office, &tool, &start, edits.into()).await.unwrap();
    words[0] = "mine-first".into();
    words[479] = "mine-last".into();
    edit(office, ada, &by_tool, json!([say(&start, 10, &words.join(" "))]))
        .await
        .unwrap()
}

/// A tool wrote so much that the work runs out, and changed one word in one more paragraph. There a person changed other
/// words and changed them back. Taking back what the tool did there gives what was there before it.
#[test]
fn taking_back_with_no_work_left_gives_what_was_there() {
    let mut wrong = Vec::new();
    // With one other paragraph there is work enough, with 40 there isn't.
    // Nor is there when that paragraph alone has more words than are compared one by one.
    for (others, size) in [(1, 490), (40, 490), (1, 600)] {
        let storage = Memory::default();
        run(async {
            let office = Office::open(&storage).await;
            let ada = office.person("editor").await;
            let tool = ai(&ada, "one", EVERYTHING);
            let count = 480;
            let had = numbered('w', count);
            let long: Vec<String> = (0..others).map(|_| had.join(" ")).collect();
            let mut texts: Vec<&str> = long.iter().map(String::as_str).collect();
            let small = numbered('s', size).join(" ");
            texts.push(&small);
            let start = office.post(&ada, "Long", &texts).await;
            // All but the first word are other ones, so that each takes nearly as much as one text can.
            let new = numbered('n', count).join(" ");
            let edits: Vec<Json> = (0..others).map(|index| say(&start, index, &new)).collect();
            let mut now = edit(&office, &tool, &start, edits.into()).await.unwrap();
            let mut words = numbered('s', size);
            words[200] = "tool".into();
            let by_tool = words.join(" ");
            words[0] = "mine-first".into();
            words[size - 1] = "mine-last".into();
            for (by, text) in [(&tool, &by_tool), (&ada, &words.join(" ")), (&ada, &by_tool)] {
                // Later, or what one person writes is one change.
                office.world().pass(3_600_000);
                now = edit(&office, by, &now, json!([say(&now, others, text)])).await.unwrap();
            }
            let place = [componentor_core::operations::Place::Block(now.page.root()[others].id())];
            let undone = office
                .content()
                .undo_marks(&ada, start.id, now.version, Some(&place))
                .await;
            let undone = undone.unwrap();
            let stored = text(&office.content().get(&ada, start.id).await.unwrap(), others);
            assert_eq!(stored, text(&undone.entry, others));
            if stored != small {
                wrong.push(format!(
                    "with {others} others: {} words instead of {size}: {} ... {}",
                    stored.split(' ').count(),
                    &stored[..60],
                    &stored[stored.len() - 60..]
                ));
            }
        });
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// When somebody else is a moment earlier, it's all done again in the same request. It must come to the same.
#[test]
fn taking_back_does_the_same_when_it_has_to_be_done_again() {
    for late in 0..3 {
        let storage = Memory::default();
        run(async {
            let office = Office::open(&storage).await;
            let ada = office.person("editor").await;
            let now = costly(&office, &ada).await;
            let marks = office.content().marks(&ada, now.id).await.unwrap();
            assert_eq!(
                said(&marks.to_json(), 10, "added").trim(),
                "tool",
                "what the person saw"
            );
            let place = [marks.marks[10].place.clone()];
            storage.be_late(late);
            let refused = office
                .content()
                .undo_marks(&ada, now.id, now.version, Some(&place))
                .await;
            assert!(
                matches!(refused, Err(componentor_core::Error::Overtaken(_))),
                "{late} times late"
            );
            // And one that a person hasn't touched, last of those that the tool wrote anew.
            let place = [marks.marks[9].place.clone()];
            let undone = office
                .content()
                .undo_marks(&ada, now.id, now.version, Some(&place))
                .await
                .unwrap();
            assert!(
                text(&undone.entry, 9) == numbered('w', 480).join(" "),
                "{late} times late"
            );
            assert!(text(&undone.entry, 10) == text(&now, 10), "{late} times late");
        });
    }
}

/// What the answer to keeping says is what the next request says.
#[test]
fn keeping_answers_with_the_marks_there_are() {
    let storage = Memory::default();
    run(async {
        let office = Office::open(&storage).await;
        let ada = office.person("editor").await;
        let now = costly(&office, &ada).await;
        let marks = office.content().marks(&ada, now.id).await.unwrap();
        let place = [marks.marks[0].place.clone()];
        let kept = office
            .content()
            .keep(&ada, now.id, now.version, Some(&place))
            .await
            .unwrap();
        let again = office.content().marks(&ada, now.id).await.unwrap();
        let last = |marks: Json| said(&marks, 9, "added").len();
        assert_eq!(
            last(kept.to_json()),
            last(again.to_json()),
            "how much is marked as the tool's"
        );
    });
}

/// How many milliseconds this program has been at work. Others on the same computer don't count.
fn worked() -> u128 {
    unsafe extern "C" {
        fn clock() -> std::ffi::c_ulong;
    }
    // SAFETY: it takes nothing and changes nothing.
    u128::from(unsafe { clock() }) / 1_000
}

/// Run something, and tell how many milliseconds it took and how many the longest part without a rest.
fn timed<T>(doing: impl Future<Output = T>) -> (T, u128, u128) {
    let mut doing = std::pin::pin!(doing);
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    let (start, mut longest) = (worked(), 0);
    loop {
        let part = worked();
        let polled = doing.as_mut().poll(&mut context);
        longest = longest.max(worked() - part);
        if let std::task::Poll::Ready(done) = polled {
            return (done, worked() - start, longest);
        }
    }
}

type Texts = Vec<(String, Json)>;

/// The most that a page can hold, in shapes that are as much work as possible.
fn heavy(dice: &Dice, shape: &str) -> Texts {
    let from = |letters: &[char], count: usize| {
        (0..count)
            .map(|_| letters[dice.pick(letters.len())])
            .collect::<String>()
    };
    match shape {
        // Every sign is a word.
        "signs" => (0..1_850).map(|_| (from(&['!', '?', '.', ','], 999), json!([]))).collect(),
        "short texts" => (0..1_990).map(|_| (from(&['a', ' ', 'b', '.'], 60), json!([]))).collect(),
        "very long texts" => (0..38).map(|_| (from(&['!', '?', '.', ','], 50_000), json!([]))).collect(),
        "links" => (0..12)
            .map(|_| {
                let mark = |at: usize| json!({ "type": "link", "from": at * 2, "to": at * 2 + 1, "href": format!("https://a.b/{}", dice.pick(9_999)) });
                (from(&['a', 'b', ' ', '.'], 4_000), (0..2_000).map(mark).collect())
            })
            .collect(),
        "links in short texts" => (0..1_300)
            .map(|_| {
                let mark = |at: usize| json!({ "type": "link", "from": at * 2, "to": at * 2 + 1, "href": format!("https://a.b/{}", dice.pick(9_999)) });
                (from(&['a', 'b', ' ', '.'], 40), (0..14).map(mark).collect())
            })
            .collect(),
        _ => unreachable!(),
    }
}

/// How long the largest pages take. `cargo test --release ... -- --ignored --nocapture how_long`
#[test]
#[ignore = "it measures"]
fn how_long() {
    let changes: usize = std::env::var("CHANGES").map_or(6, |text| text.parse().unwrap());
    let only = std::env::var("SHAPE").ok();
    for shape in [
        "signs",
        "short texts",
        "very long texts",
        "links",
        "links in short texts",
    ] {
        if only.as_ref().is_some_and(|only| only != shape) {
            continue;
        }
        for people in [false, true] {
            let dice = Dice(Cell::new(5));
            let storage = Memory::default();
            run(async {
                let office = Office::open(&storage).await;
                let ada = office.person("editor").await;
                let tool = ai(&ada, "one", EVERYTHING);
                let root: Json = heavy(&dice, shape)
                    .into_iter()
                    .map(|(text, marks)| json!({ "type": "core/paragraph", "props": { "text": text, "marks": marks } }))
                    .collect();
                let new = componentor_core::operations::NewEntry {
                    post_type: "post".into(),
                    title: "Large".into(),
                    content: Some(json!({ "root": root })),
                    ..Default::default()
                };
                let start = office.content().create(&ada, &new).await.unwrap();
                let mut now = start.clone();
                for change in 0..changes {
                    let mut texts = heavy(&dice, shape).into_iter().enumerate();
                    let write = |(index, (new, marks)): (usize, (String, Json))| json!({ "do": "replace_text", "block": start.page.root()[index].id().as_str(), "text": new, "marks": marks });
                    let by = if people && change % 2 == 1 { &ada } else { &tool };
                    // As few requests as there can be, because a request has at most 500 edits.
                    loop {
                        let edits: Vec<Json> = texts.by_ref().take(500).map(write).collect();
                        if edits.is_empty() {
                            break;
                        }
                        now = edit(&office, by, &now, edits.into()).await.unwrap();
                    }
                }
                let content = office.content();
                let (_, compared, longest) = timed(content.compare(&ada, start.id, start.version, now.version));
                let content = office.content();
                let (marks, marked, longest_marked) = timed(content.marks(&ada, start.id));
                let marks = marks.unwrap();
                let content = office.content();
                let (_, kept, longest_kept) = timed(content.keep(
                    &ada,
                    start.id,
                    now.version,
                    marks.marks.first().map(|mark| std::slice::from_ref(&mark.place)),
                ));
                let content = office.content();
                let (_, undone, longest_undone) = timed(content.undo_marks(&ada, start.id, now.version, None));
                eprintln!(
                    "{shape}, people {people}, {changes} changes, {} marks: compare {compared} ms ({longest} at once), marks {marked} ({longest_marked}), keep {kept} ({longest_kept}), undo {undone} ({longest_undone})",
                    marks.marks.len()
                );
            });
        }
    }
}
