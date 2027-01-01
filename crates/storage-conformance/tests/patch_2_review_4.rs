//! How long one request can take after a long history. It only measures:
//! `cargo test --release -p componentor-storage-conformance --test patch_2_review_4 -- --ignored --nocapture`

#[allow(dead_code, reason = "others use more of it")]
mod memory;

use componentor_core::access::{Caller, Permissions};
use componentor_core::operations::{EntryEdit, EntryView, NewEntry, Place};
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

/// How many milliseconds this program has been at work.
fn worked() -> u128 {
    unsafe extern "C" {
        fn clock() -> std::ffi::c_ulong;
    }
    // SAFETY: it takes nothing and changes nothing.
    u128::from(unsafe { clock() }) / 1_000
}

/// What came of it, how many milliseconds it took, and how many the longest part without a rest.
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

struct Site<'a> {
    office: &'a Office<'a, Memory>,
    now: EntryView,
    /// The longest that an edit took.
    edit: u128,
    revisions: usize,
}

fn paragraph(text: &str) -> Json {
    json!({ "type": "core/paragraph", "props": { "text": text } })
}

impl Site<'_> {
    async fn edit(&mut self, by: &Caller, edits: Vec<Json>) {
        for some in edits.chunks(500) {
            self.office.world().pass(3_600_000);
            let edits = EntryEdit::list_from_json(&some.iter().cloned().collect()).unwrap();
            let content = self.office.content();
            let (edited, took, _) = timed(content.edit(by, self.now.id, self.now.version, &edits));
            self.now = edited.unwrap().entry;
            self.edit = self.edit.max(took);
            self.revisions += 1;
        }
    }

    fn ids(&self) -> Vec<String> {
        self.now.page.root().iter().map(|one| one.id().to_string()).collect()
    }

    async fn replace_all(&mut self, by: &Caller) {
        for some in self.ids().chunks(250) {
            let remove = some.iter().map(|id| json!({ "do": "remove", "block": id }));
            let insert = some
                .iter()
                .map(|_| json!({ "do": "insert", "at": { "end_of": null }, "block": paragraph("b") }));
            let edits = remove.chain(insert).collect();
            self.edit(by, edits).await;
        }
    }

    /// Take all away and put it there again under the same ids.
    async fn there_and_back(&mut self, by: &Caller) {
        for some in self.ids().chunks(250) {
            let remove = some.iter().map(|id| json!({ "do": "remove", "block": id }));
            self.edit(by, remove.collect()).await;
            let insert = some.iter().map(|id| {
                let block = json!({ "id": id, "type": "core/paragraph", "props": { "text": "c" } });
                json!({ "do": "insert", "at": { "start_of": null }, "block": block })
            });
            self.edit(by, insert.collect()).await;
        }
    }

    async fn turn(&mut self, by: &Caller) {
        let edits = self.ids();
        let edits = edits
            .iter()
            .map(|id| json!({ "do": "move", "block": id, "at": { "start_of": null } }));
        self.edit(by, edits.collect()).await;
    }
}

#[test]
#[ignore = "it measures"]
fn how_long_after_a_long_history() {
    let number = |name: &str, usual: usize| std::env::var(name).map_or(usual, |text| text.parse().unwrap());
    let (count, rounds) = (number("COUNT", 1_900), number("ROUNDS", 3));
    let only = std::env::var("SHAPE").ok();
    for shape in [
        "a person replaces",
        "a tool replaces",
        "both replace",
        "a tool takes away and puts back",
        "both take away and put back",
        "a tool turns",
        "both turn",
        "many small changes",
        "a tool replaces its own page",
    ] {
        if only.as_ref().is_some_and(|only| only != shape) {
            continue;
        }
        let storage = Memory::default();
        run(async {
            let office = Office::open(&storage).await;
            let ada = office.person("editor").await;
            let tool = ai(&ada, "one", EVERYTHING);
            let new = NewEntry {
                post_type: "post".into(),
                title: "Large".into(),
                content: Some(json!({ "root": vec![paragraph("a"); count] })),
                ..Default::default()
            };
            let now = office
                .content()
                .create(if shape.ends_with("own page") { &tool } else { &ada }, &new)
                .await
                .unwrap();
            let mut site = Site {
                office: &office,
                now,
                edit: 0,
                revisions: 1,
            };
            let title = |to: usize| vec![json!({ "do": "set_title", "title": format!("Title {to}") })];
            site.edit(&tool, title(0)).await;
            for round in 0..rounds {
                let by = if round % 2 == 0 { &tool } else { &ada };
                match shape {
                    "a person replaces" => site.replace_all(&ada).await,
                    "a tool replaces" | "a tool replaces its own page" => site.replace_all(&tool).await,
                    "both replace" => site.replace_all(by).await,
                    "a tool takes away and puts back" => site.there_and_back(&tool).await,
                    "both take away and put back" => site.there_and_back(by).await,
                    "a tool turns" => site.turn(&tool).await,
                    "both turn" => site.turn(by).await,
                    _ => {
                        for one in 0..50 {
                            let edits = vec![
                                json!({ "do": "replace_text", "block": site.now.page.root()[one * 7].id().as_str(), "text": format!("{round} {one}") }),
                            ];
                            site.edit(if one % 2 == 0 { &tool } else { &ada }, edits).await;
                        }
                    }
                }
            }
            let (id, version) = (site.now.id, site.now.version);
            let content = office.content();
            let (marks, marked, longest_marked) = timed(content.marks(&ada, id));
            let places: Vec<Place> = marks.unwrap().marks.into_iter().map(|mark| mark.place).collect();
            let content = office.content();
            let (_, compared, longest_compared) = timed(content.history(&ada, id));
            let was = storage.now();
            let content = office.content();
            let (kept, keep, longest_kept) =
                timed(content.keep(&ada, id, version, Some(&places[..1.min(places.len())])));
            kept.unwrap();
            storage.go_back(was);
            let content = office.content();
            let was = storage.now();
            let (undone, named, longest_named) = timed(content.undo_marks(&ada, id, version, Some(&places)));
            let is_undone = undone.is_ok();
            storage.go_back(was);
            let content = office.content();
            let (undone, all, longest_all) = timed(content.undo_marks(&ada, id, version, None));
            if let Err(error) = &undone {
                eprintln!("{shape}: undo says {:.300}", format!("{error:?}"));
            }
            eprintln!(
                "{shape}, {rounds} rounds, {} changes, {} marks: marks {marked} ({longest_marked}), history {compared} ({longest_compared}), keep {keep} ({longest_kept}), undo by name {named} ({longest_named}) {is_undone}, undo {all} ({longest_all}) {}, an edit at most {}",
                site.revisions,
                places.len(),
                undone.is_ok(),
                site.edit
            );
        });
    }
}
