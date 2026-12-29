//! Saves from windows that people write in: each is done once, and what somebody writes over without having seen it is told
//! (record 0005, step 4).

use componentor_core::access::Caller;
use componentor_core::operations::{EntryEdit, EntryView, Save};
use componentor_core::page::Elements;
use componentor_core::ports::Storage;
use componentor_core::{Error, Id, Result};
use serde_json::{Value as Json, json};

use crate::operations::{Office, block, say, texts};

/// A window of somebody, with the entry as it stands on the screen.
#[derive(Debug)]
pub struct Window {
    id: Id,
    number: u64,
    who: Caller,
    entry: EntryView,
}

impl Window {
    /// A new one.
    pub async fn open<S: Storage>(office: &Office<'_, S>, who: &Caller, entry: Id) -> Self {
        Self {
            id: office.world().id(),
            number: 0,
            who: who.clone(),
            entry: office.get(who, entry).await,
        }
    }

    /// What it sends for these edits: what it stands on is what is on the screen.
    pub fn next(&mut self, seen: &[usize]) -> Json {
        self.number += 1;
        let root = self.entry.page.to_json()["root"].clone();
        let elements: Json = seen.iter().map(|index| root[*index].clone()).collect();
        json!({ "window": self.id.to_string(), "number": self.number, "seen": { "title": self.entry.title, "elements": elements } })
    }

    /// Send a save that [`next`](Self::next) made.
    ///
    /// # Errors
    ///
    /// Returns what the site refuses it with.
    pub async fn send<S: Storage>(&self, office: &Office<'_, S>, edits: &Json, save: &Json) -> Result<Json> {
        let save = Save::from_json(save, &Elements::built_in())?;
        let edits = EntryEdit::list_from_json(edits)?;
        office
            .content()
            .save(&self.who, self.entry.id, self.entry.version, &edits, &save)
            .await
    }
}

fn told(answer: &Json) -> Vec<&Json> {
    let all = answer["overwritten"].as_array().expect("it's a list");
    all.iter().map(|clash| &clash["theirs"]).collect()
}

/// The same save gets the same answer, however much has happened since, and writes nothing again.
pub async fn a_save_is_done_once<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let (ada, ben) = (office.person("editor").await, office.person("editor").await);
    let start = office.post(&ada, "Bread", &["one", "two"]).await;
    let mut window = Window::open(&office, &ada, start.id).await;
    office.edit(&ben, &start, say(&start, 0, "by Ben")).await.unwrap();
    let (edits, save) = (say(&start, 0, "by Ada"), window.next(&[0]));
    let first = window.send(&office, &edits, &save).await.unwrap();
    assert_eq!(told(&first)[0]["text"], "by Ben");
    assert_eq!(first["overwritten"][0]["by"]["user"], ben.user.to_string());

    // Ben goes on, and the answer to Ada was lost.
    let now = office.get(&ben, start.id).await;
    let now = office.edit(&ben, &now, say(&now, 0, "Ben again")).await.unwrap().entry;
    let written = office.written().await;
    let again = window.send(&office, &edits, &save).await.unwrap();
    assert_eq!(again["overwritten"], first["overwritten"]);
    assert_eq!(again["entry"]["version"], now.version.to_string());
    assert_eq!(texts(&office.get(&ada, start.id).await.page), ["Ben again", "two"]);
    assert_eq!(office.written().await, written, "nothing was written");

    // One that changes nothing is remembered too, and an earlier one is never done after a later one.
    let entry = office.get(&ada, start.id).await;
    window.entry = entry;
    let (same, second) = (say(&window.entry, 1, "two"), window.next(&[1]));
    window.send(&office, &same, &second).await.unwrap();
    let late = window.send(&office, &edits, &save).await;
    assert!(matches!(late, Err(Error::Invalid(_))), "{late:?}");
    // Nobody else goes on in a window.
    let others = Window { who: ben, ..window };
    let taken = others.send(&office, &same, &second).await;
    assert!(matches!(taken, Err(Error::Invalid(_))), "{taken:?}");
}

/// Autosaves take each other's place in the history. What was on the screen says it for certain.
pub async fn what_somebody_has_not_seen_is_told_however_it_was_saved<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let (ada, ben) = (office.person("editor").await, office.person("editor").await);
    let start = office.post(&ada, "Bread", &["one"]).await;
    let new = json!([{ "do": "insert", "at": { "end_of": null }, "block": { "type": "core/paragraph", "props": { "text": "Ben begins" } } }]);
    let begun = office.edit(&ben, &start, new).await.unwrap().entry;
    let mut window = Window::open(&office, &ada, start.id).await;
    let more = office
        .edit(&ben, &begun, say(&begun, 1, "Ben begins, and goes on"))
        .await;
    let more = more.unwrap().entry;

    let over = window.next(&[1]);
    let edits = say(&window.entry, 1, "Ada");
    let answer = window.send(&office, &edits, &over).await.unwrap();
    assert_eq!(told(&answer)[0]["text"], "Ben begins, and goes on");
    assert_eq!(answer["overwritten"][0]["by"]["user"], ben.user.to_string());

    // And what was seen isn't told, though the version is an old one.
    let mut other = Window::open(&office, &ben, start.id).await;
    let seen = other.next(&[1]);
    other.entry = more;
    let answer = other.send(&office, &say(&other.entry, 1, "Ben"), &seen).await.unwrap();
    assert!(told(&answer).is_empty(), "{answer}");
}

