//! The cases about the marks on what AI tools changed, and keeping or undoing it (record 0006, decision 17).

use std::collections::{BTreeMap, BTreeSet};
use std::future::poll_fn;
use std::pin::pin;
use std::sync::Arc;

use componentor_core::access::{Action, Caller, Permissions};
use componentor_core::content::PostStatus;
use componentor_core::operations::{Content, EntryView, Host as _, Mark, Marks, NewEntry, News, Part, Place};
use componentor_core::page::{Effort, Element, Look, Pictures, What};
use componentor_core::ports::{ChangeQuery, Storage};
use componentor_core::{Error, Kind};
use serde_json::{Value as Json, json};

use crate::World;
use crate::approved::{Approved, Before, Writer};
use crate::languages::tag;
use crate::operations::{EVERYTHING, Meanwhile, Office, ai, block, overtaken, paragraph, said, say, texts};

fn places(marks: &Marks) -> Vec<String> {
    marks.marks.iter().map(|mark| mark.place.to_string()).collect()
}

fn at(id: &str) -> Place {
    Place::Block(id.parse().expect("it's an id"))
}

/// What was done, without the values.
fn whats(mark: &Mark) -> Vec<&str> {
    mark.did.iter().map(|did| did["what"].as_str().unwrap()).collect()
}

/// The words of a mark that are the same or added, together.
fn there(words: &Json) -> String {
    let words = words.as_array().unwrap().iter();
    words
        .filter(|word| word["what"] != "removed")
        .map(|word| word["text"].as_str().unwrap())
        .collect()
}

/// Text, structure and title. Each has a mark with the tool and the person, and is kept or undone by itself.
pub async fn what_ai_tools_change_is_marked_until_someone_keeps_it<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let (ada, ben) = (office.person("editor").await, office.person("editor").await);
    let tool = ai(&ada, "connection-1", EVERYTHING);
    let start = office
        .post(&ben, "Opening hours", &["We close at 16.", "two", "three", "four"])
        .await;
    let id = start.id;
    let ids: Vec<String> = (0..4).map(|index| block(&start, index)).collect();
    let marks = content.marks(&ben, id).await.unwrap();
    assert_eq!((marks.marks.len(), marks.version), (0, start.version));

    let edits = json!([
        { "do": "set_title", "title": "Our opening hours" },
        { "do": "replace_text", "block": ids[0], "text": "We close at 14." },
        { "do": "remove", "block": ids[1] },
        { "do": "insert", "block": paragraph("new"), "at": { "end_of": null } },
        { "do": "move", "block": ids[3], "at": { "after": ids[0] } },
    ]);
    let edited = office.edit(&tool, &start, edits).await.unwrap();
    let new = edited.inserted[0].to_string();
    let marks = content.marks(&ben, id).await.unwrap();
    assert_eq!(marks.version, edited.entry.version);
    let of = |id: &str| format!("block:{id}");
    assert_eq!(
        places(&marks),
        ["title".into(), of(&ids[0]), of(&ids[3]), of(&new), of(&ids[1])]
    );
    for mark in &marks.marks {
        let by: Vec<_> = mark.by.iter().map(|by| (by.acts_for, by.tool.as_deref())).collect();
        assert_eq!(by, [(Some(ada.user), Some("Claude"))]);
        assert_eq!(mark.changes.len(), 1);
    }
    let did: Vec<Vec<&str>> = marks.marks.iter().map(whats).collect();
    assert_eq!(did, [["value"], ["text"], ["moved"], ["added"], ["removed"]]);
    assert_eq!(
        marks.marks[1].did[0]["words"],
        json!([
            { "what": "same", "text": "We close at " },
            { "what": "removed", "text": "16" },
            { "what": "added", "text": "14" },
            { "what": "same", "text": "." },
        ])
    );
    let gone = &marks.marks[4].did[0];
    assert_eq!(
        (&gone["was"]["props"]["text"], &gone["at"]),
        (&json!("two"), &json!({ "after": ids[0] }))
    );

    // A person goes on writing. Their words aren't the tool's, and the mark stays.
    let now = office
        .edit(&ben, &edited.entry, say(&start, 0, "Now we close at 14, sorry."))
        .await
        .unwrap()
        .entry;
    let marks = content.marks(&ada, id).await.unwrap();
    let words = &marks.marks[1].did[0]["words"];
    assert_eq!(there(words), "Now we close at 14, sorry.");
    let added = words.as_array().unwrap().iter().filter(|word| word["what"] == "added");
    assert_eq!(added.collect::<Vec<_>>(), [&json!({ "what": "added", "text": "14" })]);

    // One is kept: only its mark goes, and what the page says stays.
    let marks = content
        .keep(&ben, id, now.version, Some(&[Place::Title]))
        .await
        .unwrap();
    assert_eq!(places(&marks), [of(&ids[0]), of(&ids[3]), of(&new), of(&ids[1])]);
    assert_eq!(marks, content.marks(&ada, id).await.unwrap(), "for everyone");
    assert_eq!(office.get(&ada, id).await, now);

    // One is undone: it's back as it was, and the rest stays. The undo can be undone, and what a person brings back
    // is theirs.
    let undone = content
        .undo_marks(&ben, id, now.version, Some(&[at(&ids[1])]))
        .await
        .unwrap();
    assert!(texts(&undone.entry.page).contains(&"two".into()));
    let marks = content.marks(&ada, id).await.unwrap();
    assert_eq!(places(&marks), [of(&ids[0]), of(&ids[3]), of(&new)]);
    let redone = content.undo(&ben, id, undone.change.unwrap()).await.unwrap();
    assert_eq!(said(&redone), said(&now));
    assert_eq!(places(&content.marks(&ada, id).await.unwrap()), places(&marks));

    // The tool's own text was changed by a person since, so undoing it asks first, as always.
    let before = office.written().await;
    let refused = overtaken(content.undo_marks(&ben, id, redone.version, Some(&[at(&ids[0])])).await);
    assert_eq!(
        refused.clashes[0].part,
        Part::Block(ids[0].parse().unwrap(), What::Text)
    );
    assert_eq!(refused.clashes[0].by.as_ref().unwrap().id, Some(ben.user.to_string()));
    overtaken(content.undo_marks(&ben, id, redone.version, None).await);
    assert_eq!(office.written().await, before);

    // Undo from the history takes the marks with it. All that is left is kept at once.
    let kept = content.keep(&ada, id, redone.version, None).await.unwrap();
    assert_eq!(kept.marks, []);
    assert_eq!(said(&office.get(&ada, id).await), said(&redone));
    let last = office
        .edit(&tool, &redone, say(&start, 2, "THREE"))
        .await
        .unwrap()
        .entry;
    let marks = content.marks(&ada, id).await.unwrap();
    assert_eq!(places(&marks), [of(&ids[2])], "only what is new");
    let change = *marks.marks[0].changes.first().unwrap();
    content.undo(&ada, id, change).await.unwrap();
    assert_eq!(content.marks(&ada, id).await.unwrap().marks, []);
    // Nothing is left to undo, so nothing happens. Someone else was first.
    let nothing = content.undo_marks(&ada, id, last.version, None).await.unwrap();
    assert_eq!(nothing.change, None);
}

