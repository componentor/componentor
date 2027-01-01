//! How the work for marks, keeping and taking back grows with a page: in steps, and not in seconds, which are other ones on
//! each computer.
//!
//! `cargo test --release -p componentor-storage-conformance --test much_work -- --ignored --nocapture` tells how long the
//! worst pages that can be saved take.

#[allow(dead_code, reason = "others use more of it")]
mod memory;

use std::sync::Arc;
use std::time::Instant;

use componentor_core::access::{Caller, Permissions};
use componentor_core::operations::{Content, EntryEdit, EntryView, NewEntry, Place};
use componentor_core::page::{Effort, Elements};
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

/// What makes a page as much work as it can be.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Worst {
    /// Short texts, and a word is another one in each. Any page is like this.
    Plain,
    /// Every element is gone, and there are as many new ones.
    Replaced,
    /// The last is the first, and so on.
    Turned,
    /// Each sign is a link to a page of its own, and all go somewhere else.
    Links,
    /// The same, and then a person writes all of the words anew.
    LinksOfBoth,
    /// Each word is bold or not, and a person puts all of them somewhere else.
    Looks,
    /// A person writes and a tool takes it away, again and again, so that more and more is gone.
    TakenAway,
}

const ALL: [Worst; 7] = [
    Worst::Plain,
    Worst::Replaced,
    Worst::Turned,
    Worst::Links,
    Worst::LinksOfBoth,
    Worst::Looks,
    Worst::TakenAway,
];

fn paragraph(text: &str, marks: &Json) -> Json {
    json!({ "type": "core/paragraph", "props": { "text": text, "marks": marks } })
}

/// A text of `count` words of one letter, where each `every`th looks like `look` says.
fn marked(letter: &str, count: usize, every: usize, look: impl Fn(usize) -> Json) -> (String, Json) {
    let words = vec![letter; count].join(" ");
    let marks = (0..count).step_by(every).map(|index| {
        let mut mark = look(index);
        (mark["from"], mark["to"]) = ((2 * index).into(), (2 * index + 1).into());
        mark
    });
    (words, marks.collect())
}

fn links(letter: &str, count: usize, site: &str) -> (String, Json) {
    marked(
        letter,
        count,
        1,
        |index| json!({ "type": "link", "href": format!("https://{site}.no/{index}") }),
    )
}

struct Site<'a> {
    office: &'a Office<'a, Memory>,
    now: EntryView,
}

impl Site<'_> {
    async fn edit(&mut self, by: &Caller, edits: Vec<Json>) {
        // Later, or what one person writes is one change.
        self.office.world().pass(3_600_000);
        for some in edits.chunks(500) {
            let edits = EntryEdit::list_from_json(&some.iter().cloned().collect()).unwrap();
            let edited = self
                .office
                .content()
                .edit(by, self.now.id, self.now.version, &edits)
                .await;
            self.now = edited.unwrap().entry;
        }
    }

    /// Give each text what `text` says.
    async fn write(&mut self, by: &Caller, text: impl Fn(usize) -> (String, Json)) {
        let ids = self.now.page.root().iter().map(|one| one.id().to_string());
        let edits = ids.enumerate().map(|(index, id)| {
            let (text, marks) = text(index);
            json!({ "do": "replace_text", "block": id, "text": text, "marks": marks })
        });
        let edits = edits.collect();
        self.edit(by, edits).await;
    }
}

/// How much was done for marks, for keeping one and for taking all back, in steps and in milliseconds.
type Work = [(usize, u128); 3];

