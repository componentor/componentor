//! The cases about rows: what holds others in an entry, with several people and tools in it (record 0015, decisions 22 to 25).

use componentor_core::access::Caller;
use componentor_core::content::PostStatus;
use componentor_core::operations::{EntryEdit, EntryView, NewEntry, Place, Save};
use componentor_core::page::Elements;
use componentor_core::ports::Storage;
use componentor_core::schema::Location;
use componentor_core::{Error, Id};
use serde_json::{Value as Json, json};

use crate::operations::{EVERYTHING, Office, ai, overtaken};

/// A trip with days, each with its stops.
async fn trip<S: Storage>(office: &Office<'_, S>, by: &Caller, days: Json) -> EntryView {
    let definitions = json!([
        { "name": "days", "label": "Days", "type": "repeater", "fields": [
            { "name": "title", "label": "Title", "type": "text" },
            { "name": "about", "label": "About", "type": "text", "multiline": true },
            { "name": "stops", "label": "Stops", "type": "repeater", "max": 3, "fields": [
                { "name": "place", "label": "Place", "type": "text" },
            ]},
        ]},
    ]);
    office
        .site
        .define("trip", Location::PostType("post".into()), definitions)
        .await;
    let new = NewEntry {
        post_type: "post".into(),
        title: "Trip".into(),
        fields: json!({ "days": days }).as_object().cloned().unwrap_or_default(),
        ..NewEntry::default()
    };
    office.content().create(by, &new).await.expect("the trip is valid")
}

/// Two days: one with two stops, and one with one.
fn two() -> Json {
    json!([
        { "title": "One", "about": "Old", "stops": [{ "place": "A" }, { "place": "B" }] },
        { "title": "Two", "stops": [{ "place": "C" }] },
    ])
}

/// The place of a day, or with `stop` of a stop in it.
fn row(entry: &EntryView, day: usize, stop: Option<usize>) -> String {
    let days = &entry.fields["days"];
    let id = |row: &Json| row["_id"].as_str().expect("every row has an id").to_owned();
    let day = &days[day];
    let place = format!("days.#{}", id(day));
    stop.map_or(place.clone(), |stop| {
        format!("{place}.stops.#{}", id(&day["stops"][stop]))
    })
}

/// The titles of the days, each with what is written about it and its stops.
fn days(entry: &EntryView) -> Vec<String> {
    let text = |row: &Json, name: &str| row[name].as_str().unwrap_or_default().to_owned();
    let list = |rows: &Json| rows.as_array().cloned().unwrap_or_default();
    let days = list(entry.fields.get("days").unwrap_or(&Json::Null));
    days.iter()
        .map(|day| {
            let stops = list(&day["stops"]);
            let stops: Vec<_> = stops.iter().map(|stop| text(stop, "place")).collect();
            format!("{}|{}|{}", text(day, "title"), text(day, "about"), stops.join(" "))
        })
        .collect()
}

fn write(place: &str, field: &str, value: &str) -> Json {
    json!([{ "do": "set_field", "field": format!("{place}.{field}"), "value": value }])
}

/// The edits put rows where they say, answer where the new ones are, and are refused as a whole.
pub async fn rows_have_edits_of_their_own<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let ada = office.person("editor").await;
    let start = trip(&office, &ada, two()).await;
    let (one, second) = (row(&start, 0, None), row(&start, 1, None));
    let edits = json!([
        { "do": "add_row", "row": { "title": "Between" }, "at": { "after": one } },
        { "do": "duplicate_row", "row": one },
        { "do": "move_row", "row": row(&start, 0, Some(1)), "at": { "start_of": format!("{second}.stops") } },
        { "do": "remove_row", "row": row(&start, 1, Some(0)) },
    ]);
    let edited = office.edit(&ada, &start, edits).await.unwrap();
    assert_eq!(days(&edited.entry), ["One|Old|A", "One|Old|A B", "Between||", "Two||B"]);
    assert_eq!(
        edited.inserted_rows,
        [row(&edited.entry, 2, None), row(&edited.entry, 1, None)]
    );
    // The copy has ids of its own.
    assert_ne!(row(&edited.entry, 0, Some(0)), row(&edited.entry, 1, Some(0)));
    assert_eq!(days(&office.get(&ada, start.id).await), days(&edited.entry));

    // One too many, somewhere that isn't there, or into itself: nothing is done.
    let before = office.written().await;
    let copy = row(&edited.entry, 1, Some(0));
    let into = format!("{}.stops", row(&edited.entry, 1, None));
    for wrong in [
        json!([{ "do": "set_field", "field": format!("{one}.title"), "value": "No" }, { "do": "duplicate_row", "row": copy }, { "do": "duplicate_row", "row": copy }]),
        json!([{ "do": "add_row", "row": {}, "at": { "after": "days.#aaaaaaaaaa" } }]),
        json!([{ "do": "move_row", "row": row(&edited.entry, 1, None), "at": { "end_of": into } }]),
        json!([{ "do": "add_row", "row": { "titel": "No" }, "at": { "end_of": "days" } }]),
    ] {
        let refused = office.edit(&ada, &edited.entry, wrong.clone()).await;
        assert!(
            matches!(refused, Err(Error::Fields(_) | Error::Invalid(_) | Error::ReadAgain(_))),
            "{wrong}: {refused:?}"
        );
    }
    assert_eq!(office.written().await, before);
}