/// Taking something away and putting it back under the same id is no way around the marks: what came back is compared
/// with what was there when people last had their say. The dashboard does put things back like that, so it's allowed.
pub async fn what_comes_back_is_compared_with_what_was_there<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    office.site.share(&["price"]).await;
    let content = office.content();
    let ada = office.person("editor").await;
    let tools = [
        ai(&ada, "connection-1", EVERYTHING),
        ai(&ada, "connection-2", EVERYTHING),
    ];
    let link = |to: &str| json!([{ "type": "link", "from": 0, "to": 4, "href": to }]);
    let text = |id: &str, text: &str| json!({ "id": id, "type": "core/paragraph", "props": { "text": text } });
    let quote = |children: Json| json!({ "id": "qqqqqqqqqq", "type": "core/quote", "slots": { "default": children } });
    let linked = |to: &str| {
        let mut linked = text("bbbbbbbbbb", "Read more");
        linked["props"]["marks"] = link(to);
        linked
    };
    let page = json!([
        text("aaaaaaaaaa", "We close at 16."),
        linked("https://ours.example"),
        quote(json!([text("cccccccccc", "First"), text("dddddddddd", "Second")])),
        text("eeeeeeeeee", "Last"),
    ]);
    let remove = |id: &str| json!({ "do": "remove", "block": id });
    let insert = |block: Json, after: &str| json!({ "do": "insert", "block": block, "at": { "after": after } });
    let first = |block: Json| json!({ "do": "insert", "block": block, "at": { "start_of": null } });
    let heading =
        json!({ "id": "aaaaaaaaaa", "type": "core/heading", "props": { "text": "We close at 16.", "level": 2 } });
    let [a, b, c, d, q, e] = [
        "aaaaaaaaaa",
        "bbbbbbbbbb",
        "cccccccccc",
        "dddddddddd",
        "qqqqqqqqqq",
        "eeeeeeeeee",
    ];

    // What the tools do, operation by operation, and what is marked in the end.
    let cases: Vec<(&str, Vec<Json>, Expected)> = vec![
        (
            "the same",
            vec![json!([remove(a), first(text(a, "We close at 16."))])],
            vec![],
        ),
        (
            "the same, later",
            vec![json!([remove(a)]), json!([first(text(a, "We close at 16."))])],
            vec![],
        ),
        (
            "other words",
            vec![json!([remove(a), first(text(a, "We close at 14."))])],
            vec![(a, vec!["text"])],
        ),
        (
            "other words, later",
            vec![json!([remove(a)]), json!([first(text(a, "We close at 14."))])],
            vec![(a, vec!["text"])],
        ),
        (
            "other words in three steps",
            vec![
                json!([remove(a)]),
                json!([first(text(a, ""))]),
                say_to(a, "We close at 14."),
            ],
            vec![(a, vec!["text"])],
        ),
        (
            "another type",
            vec![json!([remove(a), first(heading.clone())])],
            vec![(a, vec!["setting:level", "setting:style"])],
        ),
        (
            "another address behind the same words",
            vec![json!([remove(b)]), json!([insert(linked("https://theirs.example"), a)])],
            vec![(b, vec!["text"])],
        ),
        (
            "another place",
            vec![json!([remove(a)]), json!([insert(text(a, "We close at 16."), e)])],
            vec![(a, vec!["moved"])],
        ),
        (
            "something else in what it holds",
            vec![
                json!([remove(q)]),
                json!([insert(quote(json!([text(c, "First"), text(d, "Other")])), b)]),
            ],
            vec![(d, vec!["text"])],
        ),
        (
            "without some of what it held",
            vec![json!([remove(q)]), json!([insert(quote(json!([text(c, "First")])), b)])],
            vec![(d, vec!["removed"])],
        ),
        (
            "with more in it",
            vec![json!([
                remove(q),
                insert(
                    quote(json!([
                        text(c, "First"),
                        text(d, "Second"),
                        text("nnnnnnnnnn", "Third")
                    ])),
                    b
                )
            ])],
            vec![("nnnnnnnnnn", vec!["added"])],
        ),
        (
            "what it held, moved out first",
            vec![
                json!([{ "do": "move", "block": c, "at": { "after": e } }]),
                json!([remove(q)]),
                json!([insert(quote(json!([text(d, "Second")])), b)]),
            ],
            vec![(c, vec!["moved"])],
        ),
        (
            "inside something new",
            vec![
                json!([remove(a)]),
                json!([first(json!({
                    "id": "mmmmmmmmmm", "type": "core/quote", "slots": { "default": [text(a, "We close at 14.")] }
                }))]),
            ],
            vec![("mmmmmmmmmm", vec!["added"]), (a, vec!["text", "moved"])],
        ),
    ];
    for (what, operations, expected) in &cases {
        let new = NewEntry {
            post_type: "post".into(),
            title: "Hours".into(),
            content: Some(json!({ "root": page })),
            ..NewEntry::default()
        };
        let start = content.create(&ada, &new).await.unwrap();
        // By one tool, and by two that take turns.
        for turns in [1, 2] {
            let mut now = office.get(&ada, start.id).await;
            for (turn, edits) in operations.iter().enumerate() {
                let edited = office.edit(&tools[turn % turns], &now, edits.clone()).await;
                now = edited.unwrap_or_else(|error| panic!("{what}: {error}")).entry;
            }
            let marks = content.marks(&ada, start.id).await.unwrap();
            let mut found: Vec<(String, Vec<&str>)> = marks
                .marks
                .iter()
                .map(|mark| (mark.place.to_string(), whats(mark)))
                .collect();
            let mut expected: Vec<_> = expected
                .iter()
                .map(|(id, did)| (format!("block:{id}"), did.clone()))
                .collect();
            found.sort();
            expected.sort();
            assert_eq!(found, expected, "{what}, {turns}: {:#}", marks.to_json());

            // Each is undone by itself, and then all is as it was.
            while let Some(one) = content.marks(&ada, start.id).await.unwrap().marks.first() {
                let place = std::slice::from_ref(&one.place);
                let undone = content.undo_marks(&ada, start.id, now.version, Some(place)).await;
                now = undone.unwrap_or_else(|error| panic!("{what}: {error}")).entry;
            }
            assert_eq!(what_it_says(&now), what_it_says(&start), "{what}, {turns}");
        }
    }

    // Someone works in between, and what they wrote counts as theirs.
    let start = content
        .create(
            &ada,
            &NewEntry {
                post_type: "post".into(),
                title: "Hours".into(),
                content: Some(json!({ "root": page })),
                ..NewEntry::default()
            },
        )
        .await
        .unwrap();
    let id = start.id;
    let edit = async |by: &Caller, edits: Json| {
        let now = office.get(&ada, id).await;
        office.edit(by, &now, edits).await.unwrap().entry
    };
    let words = async || {
        let marks = content.marks(&ada, id).await.unwrap();
        let mark = marks.marks.iter().find(|mark| mark.place == at(a));
        mark.map(|mark| mark.did[0]["words"].clone())
    };
    edit(&tools[0], json!([remove(a)])).await;
    edit(&ada, say_to(e, "Last, by Ada")).await;
    edit(&tools[1], json!([first(text(a, "We close at 14."))])).await;
    let changed = json!([
        { "what": "same", "text": "We close at " },
        { "what": "removed", "text": "16" },
        { "what": "added", "text": "14" },
        { "what": "same", "text": "." },
    ]);
    assert_eq!(words().await, Some(changed));
    // What someone has kept is what the next time is compared with.
    let now = office.get(&ada, id).await;
    assert_eq!(content.keep(&ada, id, now.version, None).await.unwrap().marks, []);
    edit(&tools[0], json!([remove(a), first(text(a, "We close at 14."))])).await;
    assert_eq!(content.marks(&ada, id).await.unwrap().marks, []);
    edit(&tools[0], json!([remove(a), first(text(a, "We close at 16."))])).await;
    let marks = content.marks(&ada, id).await.unwrap();
    assert_eq!(places(&marks), [format!("block:{a}")]);
    // A tool makes it a heading, and Ada chooses another level. So the heading is hers now, and not to be taken away.
    let now = office.get(&ada, id).await;
    content.keep(&ada, id, now.version, None).await.unwrap();
    edit(&tools[0], json!([remove(a), first(heading.clone())])).await;
    edit(&ada, json!([{ "do": "set", "block": a, "settings": { "level": 1 } }])).await;
    assert_eq!(content.marks(&ada, id).await.unwrap().marks, []);
    edit(&tools[0], json!([remove(a), first(text(a, "We close at 16."))])).await;
    let marks = content.marks(&ada, id).await.unwrap().marks;
    assert_eq!(whats(&marks[0]), ["setting:level", "setting:style"]);
    // Ada takes something away, and a tool puts it there again with what it had taken out of it before.
    let now = office.get(&ada, id).await;
    content.keep(&ada, id, now.version, None).await.unwrap();
    let again = quote(json!([text(c, "First"), text(d, "Second")]));
    edit(&tools[0], json!([remove(c)])).await;
    edit(&ada, json!([remove(q)])).await;
    let clean = what_it_says(&edit(&tools[0], json!([insert(again.clone(), b)])).await);
    let marks = content.marks(&ada, id).await.unwrap().marks;
    assert_eq!((marks.len(), whats(&marks[0])), (1, vec!["added"]));
    assert_eq!(marks[0].place, at(q));
    assert_eq!(marks[0].inside.len(), 2, "{:?}", marks[0].inside);
    let now = office.get(&ada, id).await;
    let undone = content.undo_marks(&ada, id, now.version, None).await.unwrap().entry;
    assert!(
        [q, c, d]
            .iter()
            .all(|id| !undone.page.to_json().to_string().contains(id))
    );
    assert_eq!(content.marks(&ada, id).await.unwrap().marks, []);
    // This time she says yes to it, with all that is in it.
    assert_eq!(what_it_says(&edit(&tools[0], json!([insert(again, b)])).await), clean);
    let now = office.get(&ada, id).await;
    let left = content.keep(&ada, id, now.version, Some(&[at(q)])).await.unwrap();
    assert_eq!(left.marks, []);
    // The title and fields have no id to use again, and changing them there and back leaves nothing.
    let now = office.get(&ada, id).await;
    content.keep(&ada, id, now.version, None).await.unwrap();
    let title = |title: &str| json!([{ "do": "set_title", "title": title }]);
    let price = |price: Json| json!([{ "do": "set_field", "field": "price", "value": price }]);
    for (there, back) in [(title(""), title("Hours")), (price(json!(5)), price(json!(null)))] {
        edit(&tools[0], there.clone()).await;
        assert_eq!(content.marks(&ada, id).await.unwrap().marks.len(), 1);
        edit(&tools[1], back).await;
        assert_eq!(content.marks(&ada, id).await.unwrap().marks, []);
    }
}