/// A page of that sort, `size` percent of the largest one.
async fn work(worst: Worst, size: usize) -> Work {
    let storage = Memory::default();
    let office = Office::open(&storage).await;
    let ada = office.person("editor").await;
    let tool = ai(&ada, "one", EVERYTHING);
    let count = |most: usize| most * size / 100;
    let none = json!([]);
    let first: Vec<Json> = match worst {
        Worst::Plain | Worst::Replaced | Worst::Turned => vec![paragraph("one two three", &none); count(1_990)],
        Worst::Links | Worst::LinksOfBoth => {
            let (text, marks) = links("a", 2_000, "one");
            vec![paragraph(&text, &marks); count(14)]
        }
        Worst::Looks => vec![paragraph("a", &none); count(14)],
        Worst::TakenAway => vec![paragraph("a", &none); 20],
    };
    let new = NewEntry {
        post_type: "post".into(),
        title: "Large".into(),
        content: Some(json!({ "root": first })),
        ..Default::default()
    };
    let now = office.content().create(&ada, &new).await.unwrap();
    let mut site = Site { office: &office, now };
    let ids: Vec<String> = site.now.page.root().iter().map(|one| one.id().to_string()).collect();
    let plain = |text: &str| (text.to_owned(), json!([]));
    match worst {
        Worst::Plain => site.write(&tool, |_| plain("one 2 three")).await,
        Worst::Replaced => {
            let there = |id| json!({ "do": "remove", "block": id });
            let new = || json!({ "do": "insert", "at": { "end_of": null }, "block": paragraph("b", &none) });
            for some in ids.chunks(250) {
                let edits = some.iter().map(there).chain(some.iter().map(|_| new()));
                site.edit(&tool, edits.collect()).await;
            }
        }
        Worst::Turned => {
            let first = |id| json!({ "do": "move", "block": id, "at": { "start_of": null } });
            site.edit(&tool, ids.iter().map(first).collect()).await;
        }
        Worst::Links => site.write(&tool, |_| links("a", 2_000, "two")).await,
        Worst::LinksOfBoth => {
            site.write(&tool, |_| links("a", 2_000, "two")).await;
            site.write(&ada, |_| links("b", 2_000, "two")).await;
        }
        Worst::Looks => {
            let bold = |letter: &'static str, every| marked(letter, 4_000, every, |_| json!({ "type": "bold" }));
            site.write(&tool, |_| bold("b", 2)).await;
            site.write(&ada, |_| bold("c", 2)).await;
            site.write(&tool, |_| bold("d", 3)).await;
        }
        Worst::TakenAway => {
            for round in 0..count(40) {
                let text = format!("a {}", format!("w{round} ").repeat(2_000));
                site.write(&ada, |_| plain(&text)).await;
                site.write(&tool, |_| plain("a")).await;
            }
        }
    }
    let mut found = Work::default();
    let mut place: Option<Place> = None;
    for (index, found) in found.iter_mut().enumerate() {
        let effort = Arc::new(Effort::default());
        let content = Content::within(&storage, office.world(), Elements::built_in(), Arc::clone(&effort));
        let (id, version) = (site.now.id, site.now.version);
        let start = Instant::now();
        match index {
            0 => {
                let marks = content.marks(&ada, id).await.unwrap();
                place = marks.marks.first().map(|mark| mark.place.clone());
            }
            1 => {
                let place = place.as_ref().map(std::slice::from_ref);
                drop(content.keep(&ada, id, version, place).await.unwrap());
            }
            // When a person has worked on it since, it can be refused, which is as much work.
            _ => drop(content.undo_marks(&ada, id, version, None).await),
        }
        *found = (effort.done(), start.elapsed().as_millis());
    }
    found
}

/// The worst page takes no more than so many times the work of an ordinary one, besides what comparing may take. And twice as
/// large a page takes about twice as much. Where that is multiplied with the number of changes, it's four times, and never
/// eight. Two fifths of the largest page show that as well as all of it.
#[test]
fn no_page_is_far_more_work_than_another() {
    run(async {
        let plain = work(Worst::Plain, 40).await;
        for worst in ALL {
            let (half, all) = (work(worst, 20).await, work(worst, 40).await);
            for (index, name) in ["marks", "keep", "undo"].into_iter().enumerate() {
                let ((half, _), (all, _), (plain, _)) = (half[index], all[index], plain[index]);
                eprintln!("{worst:?}, {name}: {half} and {all}, plain {plain}");
                assert!(
                    all <= Effort::most() + 200 * plain,
                    "{worst:?}, {name}: {all}, plain {plain}"
                );
                assert!(all <= 5 * half + plain, "{worst:?}, {name}: {half} and {all}");
            }
        }
    });
}

#[test]
#[ignore = "it measures"]
fn how_long() {
    run(async {
        for worst in ALL {
            let took = work(worst, 100).await.map(|(_, took)| took);
            eprintln!("{worst:?}: marks {} ms, keep {}, undo {}", took[0], took[1], took[2]);
        }
    });
}