/// Two people write in the same text. The words of both are kept, whole and one after the other, and nobody has written over
/// anything. When both change the same words, the last one counts and is told.
pub async fn two_people_write_in_one_text<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let (ada, ben) = (office.person("editor").await, office.person("editor").await);
    let start = office.post(&ada, "Bread", &["First one", "two"]).await;
    let mut hers = Window::open(&office, &ada, start.id).await;
    let mut his = Window::open(&office, &ben, start.id).await;
    let write = async |window: &mut Window, words: &str| {
        let (edits, save) = (say(&start, 0, words), window.next(&[0]));
        let answer = window.send(&office, &edits, &save).await.unwrap();
        // What was sent is what this person has seen from here on, whatever the site made of it.
        let mut mine = window.entry.page.to_json();
        mine["root"][0]["props"]["text"] = words.into();
        window.entry.page = componentor_core::page::Page::from_json(&mine, &Elements::built_in()).unwrap();
        answer
    };
    for (by_ada, words) in [
        (true, "First one ada wri"),
        (false, "First one ben al"),
        (true, "First one ada writes her"),
        (false, "First one ben also writes"),
        (true, "First one ada writes here"),
    ] {
        let window = if by_ada { &mut hers } else { &mut his };
        let answer = write(window, words).await;
        assert!(told(&answer).is_empty(), "{answer}");
    }
    let now = office.get(&ada, start.id).await;
    assert_eq!(texts(&now.page), ["First one ben also writes ada writes here", "two"]);

    // Bold is on the words that it was put on.
    let save = hers.next(&[0]);
    let marks = json!([{ "type": "bold", "from": 10, "to": 13 }]);
    let bold = json!([{ "do": "set_marks", "block": block(&start, 0), "marks": marks }]);
    let answer = hers.send(&office, &bold, &save).await.unwrap();
    assert!(told(&answer).is_empty(), "{answer}");
    let now = office.get(&ada, start.id).await;
    let mark = &now.page.to_json()["root"][0]["props"]["marks"][0];
    assert_eq!((&mark["from"], &mark["to"]), (&json!(26), &json!(29)));

    // Somebody who writes something and takes it away again before it's saved takes away nothing else.
    let answer = write(&mut hers, "First one ada writes here").await;
    assert!(told(&answer).is_empty(), "{answer}");
    let now = office.get(&ada, start.id).await;
    assert_eq!(texts(&now.page), ["First one ben also writes ada writes here", "two"]);
    let answer = write(&mut his, "Second one ben also writes").await;
    assert!(told(&answer).is_empty(), "{answer}");
    let answer = write(&mut hers, "Third one ada writes here").await;
    assert_eq!(told(&answer)[0]["text"], "Second one ben also writes ada writes here");
}

/// What others changed in something that is taken away is told, each by itself. What they put there stops it.
pub async fn nobody_takes_away_what_they_have_not_seen<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let (ada, ben) = (office.person("editor").await, office.person("editor").await);
    let start = office.post(&ada, "Bread", &["one", "two", "three"]).await;
    let mut window = Window::open(&office, &ada, start.id).await;
    let both = json!([
        { "do": "replace_text", "block": block(&start, 0), "text": "one, by Ben" },
        { "do": "replace_text", "block": block(&start, 1), "text": "two, by Ben" },
    ]);
    office.edit(&ben, &start, both).await.unwrap();
    let remove = |index: usize| json!({ "do": "remove", "block": block(&start, index) });
    let unseen = window.next(&[0]);
    let refused = window.send(&office, &json!([remove(0), remove(1)]), &unseen).await;
    assert!(matches!(refused, Err(Error::ReadAgain(_))), "{refused:?}");
    assert_eq!(
        texts(&office.get(&ada, start.id).await.page).len(),
        3,
        "nothing was done"
    );

    let seen = window.next(&[0, 1]);
    let answer = window
        .send(&office, &json!([remove(0), remove(1)]), &seen)
        .await
        .unwrap();
    let said: Vec<_> = told(&answer).iter().map(|theirs| theirs["text"].clone()).collect();
    assert_eq!(said, ["one, by Ben", "two, by Ben"]);
}

/// Windows come and go for years. Those that haven't saved for long are forgotten when a new one does.
pub async fn old_windows_are_forgotten<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let ada = office.person("editor").await;
    let start = office.post(&ada, "Bread", &["one"]).await;
    let mut windows = Vec::new();
    for (days, words) in [(0, "first"), (60, "second"), (31, "third")] {
        office.world().pass(days * 86_400_000);
        let mut window = Window::open(&office, &ada, start.id).await;
        let save = window.next(&[0]);
        window.send(&office, &say(&start, 0, words), &save).await.unwrap();
        windows.push(window.id);
    }
    let mut known = Vec::new();
    for window in windows {
        known.push(storage.last_save(window).await.unwrap().is_some());
    }
    assert_eq!(known, [false, true, true]);
}

/// Nothing about an entry is left when it's deleted for good.
pub async fn the_saves_of_an_entry_go_with_it<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let ada = office.person("administrator").await;
    let start = office.post(&ada, "Bread", &["one"]).await;
    let mut window = Window::open(&office, &ada, start.id).await;
    let save = window.next(&[0]);
    window.send(&office, &say(&start, 0, "uno"), &save).await.unwrap();
    assert!(storage.last_save(window.id).await.unwrap().is_some());
    let content = office.content();
    content.trash(&ada, start.id).await.unwrap();
    assert!(storage.last_save(window.id).await.unwrap().is_some());
    content.delete(&ada, start.id).await.unwrap();
    assert_eq!(storage.last_save(window.id).await.unwrap(), None);
}