/// The elements that have a mark, and what the mark says was done.
type Expected<'a> = Vec<(&'a str, Vec<&'a str>)>;

fn say_to(id: &str, text: &str) -> Json {
    json!([{ "do": "replace_text", "block": id, "text": text }])
}

/// A list that came or went is one mark, with everything inside it.
pub async fn what_came_and_went_is_marked_with_what_is_inside_it<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let ada = office.person("editor").await;
    let tool = ai(&ada, "connection-1", EVERYTHING);
    let start = office.post(&ada, "Bread", &["one"]).await;
    let id = start.id;
    let list = |items: &[&str]| {
        let items: Json = items
            .iter()
            .map(|text| json!({ "type": "core/list-item", "props": { "text": text } }))
            .collect();
        json!({ "type": "core/list", "slots": { "default": items } })
    };
    let insert = json!([{ "do": "insert", "block": list(&["rye", "oats"]), "at": { "end_of": null } }]);
    let edited = office.edit(&tool, &start, insert).await.unwrap().entry;
    let marks = content.marks(&ada, id).await.unwrap();
    assert_eq!((marks.marks.len(), marks.marks[0].inside.len()), (1, 2));
    // The tool goes on with it, and it's still only new.
    let item = marks.marks[0].inside[0].to_string();
    let more = json!([
        { "do": "replace_text", "block": item, "text": "RYE" },
        { "do": "move", "block": block(&start, 0), "at": { "after": block(&edited, 1) } },
    ]);
    let edited = office.edit(&tool, &edited, more).await.unwrap().entry;
    let marks = content.marks(&ada, id).await.unwrap();
    assert_eq!(
        whats(marks.marks.iter().find(|mark| !mark.inside.is_empty()).unwrap()),
        ["added"]
    );
    let undone = content.undo_marks(&ada, id, edited.version, None).await.unwrap();
    assert_eq!(said(&undone.entry), said(&start));
    assert_eq!(content.marks(&ada, id).await.unwrap().marks, []);

    // Now it's a person's list, and the tool takes it away.
    let insert = json!([{ "do": "insert", "block": list(&["rye", "oats"]), "at": { "end_of": null } }]);
    let with_list = office.edit(&ada, &undone.entry, insert).await.unwrap().entry;
    let remove = json!([{ "do": "remove", "block": block(&with_list, 1) }]);
    let without = office.edit(&tool, &with_list, remove).await.unwrap().entry;
    let marks = content.marks(&ada, id).await.unwrap();
    assert_eq!((marks.marks.len(), whats(&marks.marks[0])), (1, vec!["removed"]));
    assert_eq!(
        marks.marks[0].did[0]["was"]["slots"]["default"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let back = content
        .undo_marks(&ada, id, without.version, Some(&[marks.marks[0].place.clone()]))
        .await
        .unwrap();
    assert_eq!(said(&back.entry), said(&with_list));

    // What a tool put in and took out again needs no mark.
    let insert = json!([{ "do": "insert", "block": paragraph("oops"), "at": { "end_of": null } }]);
    let oops = office.edit(&tool, &back.entry, insert).await.unwrap();
    let remove = json!([{ "do": "remove", "block": oops.inserted[0].as_str() }]);
    office.edit(&tool, &oops.entry, remove).await.unwrap();
    assert_eq!(content.marks(&ada, id).await.unwrap().marks, []);
}

/// An entry that a tool made is new as a whole, until someone keeps it. Then only what is new since is marked.
pub async fn an_entry_by_a_tool_is_marked_as_a_whole<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let ada = office.person("editor").await;
    let tool = ai(&ada, "connection-1", EVERYTHING);
    let made = office.post(&tool, "By a tool", &["one", "two"]).await;
    let id = made.id;
    let more = office.edit(&tool, &made, say(&made, 0, "ONE")).await.unwrap().entry;
    let marks = content.marks(&ada, id).await.unwrap();
    assert_eq!(
        (places(&marks), marks.marks[0].changes.len()),
        (vec!["entry".to_owned()], 2)
    );

    // Someone writes in it, and then the tool does too. That is marked by itself.
    let ours = office.edit(&ada, &more, say(&made, 1, "ada")).await.unwrap().entry;
    let theirs = office.edit(&tool, &ours, say(&made, 1, "tool")).await.unwrap().entry;
    let second = format!("block:{}", block(&made, 1));
    let marks = content.marks(&ada, id).await.unwrap();
    assert_eq!(places(&marks), ["entry".to_owned(), second.clone()]);
    overtaken(
        content
            .undo_marks(&ada, id, theirs.version, Some(&[Place::Entry]))
            .await,
    );

    let marks = content
        .keep(&ada, id, theirs.version, Some(&[Place::Entry]))
        .await
        .unwrap();
    assert_eq!(marks.marks, []);
    let last = office.edit(&tool, &theirs, say(&made, 1, "again")).await.unwrap().entry;
    assert_eq!(places(&content.marks(&ada, id).await.unwrap()), [second]);
    let undone = content.undo_marks(&ada, id, last.version, None).await.unwrap();
    assert_eq!(said(&undone.entry), said(&theirs));

    // Undoing one that nobody has touched moves it to the trash.
    let made = office.post(&tool, "Another", &["one"]).await;
    let undone = content.undo_marks(&ada, made.id, made.version, None).await.unwrap();
    assert_eq!(undone.entry.post.status, PostStatus::Trash);
}