/// What two people do in different rows is kept, and what one writes in a row is in it wherever the other one put it. Nobody has
/// written over anything then, and an AI tool isn't refused.
pub async fn two_people_work_in_rows<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let (ada, ben) = (office.person("editor").await, office.person("editor").await);
    let start = trip(&office, &ada, two()).await;
    let (first, stop) = (row(&start, 0, None), row(&start, 0, Some(0)));
    let elsewhere = json!([
        { "do": "move_row", "row": first, "at": { "end_of": "days" } },
        { "do": "move_row", "row": stop, "at": { "end_of": format!("{}.stops", row(&start, 1, None)) } },
        { "do": "set_field", "field": format!("{first}.title"), "value": "First" },
    ]);
    office.edit(&ben, &start, elsewhere).await.unwrap();
    // Ada still has it as it was.
    let hers = json!([
        { "do": "set_field", "field": format!("{first}.about"), "value": "New" },
        { "do": "set_field", "field": format!("{stop}.place"), "value": "Harbor" },
        { "do": "add_row", "row": { "title": "Last" }, "at": { "end_of": "days" } },
    ]);
    let both = office.edit(&ada, &start, hers).await.unwrap();
    assert_eq!(days(&both.entry), ["Two||C Harbor", "First|New|B", "Last||"]);
    assert!(both.overwritten.is_empty(), "{:?}", both.overwritten);

    // And the other way around: Ada wrote, and Ben moves what he saw before that.
    let now = both.entry;
    office
        .edit(&ada, &now, write(&row(&now, 0, None), "about", "Rain"))
        .await
        .unwrap();
    let moved = json!([{ "do": "move_row", "row": row(&now, 0, None), "at": { "end_of": "days" } }]);
    let moved = office.edit(&ben, &now, moved).await.unwrap();
    assert_eq!(days(&moved.entry), ["First|New|B", "Last||", "Two|Rain|C Harbor"]);
    assert!(moved.overwritten.is_empty(), "{:?}", moved.overwritten);

    // The same field of the same row is told, as anywhere.
    let now = office.get(&ben, start.id).await;
    let place = row(&now, 0, None);
    let over = office.edit(&ben, &now, write(&place, "about", "Sun")).await.unwrap();
    let again = office.edit(&ada, &now, write(&place, "about", "Snow")).await.unwrap();
    assert!(over.overwritten.is_empty());
    let [clash] = again.overwritten.as_slice() else {
        panic!("{:?}", again.overwritten)
    };
    assert_eq!((&clash.theirs, &clash.yours), (&json!("Sun"), &json!("Snow")));
    assert_eq!(
        clash.by.as_ref().and_then(|by| by.id.clone()),
        Some(ben.user.to_string())
    );
}