/// A tool can't hide what it did, and nobody keeps what they haven't seen.
pub async fn only_people_keep_and_only_what_they_saw<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let (ada, reader) = (office.person("editor").await, office.person("subscriber").await);
    let tool = ai(&ada, "connection-1", EVERYTHING);
    let other = ai(&ada, "connection-2", EVERYTHING);
    let start = office.post(&ada, "Bread", &["one", "two"]).await;
    let id = start.id;
    let first = office.edit(&tool, &start, say(&start, 0, "ONE")).await.unwrap().entry;
    let second = office.edit(&tool, &first, say(&start, 1, "TWO")).await.unwrap().entry;

    let before = office.written().await;
    for caller in [&tool, &other] {
        let refused = content.keep(caller, id, second.version, None).await;
        assert!(
            matches!(&refused, Err(Error::Refused(why)) if why.action == Action::Edit),
            "{refused:?}"
        );
    }
    assert!(content.keep(&reader, id, second.version, None).await.is_err());
    assert!(content.marks(&reader, id).await.is_err());
    // A tool sees the marks, and undoes its own.
    assert_eq!(content.marks(&tool, id).await.unwrap().marks.len(), 2);
    assert!(matches!(
        content.undo_marks(&other, id, second.version, None).await,
        Err(Error::Refused(_))
    ));
    let read_only = ai(
        &ada,
        "connection-1",
        Permissions {
            write: false,
            ..EVERYTHING
        },
    );
    assert!(matches!(
        content.undo_marks(&read_only, id, second.version, None).await,
        Err(Error::Refused(_))
    ));
    assert_eq!(office.written().await, before);

    // Ada pressed "Keep all" on what the page said before the second change.
    let second_place = format!("block:{}", block(&start, 1));
    let marks = content.keep(&ada, id, first.version, None).await.unwrap();
    assert_eq!(places(&marks), [second_place]);
    // And "Undo" on a paragraph the tool has changed again since.
    let place = [at(&block(&start, 1))];
    let third = office.edit(&tool, &second, say(&start, 1, "2")).await.unwrap().entry;
    let refused = overtaken(content.undo_marks(&ada, id, second.version, Some(&place)).await);
    assert_eq!(
        (refused.version, &refused.clashes[0].theirs["text"]),
        (third.version, &json!("2"))
    );
    let undone = content.undo_marks(&ada, id, third.version, Some(&place)).await.unwrap();
    assert_eq!(texts(&undone.entry.page), ["ONE", "two"]);
}

/// Nobody's yes or no gets lost, whoever is first.
pub async fn two_people_keep_and_undo_at_the_same_moment<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let (ada, ben) = (office.person("editor").await, office.person("editor").await);
    let tool = ai(&ada, "connection-1", EVERYTHING);
    let start = office.post(&ada, "Bread", &["one", "two", "three"]).await;
    let id = start.id;
    let edits = |suffix: &str| -> Json {
        let one = |index: usize| json!({ "do": "replace_text", "block": block(&start, index), "text": format!("{index} {suffix}") });
        (0..3).map(one).collect()
    };
    let place = |index: usize| [at(&block(&start, index))];
    let edited = office.edit(&tool, &start, edits("first")).await.unwrap().entry;
    let version = edited.version;

    // Both keep, in different places. The first row and an existing one.
    for (mine, theirs, left) in [(0, 1, 1), (2, 1, 0)] {
        let between = Meanwhile::new(storage, async {
            content.keep(&ben, id, version, Some(&place(theirs))).await.unwrap();
        });
        let marks = Content::new(&between, office.world())
            .keep(&ada, id, version, Some(&place(mine)))
            .await
            .unwrap();
        assert_eq!(marks.marks.len(), left);
    }

    // One undoes what the other undoes, and what the other keeps.
    let edited = office.edit(&tool, &edited, edits("second")).await.unwrap().entry;
    let version = edited.version;
    let between = Meanwhile::new(storage, async {
        content.undo_marks(&ben, id, version, Some(&place(0))).await.unwrap();
    });
    let undone = Content::new(&between, office.world())
        .undo_marks(&ada, id, version, Some(&place(0)))
        .await
        .unwrap();
    assert_eq!(
        (undone.change, texts(&undone.entry.page)[0].as_str()),
        (None, "0 first")
    );
    let between = Meanwhile::new(storage, async {
        content.undo_marks(&ben, id, version, Some(&place(1))).await.unwrap();
    });
    let marks = Content::new(&between, office.world())
        .keep(&ada, id, version, Some(&place(1)))
        .await
        .unwrap();
    assert_eq!(places(&marks), [place(2)[0].to_string()]);
    assert_eq!(
        texts(&office.get(&ada, id).await.page),
        ["0 first", "1 first", "2 second"]
    );

    // The entry is deleted at that moment. Nothing is left of it.
    let between = Meanwhile::new(storage, async {
        content.trash(&ben, id).await.unwrap();
        content.delete(&ben, id).await.unwrap();
    });
    let kept = Content::new(&between, office.world())
        .keep(&ada, id, version, None)
        .await;
    assert_eq!(kept, Err(Error::NotFound));
    assert_eq!(storage.load(Kind::Kept, id).await, Ok(None));
}

/// Marks are for those who edit. Nothing that visitors, tools or previews get says anything about them, and
/// keeping isn't a new version.
pub async fn marks_go_with_the_entry_and_nowhere_else<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    office.let_ai_publish().await;
    let content = office.content();
    let ada = office.person("editor").await;
    let tool = ai(&ada, "connection-1", EVERYTHING);
    let start = office.post(&ada, "Bread", &["one"]).await;
    let id = start.id;
    let edited = office.edit(&tool, &start, say(&start, 0, "ONE")).await.unwrap().entry;
    let edited = office.get(&ada, edited.id).await;
    let preview = content.preview(&ada, id).await.unwrap();
    let history = content.history(&ada, id).await.unwrap();
    content.keep(&ada, id, edited.version, None).await.unwrap();
    assert_eq!(content.preview(&ada, id).await.unwrap(), preview);
    assert_eq!(office.get(&ada, id).await, edited);
    assert_eq!(content.history(&ada, id).await.unwrap(), history);
    let same = office.post(&ada, "Bread", &["ONE"]).await;
    let html = |entry: &EntryView| entry.page.to_html(&Look::plain(&Pictures::default()));
    assert_eq!(html(&edited), html(&same));

    // It's in the log, with who did it.
    let query = ChangeQuery {
        newest_first: true,
        limit: 50,
        ..ChangeQuery::default()
    };
    let log = storage.changes(&query).await.unwrap();
    let keep = log.iter().find(|change| change.event.kind == Kind::Kept).unwrap();
    assert_eq!(
        (
            keep.event.action.as_deref(),
            &keep.event.entity_id,
            &keep.event.actor.id
        ),
        (Some("keep"), &id, &Some(ada.user.to_string()))
    );
    // Publishing says nothing about what someone has kept, and what is kept stays kept.
    let more = office.edit(&tool, &edited, say(&start, 0, "1")).await.unwrap().entry;
    content.publish(&ada, id, more.version).await.unwrap();
    assert_eq!(content.marks(&ada, id).await.unwrap().marks.len(), 1);

    content.trash(&ada, id).await.unwrap();
    content.delete(&ada, id).await.unwrap();
    assert_eq!(storage.load(Kind::Kept, id).await, Ok(None));
}

/// Whoever has something open hears of each change once, with who did it, if they may see that. Otherwise they hear
/// that something public changed, or nothing.
pub async fn news_is_for_those_who_may_know<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    office.let_ai_publish().await;
    let content = office.content();
    let (ada, author) = (office.person("editor").await, office.person("author").await);
    let tool = ai(&ada, "connection-1", EVERYTHING);
    let from = office.written().await.unwrap();
    let log = async |from| storage.changes_after(from, 1_000).await.unwrap();
    let heard = async |caller: &Caller, from| -> Vec<(Option<String>, Option<String>)> {
        let news = content.news(caller, &log(from).await).await.unwrap();
        assert!(news.windows(2).all(|two| two[0].seq < two[1].seq));
        let who = |news: &News| news.by.as_ref().and_then(|by| by.tool.clone());
        news.iter().map(|news| (news.action.clone(), who(news))).collect()
    };
    let did = |action: &str, tool: &str| (Some(action.to_owned()), Some(tool.to_owned()));

    // A draft of someone else's: an author hears nothing about it.
    let entry = office.post(&ada, "Secret", &["one"]).await;
    let id = entry.id;
    let edited = office.edit(&tool, &entry, say(&entry, 0, "ONE")).await.unwrap().entry;
    content.keep(&ada, id, edited.version, None).await.unwrap();
    let all = [
        did("create", "dashboard"),
        did("edit", "Claude"),
        did("keep", "dashboard"),
    ];
    assert_eq!(heard(&ada, from).await, all);
    assert_eq!(heard(&author, from).await, []);
    let own = office.post(&author, "Mine", &["one"]).await;
    assert_eq!(heard(&author, from).await, [did("create", "dashboard")]);
    content.trash(&author, own.id).await.unwrap();
    content.delete(&ada, own.id).await.unwrap();
    let last = content.news(&author, &log(from).await).await.unwrap().pop().unwrap();
    assert_eq!(
        (last.entry, last.version, last.action.as_deref()),
        (own.id, None, Some("delete"))
    );

    // Once it's live, they hear that it is, and not who works on it.
    let from = office.written().await.unwrap();
    let live = content.publish(&tool, id, edited.version).await.unwrap();
    office.edit(&tool, &live, say(&entry, 0, "Later")).await.unwrap();
    assert_eq!(heard(&author, from).await, [(None, None)]);
    let news = content.news(&author, &log(from).await).await.unwrap();
    assert_eq!(
        news[0].version.unwrap().to_string(),
        "2",
        "not that of the working copy"
    );
    assert_eq!(
        heard(&ada, from).await,
        [did("publish", "Claude"), did("edit", "Claude")]
    );

    // Whoever isn't there any more hears nothing at all.
    let nobody = Caller {
        user: office.world().id(),
        ..ada.clone()
    };
    assert!(
        content
            .news(&nobody, &log(from).await)
            .await
            .map_or(true, |news| news.is_empty())
    );
}

/// The places that differ between two versions, as someone who only looks at the two pages sees them.
async fn differing<S: Storage>(
    office: &Office<'_, S>,
    caller: &Caller,
    from: &EntryView,
    to: &EntryView,
) -> BTreeSet<String> {
    let differs = office
        .content()
        .compare(caller, from.id, from.version, to.version)
        .await
        .unwrap();
    let parts = differs["parts"].as_array().unwrap().iter();
    // Which of two that changed places has moved, is a matter of taste.
    let blocks = differs["blocks"].as_array().unwrap().iter();
    let blocks = blocks.filter(|block| block["what"] != "moved");
    parts
        .map(|part| match (part["part"].as_str().unwrap(), part["field"].as_str()) {
            ("field", Some(name)) => format!("field:{name}"),
            (part, _) => part.to_owned(),
        })
        .chain(blocks.map(|block| format!("block:{}", block["block"].as_str().unwrap())))
        .collect()
}