/// Somebody writes in a row that somebody else has taken away. They hear that it's gone, and can put it back as they have it,
/// which the dashboard does by itself. Whoever takes away a row that somebody else wrote in hears what was in it.
pub async fn a_row_that_is_gone_is_told_and_comes_back<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let (ada, ben) = (office.person("editor").await, office.person("editor").await);
    let start = trip(&office, &ada, two()).await;
    let first = row(&start, 0, None);
    let gone = json!([{ "do": "remove_row", "row": first }]);
    let without = office.edit(&ben, &start, gone.clone()).await.unwrap().entry;
    assert_eq!(days(&without), ["Two||C"]);
    let before = office.written().await;
    for place in [first.clone(), row(&start, 0, Some(1))] {
        let field = if place == first { "title" } else { "place" };
        let refused = office.edit(&ada, &start, write(&place, field, "Harbor")).await;
        assert!(matches!(refused, Err(Error::ReadAgain(_))), "{refused:?}");
    }
    assert_eq!(office.written().await, before);

    let mut hers = start.fields["days"][0].clone();
    hers["stops"][1]["place"] = "Harbor".into();
    let back = json!([{ "do": "add_row", "row": hers, "at": { "start_of": "days" } }]);
    let back = office.edit(&ada, &without, back).await.unwrap().entry;
    assert_eq!(days(&back), ["One|Old|A Harbor", "Two||C"]);
    assert_eq!(row(&back, 0, Some(1)), row(&start, 0, Some(1)), "it's the same row");

    let removed = office.edit(&ben, &start, gone).await.unwrap();
    assert_eq!(days(&removed.entry), ["Two||C"]);
    assert!(
        removed.overwritten[0].theirs.to_string().contains("Harbor"),
        "{:?}",
        removed.overwritten
    );
}

/// Each change to rows is undone by itself, and the rest stays.
pub async fn changes_to_rows_are_undone<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let (ada, ben) = (office.person("editor").await, office.person("editor").await);
    let start = trip(&office, &ada, two()).await;
    let id = start.id;
    let last = async || content.history(&ada, id).await.unwrap()[0].change;
    let moved = json!([{ "do": "move_row", "row": row(&start, 0, Some(0)), "at": { "end_of": format!("{}.stops", row(&start, 1, None)) } }]);
    let now = office.edit(&ada, &start, moved).await.unwrap().entry;
    let the_move = last().await;
    let gone = json!([{ "do": "remove_row", "row": row(&start, 0, None) }]);
    let now = office.edit(&ben, &now, gone).await.unwrap().entry;
    let the_removal = last().await;
    assert_eq!(days(&now), ["Two||C A"]);
    office
        .edit(&ada, &now, write(&row(&start, 1, None), "about", "Rain"))
        .await
        .unwrap();

    let undone = content.undo(&ada, id, the_removal).await.unwrap();
    assert_eq!(days(&undone), ["One|Old|B", "Two|Rain|C A"]);
    let undone = content.undo(&ada, id, the_move).await.unwrap();
    assert_eq!(days(&undone), ["One|Old|A B", "Two|Rain|C"]);
    let redone = content.undo(&ada, id, last().await).await.unwrap();
    assert_eq!(days(&redone), ["One|Old|B", "Two|Rain|C A"]);

    // What somebody wrote there since isn't undone without asking.
    let harbor = office
        .edit(&ada, &redone, write(&row(&redone, 0, Some(0)), "place", "Harbor"))
        .await;
    let the_harbor = last().await;
    let harbor = harbor.unwrap().entry;
    let pier = write(&row(&redone, 0, Some(0)), "place", "Pier");
    let pier = office.edit(&ben, &harbor, pier).await.unwrap().entry;
    let refused = overtaken(content.undo(&ada, id, the_harbor).await);
    assert_eq!(
        (&refused.clashes[0].yours, &refused.clashes[0].theirs),
        (&json!("B"), &json!("Pier"))
    );
    assert_eq!(office.get(&ada, id).await, pier);

    // And neither is a move, when somebody wrote in the row where it is now.
    let stop = row(&pier, 0, Some(0));
    let moved =
        json!([{ "do": "move_row", "row": stop, "at": { "end_of": format!("{}.stops", row(&pier, 1, None)) } }]);
    let moved = office.edit(&ada, &pier, moved).await.unwrap().entry;
    let the_move = last().await;
    let quay = office
        .edit(&ben, &moved, write(&stop, "place", "Quay"))
        .await
        .unwrap()
        .entry;
    overtaken(content.undo(&ada, id, the_move).await);
    assert_eq!(office.get(&ada, id).await, quay);
}