/// People and tools change things, keep and undo, in any order. Keeping changes no page, undoing takes back what the
/// tools did and nothing else, and what is marked is what they did.
pub async fn any_series_of_changes_has_the_right_marks<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    office.let_ai_publish().await;
    let content = office.content();
    let (ada, ben) = (office.person("editor").await, office.person("administrator").await);
    let tools = [
        ai(&ada, "connection-1", EVERYTHING),
        ai(&ben, "connection-2", EVERYTHING),
    ];
    let pick = |count| office.site.pick(count);
    let (mut undone, mut clashed, mut kept, mut only_tools) = (0, 0, 0, 0);
    let rounds = crate::rounds(20);
    for round in 0..rounds {
        let start = office
            .post(&ada, &format!("Entry {round}"), &["one two", "three", "four five six"])
            .await;
        let id = start.id;
        // What there was when everything was kept or undone, while only tools have worked since.
        let mut clean = Some(start.clone());
        for step in 0..30 {
            let entry = office.get(&ada, id).await;
            let marks = content.marks(&ada, id).await.unwrap();
            let context = format!("round {round}, step {step}");
            check(&marks, &entry, &context);
            if let Some(clean) = &clean {
                // Independent of how the marks are found: only the two pages count.
                let marked: BTreeSet<String> = marks
                    .marks
                    .iter()
                    .filter(|mark| whats(mark) != ["moved"])
                    .flat_map(every_place)
                    .collect();
                assert_eq!(marked, differing(&office, &ada, clean, &entry).await, "{context}");
                only_tools += 1;
            }
            let person = if pick(2) == 0 { &ada } else { &ben };
            match pick(16) {
                0 => {
                    let after = content.keep(person, id, entry.version, None).await.unwrap();
                    assert_eq!(after.marks, [], "{context}");
                    assert_eq!(office.get(&ada, id).await, entry, "{context}");
                    clean = Some(entry);
                    kept += 1;
                }
                1 | 2 if !marks.marks.is_empty() => {
                    let one = marks.marks[pick(marks.marks.len())].place.clone();
                    let after = content
                        .keep(person, id, entry.version, Some(std::slice::from_ref(&one)))
                        .await
                        .unwrap();
                    // Which of the others count as moved depends on which moves are kept.
                    let still = |marks: &Marks| {
                        let others = marks.marks.iter().filter(|mark| mark.place != one);
                        let did = |mark: &Mark| -> Vec<Json> {
                            mark.did.iter().filter(|did| did["what"] != "moved").cloned().collect()
                        };
                        let others = others.map(|mark| (mark.place.clone(), did(mark), mark.inside.clone()));
                        others.filter(|(_, did, _)| !did.is_empty()).collect::<Vec<_>>()
                    };
                    assert!(after.marks.iter().all(|mark| mark.place != one), "{context}: {one}");
                    assert_eq!(still(&after), still(&marks), "{context}");
                    assert_eq!(office.get(&ada, id).await, entry, "{context}");
                    clean = None;
                    kept += 1;
                }
                3 | 4 if !marks.marks.is_empty() && entry.post.status != PostStatus::Trash => {
                    let one = marks.marks[pick(marks.marks.len())].place.clone();
                    match content
                        .undo_marks(person, id, entry.version, Some(std::slice::from_ref(&one)))
                        .await
                    {
                        Ok(_) => {
                            let after = content.marks(&ada, id).await.unwrap();
                            let left: BTreeSet<String> = places(&after).into_iter().collect();
                            assert!(!left.contains(&one.to_string()), "{context}: {one}");
                            clean = None;
                            undone += 1;
                        }
                        Err(Error::Overtaken(_)) => {
                            assert_eq!(office.get(&ada, id).await, entry, "{context}");
                            clashed += 1;
                        }
                        Err(error) => panic!("{context}: {error}"),
                    }
                }
                5 => match content.undo_marks(person, id, entry.version, None).await {
                    Ok(after) => {
                        assert_eq!(content.marks(&ada, id).await.unwrap().marks, [], "{context}");
                        if let Some(clean) = &clean {
                            assert_eq!(what_it_says(&after.entry), what_it_says(clean), "{context}");
                        }
                        clean = Some(after.entry);
                        undone += 1;
                    }
                    Err(Error::Overtaken(_)) => {
                        assert!(
                            clean.is_none(),
                            "{context}: only tools have worked, so nobody is in the way"
                        );
                        clashed += 1;
                    }
                    Err(error) => panic!("{context}: {error}"),
                },
                6..11 if round % 2 == 0 => {
                    // Often where a tool has just been, because that is what goes wrong.
                    let marked = marks.marks.iter().find_map(|mark| match &mark.place {
                        Place::Block(id) if entry.page.get(*id).is_some() => Some(id.to_string()),
                        _ => None,
                    });
                    let done = match marked {
                        Some(block) if pick(2) == 0 => {
                            let text = format!("some {} words", pick(50));
                            let edits = json!([{ "do": "replace_text", "block": block, "text": text }]);
                            office.edit(person, &entry, edits).await.is_ok()
                        }
                        _ => office.anything(person, &entry).await.is_ok(),
                    };
                    if done {
                        let now = office.get(&ada, id).await;
                        if what_it_says(&now) != what_it_says(&entry) {
                            clean = None;
                        }
                    }
                }
                _ => drop(office.anything(&tools[pick(2)], &entry).await),
            }
        }
    }
    assert!(
        2 * undone > 3 * rounds && 10 * clashed > rounds && 2 * kept > 3 * rounds && only_tools > 3 * rounds,
        "{undone} undone, {clashed} clashed, {kept} kept, {only_tools} compared"
    );
    office.site.share(&["price"]).await;
    for round in 0..crate::rounds(ROUNDS) {
        nothing_differs_without_a_mark(&office, &[&ada, &ben], &tools, round).await;
    }
}

/// How often people and tools start over with a page of lists and quotes.
const ROUNDS: usize = 12;

/// The same, with lists and quotes, other types, links, and ids that are used again. Whatever differs from what people
/// made of the entry has a mark for just that, whichever way it came to differ.
async fn nothing_differs_without_a_mark<S: Storage>(
    office: &Office<'_, S>,
    people: &[&Caller; 2],
    tools: &[Caller; 2],
    round: usize,
) {
    let content = office.content();
    let pick = |count| office.site.pick(count);
    let [person, tool] = ['p', 't'].map(|letter| Writer { letter, pick: &pick });
    let mut before = Before::default();
    let start = office
        .post(people[0], "p-a p-b", &["p-1 p-2 p-3", "p-4", "p-5 p-6"])
        .await;
    let id = start.id;
    let mut clean = Some(start.clone());
    let mut approved = Approved::all_of(&start);
    for step in 0..30 {
        let entry = office.get(people[0], id).await;
        before.remember(&entry);
        let marks = content.marks(people[0], id).await.unwrap();
        let context = format!("nested round {round}, step {step}");
        check(&marks, &entry, &context);
        approved.check(&entry, &marks, &context);
        if let Some(clean) = &clean {
            // With only tools at work there is also nothing marked that is as it was.
            let marked = marks.marks.iter().filter(|mark| whats(mark) != ["moved"]);
            let marked: BTreeSet<String> = marked.flat_map(every_place).collect();
            assert_eq!(marked, differing(office, people[0], clean, &entry).await, "{context}");
            let is_moved = marks.marks.iter().any(|mark| whats(mark).contains(&"moved"));
            assert_eq!(
                is_moved,
                is_rearranged(clean, &entry),
                "{context}: {:#}",
                marks.to_json()
            );
        }
        let by = people[pick(2)];
        let one = (!marks.marks.is_empty()).then(|| &marks.marks[pick(marks.marks.len())]);
        match (pick(20), one) {
            (0, _) => {
                content.keep(by, id, entry.version, None).await.unwrap();
                approved.keep_all(&entry);
                clean = Some(entry);
            }
            (1 | 2, Some(one)) => {
                let place = std::slice::from_ref(&one.place);
                content.keep(by, id, entry.version, Some(place)).await.unwrap();
                approved.keep(&[one], &entry);
                clean = None;
            }
            (3 | 4, Some(one)) => {
                let place = std::slice::from_ref(&one.place);
                match content.undo_marks(by, id, entry.version, Some(place)).await {
                    Ok(undone) => {
                        let left = content.marks(by, id).await.unwrap();
                        assert!(
                            left.marks.iter().all(|mark| mark.place != one.place),
                            "{context}: {}\n{:#}",
                            one.place,
                            left.to_json()
                        );
                        // What it was inside comes back with it.
                        let gone = |mark: &&Mark| !left.marks.iter().any(|other| other.place == mark.place);
                        let gone: Vec<&Mark> = marks.marks.iter().filter(gone).collect();
                        approved.undone(&gone, &entry, &undone.entry);
                        clean = None;
                    }
                    Err(Error::Overtaken(error)) => {
                        assert!(clean.is_none(), "{context}: nobody is in the way: {error:?}")
                    }
                    Err(error) => panic!("{context}: {error}"),
                }
            }
            (5, _) => match content.undo_marks(by, id, entry.version, None).await {
                Ok(undone) => {
                    assert_eq!(content.marks(by, id).await.unwrap().marks, [], "{context}");
                    if let Some(clean) = &clean {
                        assert_eq!(what_it_says(&undone.entry), what_it_says(clean), "{context}");
                    }
                    approved.undone(&marks.marks.iter().collect::<Vec<_>>(), &entry, &undone.entry);
                    clean = Some(undone.entry);
                }
                Err(Error::Overtaken(error)) => assert!(clean.is_none(), "{context}: nobody is in the way: {error:?}"),
                Err(error) => panic!("{context}: {error}"),
            },
            (6..=9, _) if !round.is_multiple_of(3) => {
                let edits = person.edits(&entry, &mut before);
                if office.edit(by, &entry, edits).await.is_ok() {
                    let now = office.get(by, id).await;
                    approved.person(&entry, &now);
                    clean = None;
                }
            }
            (choice, _) => {
                let who = &tools[pick(2)];
                let done = if choice == 10 {
                    // A tool can only take back its own.
                    let history = content.history(who, id).await.unwrap();
                    content.undo(who, id, history[pick(history.len())].change).await.is_ok()
                } else {
                    let edits = tool.edits(&entry, &mut before);
                    office.edit(who, &entry, edits).await.is_ok()
                };
                if done {
                    approved.tool(&entry, &office.get(people[0], id).await);
                }
            }
        }
    }
}