/// What an AI tool does in rows is marked where it did it, and is kept or undone by itself.
pub async fn what_ai_tools_do_in_rows_is_marked<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let ada = office.person("editor").await;
    let tool = ai(&ada, "connection-1", EVERYTHING);
    let start = trip(&office, &ada, two()).await;
    let (first, second) = (row(&start, 0, None), row(&start, 1, None));
    let edits = json!([
        { "do": "set_field", "field": format!("{first}.about"), "value": "By the tool" },
        { "do": "add_row", "row": { "place": "D" }, "at": { "end_of": format!("{second}.stops") } },
        { "do": "remove_row", "row": row(&start, 0, Some(0)) },
    ]);
    let edited = office.edit(&tool, &start, edits).await.unwrap();
    let marks = content.marks(&ada, start.id).await.unwrap();
    let mut places: Vec<_> = marks.marks.iter().map(|mark| mark.place.clone()).collect();
    places.sort();
    let mut expected = vec![
        Place::Field(format!("{first}.about")),
        Place::Field(row(&start, 0, Some(0))),
        Place::Field(edited.inserted_rows[0].clone()),
    ];
    expected.sort();
    assert_eq!(places, expected);

    let removed = [Place::Field(row(&start, 0, Some(0)))];
    let undone = content
        .undo_marks(&ada, start.id, edited.entry.version, Some(&removed))
        .await
        .unwrap()
        .entry;
    assert_eq!(days(&undone), ["One|By the tool|A B", "Two||C D"]);
    let words = [Place::Field(format!("{first}.about"))];
    let marks = content
        .keep(&ada, start.id, undone.version, Some(&words))
        .await
        .unwrap();
    assert_eq!(marks.marks.len(), 1);
    let undone = content
        .undo_marks(&ada, start.id, undone.version, None)
        .await
        .unwrap()
        .entry;
    assert_eq!(days(&undone), ["One|By the tool|A B", "Two||C"]);
}

/// A window that saves all the time says what stood on its screen. Two people in one text of a row both keep their words.
pub async fn two_people_write_in_one_row<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let (ada, ben) = (office.person("editor").await, office.person("editor").await);
    let start = trip(
        &office,
        &ada,
        json!([{ "title": "One", "about": "First one" }, { "title": "Two" }]),
    )
    .await;
    let place = row(&start, 0, None);
    let about = format!("{place}.about");
    let send = async |who: &Caller, window: Id, number: u64, seen: &str, words: &str| {
        let save = json!({ "window": window.to_string(), "number": number, "seen": { "fields": { &about: seen } } });
        let save = Save::from_json(&save, &Elements::built_in()).unwrap();
        let edits = EntryEdit::list_from_json(&write(&place, "about", words)).unwrap();
        let answer = office.content().save(who, start.id, start.version, &edits, &save).await;
        answer.unwrap()
    };
    let (hers, his) = (office.world().id(), office.world().id());
    let answer = send(&ada, hers, 1, "First one", "First one by Ada").await;
    assert_eq!(answer["overwritten"], json!([]));
    // Ben moves the row in between, and it's still the same text.
    let moved = json!([{ "do": "move_row", "row": place, "at": { "end_of": "days" } }]);
    office.edit(&ben, &start, moved).await.unwrap();
    let answer = send(&ben, his, 1, "First one", "Ben: First one").await;
    assert_eq!(answer["overwritten"], json!([]));
    let answer = send(&ada, hers, 2, "First one by Ada", "First one by Ada!").await;
    assert_eq!(answer["overwritten"], json!([]));
    assert_eq!(
        days(&office.get(&ada, start.id).await),
        ["Two||", "One|Ben: First one by Ada!|"]
    );
}

/// Rows are in the draft until somebody publishes them, and an old version comes back with its rows.
pub async fn rows_are_published_and_come_back<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let ada = office.person("editor").await;
    let start = trip(&office, &ada, two()).await;
    let live = content.publish(&ada, start.id, start.version).await.unwrap();
    assert_eq!(live.post.status, PostStatus::Publish);
    let gone = json!([{ "do": "remove_row", "row": row(&start, 0, None) }]);
    let draft = office.edit(&ada, &live, gone).await.unwrap().entry;
    assert!(draft.unpublished_changes);
    assert_eq!(days(&draft), ["Two||C"]);
    let back = content.discard(&ada, start.id, draft.version).await.unwrap();
    assert_eq!(days(&back), ["One|Old|A B", "Two||C"]);
    assert_eq!(back.fields, start.fields, "with the same ids");
}