/// The place of a mark, and those of the elements that share it.
fn every_place(mark: &Mark) -> Vec<String> {
    let inside = mark.inside.iter().map(|id| format!("block:{id}"));
    inside.chain([mark.place.to_string()]).collect()
}

/// Whether something that is in both is inside something else, or on the other side of what is still next to it.
fn is_rearranged(before: &EntryView, now: &EntryView) -> bool {
    fn all<'e>(elements: impl Iterator<Item = &'e Element>, owner: &str, found: &mut Vec<(String, String)>) {
        for element in elements {
            found.push((owner.to_owned(), element.id().to_string()));
            all(element.children(), element.id().as_str(), found);
        }
    }
    let places = |entry: &EntryView, other: &EntryView| {
        let mut found = Vec::new();
        all(entry.page.root().iter(), "", &mut found);
        let mut there: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (owner, id) in found
            .into_iter()
            .filter(|(_, id)| other.page.get(id.parse().unwrap()).is_some())
        {
            there.entry(owner).or_default().push(id);
        }
        there
    };
    places(before, now) != places(now, before)
}

/// The title, fields and page, whatever the status.
fn what_it_says(entry: &EntryView) -> Json {
    let mut json = said(entry);
    for name in ["status", "published_at"] {
        json.as_object_mut().unwrap().remove(name);
    }
    json
}

/// What holds for any marks.
fn check(marks: &Marks, entry: &EntryView, context: &str) {
    assert_eq!(marks.version, entry.version, "{context}");
    let unique: BTreeSet<&Place> = marks.marks.iter().map(|mark| &mark.place).collect();
    assert_eq!(unique.len(), marks.marks.len(), "{context}");
    for mark in &marks.marks {
        assert!(
            !mark.by.is_empty() && !mark.changes.is_empty() && !mark.did.is_empty(),
            "{context}: {mark:?}"
        );
        assert!(
            mark.by.iter().all(|by| by.tool.as_deref() == Some("Claude")),
            "{context}"
        );
        let element = match &mark.place {
            Place::Block(id) => Some(entry.page.get(*id)),
            _ => None,
        };
        for did in &mark.did {
            if did["what"] == "removed" {
                assert_eq!(element, Some(None), "{context}: it isn't there");
                assert!(did["was"]["id"].is_string() && did["at"].is_object(), "{context}");
            } else if did["what"] == "text" {
                let text = element.flatten().and_then(|element| element.text()).unwrap();
                assert_eq!(there(&did["words"]), text.as_str(), "{context}");
            } else if mark.place == Place::Title {
                assert_eq!(there(&did["words"]), entry.title, "{context}");
            }
        }
    }
}

/// Reading a long history takes a query for many changes and not for each, whichever way it's gone through. It says
/// the same as a short one, also while what is live changes under a working copy.
pub async fn a_long_history_takes_few_queries<S: Storage>(storage: &S) {
    const EDITS: usize = 130;
    /// How many more a walk through all of those changes takes than one through a few.
    const MORE: usize = 3;
    let office = Office::open(storage).await;
    office.site.speak(&["nb"]).await;
    office.site.share(&["price"]).await;
    let content = office.content();
    let ada = office.person("editor").await;
    let tool = ai(&ada, "connection-1", EVERYTHING);
    let bread = office.post(&ada, "Bread", &["one", "two", "three", "four"]).await;
    let translation = NewEntry {
        post_type: "post".into(),
        language: Some(tag("nb")),
        translation_of: Some(bread.id),
        title: "Brød".into(),
        ..NewEntry::default()
    };
    let start = content.create(&ada, &translation).await.unwrap();
    let id = start.id;

    let counted = Meanwhile::new(storage, async {});
    let counting = Content::new(&counted, office.world());
    let (mut now, mut original) = (start.clone(), bread);
    let mut few = 0;
    for edit in 0..EDITS {
        let edits = say(&start, edit % 3, &format!("edit {edit}"));
        now = office.edit(&tool, &now, edits).await.unwrap().entry;
        if edit % 10 == 5 {
            // A shared value changes the live translation, and its working copy stays.
            let price = json!([{ "do": "set_field", "field": "price", "value": edit }]);
            let edited = office.edit(&ada, &original, price).await.unwrap().entry;
            original = content.publish(&ada, original.id, edited.version).await.unwrap();
            now = office.get(&ada, id).await;
        }
        if edit == 9 {
            counted.queries();
            counting.marks(&ada, id).await.unwrap();
            few = counted.queries();
        }
    }
    let history = content.history(&ada, id).await.unwrap();
    assert!(history.len() > EDITS, "each is a change of its own");
    let took = |most: usize| {
        let queries = counted.queries();
        assert!(queries <= most, "{queries} queries, at most {most}");
    };

    let marks = counting.marks(&ada, id).await.unwrap();
    took(few + MORE);
    let blocks: Vec<String> = (0..3).map(|index| format!("block:{}", block(&start, index))).collect();
    assert_eq!(places(&marks), blocks);
    for (mark, (index, was)) in marks.marks.iter().zip(["one", "two", "three"].iter().enumerate()) {
        let last = (0..EDITS).rev().find(|edit| edit % 3 == index).unwrap();
        assert_eq!(mark.changes.len(), (0..EDITS).filter(|edit| edit % 3 == index).count());
        assert_eq!(mark.did[0]["was"]["text"], json!(was));
        assert_eq!(mark.did[0]["now"]["text"], json!(format!("edit {last}")));
    }

    // One old change is undone without reading what lies around it.
    let first = history[history.len() - 2].change;
    let refused = overtaken(counting.undo(&ada, id, first).await);
    assert_eq!(refused.clashes[0].theirs["text"], json!("edit 129"));
    took(few + 2 * MORE);

    // Everything is gone through before, and after.
    let left = counting
        .keep(&ada, id, now.version, Some(&[at(&block(&start, 0))]))
        .await
        .unwrap();
    assert_eq!(places(&left), blocks[1..]);
    took(few + 4 * MORE);

    // There, and back again.
    let undone = counting.undo_marks(&ada, id, now.version, None).await.unwrap();
    assert_eq!(texts(&undone.entry.page), ["edit 129", "two", "three", "four"]);
    assert_eq!(undone.entry.fields["price"], json!(125));
    took(few + 4 * MORE);
}

/// A save that takes the place of the one before it, right when the marks are read, is in what they say.
pub async fn a_save_while_the_marks_are_read_is_in_them<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let ada = office.person("editor").await;
    let tool = ai(&ada, "connection-1", EVERYTHING);
    let start = office.post(&ada, "Bread", &["one", "two"]).await;
    let by_tool = office.edit(&tool, &start, say(&start, 0, "ONE")).await.unwrap().entry;
    let mine = office.edit(&ada, &by_tool, say(&start, 1, "t")).await.unwrap().entry;

    let between = Meanwhile::before_revisions(storage, async {
        office.edit(&ada, &mine, say(&start, 0, "ONE more")).await.unwrap();
    });
    let marks = Content::new(&between, office.world())
        .marks(&ada, start.id)
        .await
        .unwrap();
    let now = office.get(&ada, start.id).await;
    assert_ne!(now.version, mine.version);
    assert_eq!(
        content.history(&ada, start.id).await.unwrap().len(),
        3,
        "it took the place"
    );
    assert_eq!(marks.version, now.version);
    assert_eq!(there(&marks.marks[0].did[0]["words"]), "ONE more");
}

/// Do `asked` as one request, and see that all the comparing in it stays within what one may take, and that others get
/// their turn all the time. That is counted in steps: how long a step takes depends on the computer.
async fn within<S: Storage, T>(
    office: &Office<'_, S>,
    storage: &S,
    asked: impl AsyncFnOnce(Content<'_, S, World>) -> T,
) -> T {
    /// A few comparisons of one long text.
    const AT_ONCE: usize = 6_000_000;
    let effort = Arc::new(Effort::default());
    let mut asked = pin!(asked(Content::within(
        storage,
        office.world(),
        office.world().elements(),
        Arc::clone(&effort)
    )));
    let done = poll_fn(|context| {
        let before = effort.spent();
        let polled = asked.as_mut().poll(context);
        let spent = effort.spent() - before;
        assert!(spent <= AT_ONCE, "{spent} steps without a rest");
        polled
    })
    .await;
    assert!(effort.spent() <= Effort::most());
    done
}

/// Many texts that each take as much to compare as one may. All of them together would keep a server busy, so those that
/// come last are changed as a whole. Nothing fails, and nothing is said that isn't so.
pub async fn comparing_many_long_texts_takes_only_so_much_work<S: Storage>(storage: &S) {
    const TEXTS: usize = 40;
    let office = Office::open(storage).await;
    let ada = office.person("editor").await;
    let tool = ai(&ada, "connection-1", EVERYTHING);
    // Each sign is a word, in an order that never comes back.
    let mut seed = 7_u64;
    let mut signs = || -> Vec<String> {
        let mut one = || -> String {
            let sign = |_| {
                seed = seed
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                ['!', '?', '.', ','][usize::try_from(seed >> 62).unwrap()]
            };
            (0..999).map(sign).collect()
        };
        (0..TEXTS).map(|_| one()).collect()
    };
    let write = |start: &EntryView, texts: &[String]| -> Json {
        let texts = texts.iter().enumerate();
        texts
            .map(|(index, text)| json!({ "do": "replace_text", "block": block(start, index), "text": text }))
            .collect()
    };
    // Only how they begin and end can be the same then.
    let is_whole = |words: &Json| words.as_array().unwrap().len() <= 4;
    let was = |words: &Json| -> String {
        let words = words.as_array().unwrap().iter().filter(|word| word["what"] != "added");
        words.map(|word| word["text"].as_str().unwrap()).collect()
    };

    let first = signs();
    let start = office
        .post(&ada, "Signs", &first.iter().map(String::as_str).collect::<Vec<_>>())
        .await;
    let id = start.id;
    let mut now = start.clone();
    let mut last = Vec::new();
    for _ in 0..2 {
        last = signs();
        now = office.edit(&tool, &now, write(&start, &last)).await.unwrap().entry;
    }

    // Two versions, as the history shows them.
    let compared = within(&office, storage, async |content| {
        content.compare(&ada, id, start.version, now.version).await.unwrap()
    })
    .await;
    let blocks = compared["blocks"].as_array().unwrap();
    assert_eq!(blocks.len(), TEXTS);
    for (index, one) in blocks.iter().enumerate() {
        assert_eq!(
            (was(&one["words"]), there(&one["words"])),
            (first[index].clone(), last[index].clone())
        );
    }
    assert!(!is_whole(&blocks[0]["words"]) && is_whole(&blocks[TEXTS - 1]["words"]));

    // The marks, as the editor shows them.
    let marks = within(&office, storage, async |content| content.marks(&ada, id).await.unwrap()).await;
    assert_eq!(marks.marks.len(), TEXTS);
    let mut unknown = 0;
    for (index, mark) in marks.marks.iter().enumerate() {
        let words = &mark.did[0]["words"];
        assert_eq!(there(words), last[index]);
        // Those that there was no work left for are said to be changed, and nothing about any word of them.
        let is_known = words.as_array().unwrap().iter().any(|word| word["what"] != "same");
        assert_eq!(mark.did[0]["was"]["text"], first[index]);
        if is_known {
            assert_eq!(was(words), first[index]);
        }
        unknown += usize::from(!is_known);
    }
    assert!(unknown > 0);

    // Keeping some, and taking the others back.
    let places: Vec<Place> = marks.marks[..2].iter().map(|mark| mark.place.clone()).collect();
    let left = within(&office, storage, async |content| {
        content.keep(&ada, id, now.version, Some(&places)).await.unwrap()
    })
    .await;
    assert_eq!(left.marks.len(), TEXTS - 2);
    let undone = within(&office, storage, async |content| {
        content.undo_marks(&ada, id, now.version, None).await.unwrap()
    })
    .await;
    let mut there_now = first.clone();
    there_now[..2].clone_from_slice(&last[..2]);
    assert_eq!(texts(&undone.entry.page), there_now);
    let undone = within(&office, storage, async |content| {
        content.undo(&ada, id, undone.change.unwrap()).await.unwrap()
    })
    .await;
    assert_eq!(texts(&undone.page), last);

    // A person writes in all of them too. What the tool did is never hidden for lack of work.
    let theirs = signs();
    let tools = office
        .edit(&tool, &undone, write(&start, &signs()))
        .await
        .unwrap()
        .entry;
    office.edit(&ada, &tools, write(&start, &theirs)).await.unwrap();
    let marks = within(&office, storage, async |content| content.marks(&ada, id).await.unwrap()).await;
    let whole = marks.marks.iter().filter(|mark| is_whole(&mark.did[0]["words"]));
    assert!(whole.count() > TEXTS / 4);
    for mark in &marks.marks {
        let Place::Block(id) = &mark.place else {
            panic!("only texts")
        };
        let index = (0..TEXTS)
            .find(|index| block(&start, *index) == id.to_string())
            .unwrap();
        assert_eq!(there(&mark.did[0]["words"]), theirs[index]);
    }
}
