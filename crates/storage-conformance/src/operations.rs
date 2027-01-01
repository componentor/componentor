//! The cases about the shared operations on content: drafts, publishing, history, undo and who may do what
//! (records 0005 and 0006). The dashboard, the API and the AI tools all call them.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::pin::Pin;

use componentor_core::access::{AI_MAY_PUBLISH, Action, Caller, Connection, Permissions, Through, roles};
use componentor_core::content::PostStatus;
use componentor_core::content::menu::Viewer;
use componentor_core::files::FileKey;
use componentor_core::operations::{
    Content, EditedEntry, EntryEdit, EntryView, Find, FrontPages, MOST_BEHIND_FOR_AI, NewEntry, NewType, Overtaken,
    Part, QUIET_MINUTES, Save, Sort, Types, Version,
};
use componentor_core::page::{Elements, Page, What};
use componentor_core::ports::{Applied, ChangeQuery, Clock, Outline, PlaceLeft, Seq, Storage, StoredChange, Unused};
use componentor_core::record::Scalar;
use componentor_core::schema::Location;
use componentor_core::visitors::{At, OtherVersion, Shown, Visitors};
use componentor_core::{
    ActorKind, ChangeSet, Error, Id, Kind, LanguageTag, Query, Record, Result, Revision, RevisionInfo, Row, Saved,
    Timestamp,
};
use serde_json::{Value as Json, json};

use crate::languages::{Site, tag};
use crate::{World, apply, stored};

pub(crate) const MINUTE: i64 = 60_000;

/// A site with the built-in roles, and people in them.
#[allow(missing_debug_implementations)] // A storage needn't have one.
pub struct Office<'a, S> {
    pub(crate) site: Site<'a, S>,
}

impl<'a, S: Storage> Office<'a, S> {
    /// A new site on an empty database.
    pub async fn open(storage: &'a S) -> Self {
        let site = Site::start(storage).await;
        let mut builder = site.world.builder();
        roles::install(storage, &mut builder)
            .await
            .expect("the roles are valid");
        apply(storage, &builder.build()).await;
        Self { site }
    }

    /// The clock and random source.
    pub const fn world(&self) -> &World {
        &self.site.world
    }

    /// The operations.
    pub fn content(&self) -> Content<'_, S, World> {
        Content::new(self.site.storage, &self.site.world)
    }

    /// Someone new with a role, in the dashboard.
    pub async fn person(&self, role: &str) -> Caller {
        let world = &self.site.world;
        let id = world.id();
        let user = Record::new(Kind::User, id)
            .with("login", Scalar::Text(id.to_string()))
            .with("email", Scalar::Text(format!("{id}@example.com")))
            .with("display_name", Scalar::Text(role.into()))
            .with("status", Scalar::Text("active".into()))
            .with("fields", Scalar::Json(json!({})));
        let mut builder = world.builder();
        builder.insert(user).expect("the user is valid");
        roles::assign(self.site.storage, &mut builder, id, role)
            .await
            .expect("the role is there");
        apply(self.site.storage, &builder.build()).await;
        Caller {
            user: id,
            through: Through::Dashboard,
        }
    }

    /// Let connections that may publish do it.
    pub async fn let_ai_publish(&self) {
        let option = Record::new(Kind::Option, self.site.world.id())
            .with("name", Scalar::Text(AI_MAY_PUBLISH.into()))
            .with("value", Scalar::Json(json!(true)))
            .with("autoload", Scalar::Bool(false))
            .with("secret", Scalar::Bool(false))
            .with("source", Scalar::Text("core".into()));
        self.site.world.insert(self.site.storage, option).await;
    }

    /// A new post with a paragraph for each text.
    pub async fn post(&self, by: &Caller, title: &str, paragraphs: &[&str]) -> EntryView {
        let root: Json = paragraphs.iter().map(|text| paragraph(text)).collect();
        let new = NewEntry {
            post_type: "post".into(),
            title: title.into(),
            content: Some(json!({ "root": root })),
            ..NewEntry::default()
        };
        self.content().create(by, &new).await.expect("the post is valid")
    }

    pub const fn types(&self) -> Types<'_, S, World> {
        Types::new(self.site.storage, &self.site.world)
    }

    pub(crate) async fn get(&self, by: &Caller, id: Id) -> EntryView {
        self.content().get(by, id).await.expect("the entry is there")
    }

    pub(crate) async fn edit(&self, by: &Caller, from: &EntryView, edits: Json) -> Result<EditedEntry> {
        let edits = EntryEdit::list_from_json(&edits)?;
        self.content().edit(by, from.id, from.version, &edits).await
    }

    /// Where the log ends, to see that nothing was written.
    pub(crate) async fn written(&self) -> Option<Seq> {
        let query = ChangeQuery {
            newest_first: true,
            limit: 1,
            ..ChangeQuery::default()
        };
        let last = self.site.storage.changes(&query).await.expect("the log loads").pop();
        last.map(|change| change.seq)
    }
}

/// An AI tool that `person` connected.
#[must_use]
pub fn ai(person: &Caller, connection: &str, may: Permissions) -> Caller {
    Caller {
        user: person.user,
        through: Through::Ai(Connection {
            id: connection.into(),
            tool: "Claude".into(),
            may,
        }),
    }
}

pub(crate) const EVERYTHING: Permissions = Permissions {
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

pub(crate) fn paragraph(text: &str) -> Json {
    json!({ "type": "core/paragraph", "props": { "text": text } })
}

/// The id of the block at the top with this number.
pub(crate) fn block(entry: &EntryView, index: usize) -> String {
    entry.page.root()[index].id().as_str().to_owned()
}

pub(crate) fn texts(page: &Page) -> Vec<String> {
    let texts = page.elements().filter_map(|element| element.text());
    texts.map(|text| text.as_str().to_owned()).collect()
}

pub(crate) fn say(entry: &EntryView, index: usize, text: &str) -> Json {
    json!([{ "do": "replace_text", "block": block(entry, index), "text": text }])
}

pub(crate) fn overtaken<T: std::fmt::Debug>(result: Result<T>) -> Overtaken {
    match result {
        Err(Error::Overtaken(overtaken)) => *overtaken,
        other => panic!("nobody was in the way: {other:?}"),
    }
}

/// What an entry says, without its version and what the caller may do.
pub(crate) fn said(entry: &EntryView) -> Json {
    let mut json = entry.to_json();
    for name in ["version", "unpublished_changes", "allowed"] {
        json.as_object_mut().expect("it's an object").remove(name);
    }
    json
}

/// Edits go to the working copy, and visitors see nothing of them until someone publishes.
pub async fn edits_stay_in_the_draft_until_someone_publishes<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let (editor, reader) = (office.person("editor").await, office.person("subscriber").await);
    let entry = office.post(&editor, "Our Bread!", &["Fresh every day"]).await;
    let id = entry.id;
    assert_eq!(
        (entry.post.status, entry.unpublished_changes),
        (PostStatus::Draft, false)
    );
    assert_eq!(entry.post.author_id, Some(editor.user));
    assert_eq!(content.get(&reader, id).await, Err(Error::NotFound));
    assert_eq!(content.get(&reader, office.world().id()).await, Err(Error::NotFound));

    let published = content.publish(&editor, id, entry.version).await.unwrap();
    assert_eq!(
        (published.post.status, published.slug.as_str()),
        (PostStatus::Publish, "our-bread")
    );
    assert_eq!(published.post.published_at, Some(office.world().now()));
    assert_eq!(texts(&office.get(&reader, id).await.page), ["Fresh every day"]);

    let edited = office
        .edit(&editor, &published, say(&published, 0, "Baked at night"))
        .await
        .unwrap()
        .entry;
    assert!(edited.unpublished_changes);
    let seen = office.get(&reader, id).await;
    assert_eq!(texts(&seen.page), ["Fresh every day"]);
    assert!(
        !seen.unpublished_changes && !seen.working_copy,
        "nobody tells them about the draft"
    );
    assert_eq!(seen.version.to_string(), "2");
    let preview = content.preview(&editor, id).await.unwrap();
    assert!(preview.html.contains("Baked at night") && preview.html.contains("data-block"));
    assert!(matches!(content.preview(&reader, id).await, Err(Error::Refused(_))));

    // Putting everything back leaves no draft.
    let back = office
        .edit(&editor, &edited, say(&edited, 0, "Fresh every day"))
        .await
        .unwrap();
    assert!(!back.entry.unpublished_changes);
    assert_eq!(storage.load(Kind::Draft, id).await, Ok(None));

    let edited = office
        .edit(&editor, &back.entry, json!([{ "do": "set_title", "title": "Bread" }]))
        .await
        .unwrap()
        .entry;
    assert!(
        edited.version > back.entry.version,
        "its drafts have one row of numbers"
    );
    let discarded = content.discard(&editor, id, edited.version).await.unwrap();
    assert_eq!(
        (discarded.title.as_str(), discarded.unpublished_changes),
        ("Our Bread!", false)
    );

    let edited = office
        .edit(&editor, &discarded, json!([{ "do": "set_title", "title": "Bread" }]))
        .await
        .unwrap()
        .entry;
    office.world().pass(MINUTE);
    let again = content.publish(&editor, id, edited.version).await.unwrap();
    assert_eq!(
        (again.title.as_str(), again.slug.as_str()),
        ("Bread", "our-bread"),
        "the address stays"
    );
    assert_eq!(again.post.published_at, published.post.published_at);
    assert_eq!(office.get(&reader, id).await.title, "Bread");
    assert_eq!(storage.load(Kind::Draft, id).await, Ok(None));

    let hidden = content.unpublish(&editor, id).await.unwrap();
    assert_eq!(hidden.post.status, PostStatus::Draft);
    assert_eq!(content.get(&reader, id).await, Err(Error::NotFound));
    assert!(content.unpublish(&editor, id).await.is_err(), "it isn't published");
}

/// Changes to different parts are all kept. For the same part a person wins and is told, and an AI tool is
/// refused and gets both (record 0006, decisions 9 and 16).
pub async fn two_editors_keep_each_others_changes<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let (ada, ben) = (office.person("editor").await, office.person("editor").await);
    let start = office.post(&ada, "Bread", &["one", "two", "three"]).await;

    let by_ada = office.edit(&ada, &start, say(&start, 0, "ONE")).await.unwrap();
    assert!(by_ada.changed_by_others.is_empty() && by_ada.overwritten.is_empty());
    let edits = json!([
        { "do": "replace_text", "block": block(&start, 1), "text": "TWO" },
        { "do": "insert", "block": paragraph("four"), "at": { "end_of": null } },
    ]);
    let by_ben = office.edit(&ben, &start, edits).await.unwrap();
    assert_eq!(texts(&by_ben.entry.page), ["ONE", "TWO", "three", "four"]);
    assert_eq!(by_ben.inserted.len(), 1);
    let first = start.page.root()[0].id();
    assert_eq!(by_ben.changed_by_others, [Part::Block(first, What::Text)]);
    assert!(by_ben.overwritten.is_empty());

    // The same paragraph, from the same start. The last one wins, and the older text is in the history.
    let by_ben = office.edit(&ben, &start, say(&start, 0, "uno")).await.unwrap();
    assert_eq!(texts(&by_ben.entry.page), ["uno", "TWO", "three", "four"]);
    let [clash] = by_ben.overwritten.as_slice() else {
        panic!("{:?}", by_ben.overwritten)
    };
    assert_eq!(
        (&clash.theirs["text"], &clash.yours["text"]),
        (&json!("ONE"), &json!("uno"))
    );
    assert_eq!(
        clash.by.as_ref().and_then(|by| by.id.clone()),
        Some(ada.user.to_string())
    );
    let history = content.history(&ada, start.id).await.unwrap();
    let older = history
        .iter()
        .find(|item| item.version == by_ada.entry.version)
        .unwrap();
    let compared = content
        .compare(&ben, start.id, start.version, older.version)
        .await
        .unwrap();
    assert_eq!(compared["blocks"][0]["block"], block(&start, 0));

    // Removing something that someone changed is noticed too, and so is changing what was removed.
    let remove = json!([{ "do": "remove", "block": block(&start, 1) }]);
    let removed = office.edit(&ada, &by_ada.entry, remove).await.unwrap();
    assert_eq!(removed.overwritten.len(), 1);
    let gone = office.edit(&ben, &start, say(&start, 1, "zwei")).await;
    assert!(matches!(gone, Err(Error::Invalid(_))), "{gone:?}");

    // An AI tool that is behind changes nothing in what others changed, and everything else.
    let tool = ai(&ada, "connection-1", Permissions::default());
    let before = office.written().await;
    let refused = overtaken(office.edit(&tool, &start, say(&start, 0, "eins")).await);
    assert_eq!(refused.clashes.len(), 1);
    assert_eq!(refused.clashes[0].theirs["text"], "uno");
    assert_eq!(refused.version, removed.entry.version);
    assert_eq!(office.written().await, before, "nothing was written");
    let other = office.edit(&tool, &start, say(&start, 2, "drei")).await.unwrap();
    assert_eq!(texts(&other.entry.page), ["uno", "drei", "four"]);
    let now = office.get(&tool, start.id).await;
    office.edit(&tool, &now, say(&now, 0, "eins")).await.unwrap();

    // A page as text is the same edits: of what differs from the version it was made from.
    let old = start.page.to_text(true);
    let text = old.replace(">three<", ">tre<") + "<paragraph>five</paragraph>\n";
    let as_text = content
        .edit_as_text(&ben, start.id, start.version, &text)
        .await
        .unwrap();
    // The new one stands after the one it was written after.
    assert_eq!(texts(&as_text.entry.page), ["eins", "tre", "five", "four"]);
    assert_eq!((as_text.inserted.len(), as_text.overwritten.len()), (1, 1));
    let before = office.written().await;
    let text = old.replace(">one<", ">un<");
    let refused = content.edit_as_text(&tool, start.id, start.version, &text);
    assert_eq!(overtaken(refused.await).clashes.len(), 1);
    let text = old.replace(">two<", ">deux<");
    let wrong = content.edit_as_text(&ben, start.id, start.version, &text);
    let wrong = wrong.await.unwrap_err().to_string();
    assert!(wrong.contains("line 2: "), "{wrong}");
    assert_eq!(office.written().await, before, "nothing was written");

    // Titles, slugs and fields are parts of their own.
    let now = office.get(&ada, start.id).await;
    office
        .edit(&ada, &now, json!([{ "do": "set_title", "title": "Loaf" }]))
        .await
        .unwrap();
    let slug = office
        .edit(&ben, &now, json!([{ "do": "set_slug", "slug": "loaf" }]))
        .await
        .unwrap();
    assert_eq!((slug.entry.title.as_str(), slug.entry.slug.as_str()), ("Loaf", "loaf"));
    assert_eq!(slug.changed_by_others, [Part::Title]);

    // All or nothing.
    let now = slug.entry;
    let half = json!([{ "do": "set_title", "title": "Half" }, { "do": "remove", "block": "zzzzzzzzzz" }]);
    assert!(office.edit(&ada, &now, half).await.is_err());
    assert_eq!(office.get(&ada, start.id).await, now);
    let future: Version = "1.999".parse().unwrap();
    let edits = EntryEdit::list_from_json(&json!([{ "do": "set_title", "title": "x" }])).unwrap();
    assert!(
        content.edit(&ada, now.id, future, &edits).await.is_err(),
        "no such version"
    );
}

/// Of a sitting only the last save is kept. So a tool can have read a new element as nobody knows it any more, and
/// everything it does to it could go over words that it hasn't seen.
pub async fn what_somebody_begins_and_goes_on_with_is_not_written_over<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let (ada, ben) = (office.person("editor").await, office.person("editor").await);
    let tool = ai(&ada, "connection-1", EVERYTHING);
    let program = Caller {
        through: Through::Program("importer".into()),
        ..ben.clone()
    };
    // Ada makes a heading in a quote, the caller reads it, and she goes on. The rest of the page is there since before.
    let begun = async || {
        let start = office.post(&ada, "Bread", &["one", "two"]).await;
        let heading = json!({ "id": "heading001", "type": "core/heading", "props": { "text": "Fresh", "level": 2 } });
        let list = json!({ "id": "newquote01", "type": "core/quote", "slots": { "default": [
            { "id": "insidequot", "type": "core/paragraph", "props": { "text": "Inside" } }
        ] } });
        let after = |id: &str, block: &Json| json!({ "do": "insert", "block": block, "at": { "after": id } });
        let first = json!([after(&block(&start, 0), &heading), after("heading001", &list)]);
        let read = office.edit(&ada, &start, first).await.unwrap().entry;
        let words = |id: &str, text: &str| json!({ "do": "replace_text", "block": id, "text": text });
        let on = json!([words("heading001", "Fresh every day"), words("insidequot", "Inside it")]);
        let now = office.edit(&ada, &read, on).await.unwrap().entry;
        (read, now)
    };
    let edits = |last: &str| {
        [
            (
                json!([{ "do": "replace_text", "block": "heading001", "text": "Better" }]),
                "text",
            ),
            (
                json!([{ "do": "set_marks", "block": "heading001", "marks": [{ "type": "bold", "from": 0, "to": 5 }] }]),
                "text",
            ),
            (
                json!([{ "do": "set", "block": "heading001", "settings": { "level": 3 } }]),
                "setting:level",
            ),
            (
                json!([{ "do": "move", "block": "heading001", "at": { "after": last } }]),
                "moved",
            ),
            (json!([{ "do": "remove", "block": "heading001" }]), "added"),
            (
                json!([{ "do": "replace_text", "block": "insidequot", "text": "Better" }]),
                "text",
            ),
            (json!([{ "do": "remove", "block": "newquote01" }]), "added"),
        ]
    };
    for (index, count) in (0..7).zip([1, 1, 1, 1, 1, 1, 2]) {
        let (read, now) = begun().await;
        let (edit, what) = edits(&block(&now, 3))[index].clone();
        let before = office.written().await;
        let refused = overtaken(office.edit(&tool, &read, edit.clone()).await);
        assert_eq!(office.written().await, before, "nothing was written: {edit}");
        assert_eq!((refused.clashes.len(), refused.version), (count, now.version), "{edit}");
        for clash in &refused.clashes {
            assert_eq!(clash.to_json()["what"], what, "{edit}");
            assert_eq!(
                clash.by.as_ref().and_then(|by| by.id.clone()),
                Some(ada.user.to_string())
            );
        }
        // It reads again, and then it works.
        let again = office.get(&tool, read.id).await;
        office.edit(&tool, &again, edit).await.unwrap();

        // Somebody else, and a program, are told. What says the same either way is nothing to tell.
        for (caller, is_program) in [(&ben, false), (&program, true)] {
            let (read, now) = begun().await;
            let (edit, what) = edits(&block(&now, 3))[index].clone();
            let done = office.edit(caller, &read, edit.clone()).await.unwrap();
            let told: Vec<Json> = done
                .overwritten
                .iter()
                .map(|clash| clash.to_json()["what"].clone())
                .collect();
            let expected = if what == "moved" {
                Vec::new()
            } else {
                vec![json!(what); count]
            };
            assert_eq!(told, expected, "{edit} by a program: {is_program}");
        }
    }

    // What she writes elsewhere is in nobody's way, and neither is what is next to it.
    let (read, _) = begun().await;
    let other = office.edit(&tool, &read, say(&read, 0, "eins")).await.unwrap();
    assert!(other.overwritten.is_empty());
    let next = json!([{ "do": "insert", "block": paragraph("next"), "at": { "after": "heading001" } }]);
    office.edit(&tool, &read, next).await.unwrap();

    // When somebody goes on in what a tool made, that is theirs too. Alone with it, the tool knows what it says.
    let start = office.post(&ada, "Bread", &["one"]).await;
    let made = json!([{ "do": "insert", "block": { "id": "bythetool1", "type": "core/paragraph", "props": { "text": "By a tool" } }, "at": { "end_of": null } }]);
    let words = |text: &str| json!([{ "do": "replace_text", "block": "bythetool1", "text": text }]);
    office.edit(&tool, &start, made).await.unwrap();
    let on = office.edit(&tool, &start, words("By the tool")).await.unwrap();
    assert!(on.overwritten.is_empty());
    office
        .edit(&ben, &on.entry, words("By the tool and Ben"))
        .await
        .unwrap();
    let refused = overtaken(office.edit(&tool, &start, words("By me")).await);
    assert_eq!(refused.clashes[0].theirs["text"], "By the tool and Ben");
    assert_eq!(
        refused.clashes[0].by.as_ref().and_then(|by| by.id.clone()),
        Some(ben.user.to_string())
    );
    overtaken(office.edit(&tool, &on.entry, words("By me")).await);

    // The same person in two windows is told as well, because each shows only what is written there.
    let (read, _) = begun().await;
    let late = json!([{ "do": "replace_text", "block": "heading001", "text": "Late" }]);
    let late = office.edit(&ada, &read, late).await.unwrap();
    assert_eq!(late.overwritten[0].theirs["text"], "Fresh every day");
}

/// Nobody publishes or discards what they haven't seen.
pub async fn publishing_needs_the_version_that_was_seen<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let (ada, ben) = (office.person("editor").await, office.person("editor").await);
    let start = office.post(&ada, "Bread", &["one"]).await;
    let edited = office.edit(&ben, &start, say(&start, 0, "ONE")).await.unwrap().entry;

    let before = office.written().await;
    let refused = overtaken(content.publish(&ada, start.id, start.version).await);
    assert_eq!(refused.clashes.len(), 1);
    assert_eq!(
        (&refused.clashes[0].yours["text"], &refused.clashes[0].theirs["text"]),
        (&json!("one"), &json!("ONE"))
    );
    overtaken(content.discard(&ada, start.id, start.version).await);
    assert_eq!(office.written().await, before);

    // Another version that says the same is fine.
    let on = office.edit(&ben, &edited, say(&edited, 0, "two")).await.unwrap().entry;
    office.world().pass(QUIET_MINUTES * MINUTE);
    let back = office.edit(&ben, &on, say(&on, 0, "ONE")).await.unwrap().entry;
    assert_ne!(back.version, on.version);
    content.publish(&ada, start.id, back.version).await.unwrap();

    let untitled = office.post(&ada, "", &["text"]).await;
    let refused = content.publish(&ada, untitled.id, untitled.version).await;
    assert_eq!(refused.unwrap_err(), Error::NeedsTitle);
    let same = office.post(&ada, "Bread", &[]).await;
    let same = content.publish(&ada, same.id, same.version).await.unwrap();
    assert_eq!(same.slug, "bread-2");
}

/// Hours of autosaves are one version, until someone else edits, or a pause (record 0005, decision 9).
pub async fn autosaves_become_one_version<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let (ada, ben) = (office.person("editor").await, office.person("editor").await);
    let mut now = office.post(&ada, "Bread", &["one"]).await;
    let id = now.id;
    let count = async || content.history(&ada, id).await.unwrap().len();

    for minute in 0..60 {
        now = office
            .edit(&ada, &now, say(&now, 0, &format!("minute {minute}")))
            .await
            .unwrap()
            .entry;
        office.world().pass(MINUTE);
    }
    assert_eq!(count().await, 2, "made, and one session of edits");
    assert_eq!(texts(&office.get(&ada, id).await.page), ["minute 59"]);
    let items = content.history(&ada, id).await.unwrap();
    assert_eq!(items[0].version, now.version);

    let theirs = office.edit(&ben, &now, say(&now, 0, "ben")).await.unwrap().entry;
    let mine = office.edit(&ada, &theirs, say(&now, 0, "ada")).await.unwrap().entry;
    assert_eq!(count().await, 4, "ben's version is kept");
    office.world().pass(QUIET_MINUTES * MINUTE - 1);
    let mine = office.edit(&ada, &mine, say(&now, 0, "ada 2")).await.unwrap().entry;
    assert_eq!(count().await, 4);
    office.world().pass(QUIET_MINUTES * MINUTE);
    let mut now = office.edit(&ada, &mine, say(&now, 0, "ada 3")).await.unwrap().entry;
    assert_eq!(count().await, 5, "after a pause it's a new session");

    // What an AI tool or a program sends is a version each time.
    let program = Caller {
        through: Through::Program("importer".into()),
        ..ada.clone()
    };
    for caller in [ai(&ada, "connection-1", Permissions::default()), program] {
        for number in 0..2 {
            now = office
                .edit(&caller, &now, say(&now, 0, &format!("tool {number}")))
                .await
                .unwrap()
                .entry;
        }
    }
    assert_eq!(count().await, 9);
    // The log has the same sittings, and still everything that was saved.
    let log = async |standing| {
        let query = ChangeQuery {
            entities: Some(vec![id]),
            named: true,
            standing,
            newest_first: true,
            limit: 500,
            ..ChangeQuery::default()
        };
        storage.changes(&query).await.unwrap()
    };
    let lines: Vec<_> = log(true).await.iter().map(|one| one.event.operation_id).collect();
    let items = content.history(&ada, id).await.unwrap();
    assert_eq!(lines, items.iter().map(|item| item.change).collect::<Vec<_>>());
    let all = log(false).await;
    assert_eq!(all.len(), 1 + 60 + 1 + 2 + 1 + 4);
    let began: BTreeSet<_> = all.iter().map(|one| one.sitting).collect();
    assert_eq!(began.len(), 9, "each save knows its sitting");
    assert_eq!(all[67].sitting, all[67].event.operation_id, "the first save");
    assert!(all[8..68].iter().all(|one| one.sitting == all[67].event.operation_id));
    // Someone who still has a version that was saved over can go on from it.
    let old: Version = "1.7".parse().unwrap();
    let edits = EntryEdit::list_from_json(&json!([{ "do": "set_title", "title": "Loaf" }])).unwrap();
    let late = content.edit(&ben, id, old, &edits).await.unwrap();
    assert_eq!((late.entry.title.as_str(), late.overwritten.len()), ("Loaf", 0));
}

/// Every operation asks who is calling, says what is allowed, and writes nothing when it refuses. What may be
/// done is in the table in the core's own tests. This is about the operations keeping to it.
pub async fn every_operation_asks_who_is_calling<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    office.let_ai_publish().await;
    let content = office.content();
    let owner = office.person("administrator").await;
    let mut done = [0, 0];
    for role in ["administrator", "editor", "author", "contributor", "subscriber"] {
        let person = office.person(role).await;
        let callers = [
            person.clone(),
            ai(&person, "all", EVERYTHING),
            ai(&person, "new", Permissions::default()),
            ai(
                &person,
                "none",
                Permissions {
                    read: false,
                    write: false,
                    ..Permissions::default()
                },
            ),
        ];
        for caller in callers {
            // Nothing here changes what somebody may do.
            let access = componentor_core::access::Access::load(storage, &caller).await.unwrap();
            for mine in [true, false] {
                for status in [PostStatus::Draft, PostStatus::Publish, PostStatus::Trash] {
                    let author = if mine { &person } else { &owner };
                    let mut entry = office.entry_of(&owner, author, status).await;
                    let mut before = office.written().await;
                    for action in Action::ALL {
                        let row = format!("{role} {:?} mine={mine} {status} {action}", caller.through);

                        let result = office.perform(&caller, action, &entry).await;
                        let now = office.written().await;
                        let subject = componentor_core::access::Subject {
                            id: (action != Action::Create && action != Action::Find).then_some(entry.id),
                            post_type: "post".into(),
                            status: if action == Action::Create {
                                PostStatus::Draft
                            } else {
                                status
                            },
                            author: entry.post.author_id,
                        };
                        let may = access.check(action, &subject).is_ok();
                        match result {
                            Err(Error::Refused(refusal)) => {
                                assert!(!may, "{row}: {refusal}");
                                assert!(!refusal.allowed.contains(&action), "{row}");
                                assert!(!refusal.reason.is_empty());
                            }
                            Err(Error::NotFound) => {
                                assert!(!access.allowed(&subject).contains(&Action::Read) && !may, "{row}");
                            }
                            Err(error @ (Error::Invalid(_) | Error::InTrash)) => {
                                // Such as restoring something that isn't in the trash.
                                assert!(may, "{row}: {error}");
                                before = now;
                                continue;
                            }
                            Err(error) => panic!("{row}: {error}"),
                            Ok(()) => {
                                assert!(may, "{row}");
                                done[0] += 1;
                                // Whatever wrote nothing left the entry as it was.
                                if now != before {
                                    entry = office.entry_of(&owner, author, status).await;
                                    before = office.written().await;
                                }
                                continue;
                            }
                        }
                        assert_eq!(now, before, "{row} wrote something");
                        done[1] += 1;
                    }
                }
            }
        }
    }
    assert!(done[0] > 200 && done[1] > 400, "both happened: {done:?}");

    // Someone who is blocked can do nothing, also through an AI tool.
    let person = office.person("administrator").await;
    let user = stored(storage, Kind::User, person.user).await;
    let blocked = user.clone().with("status", Scalar::Text("blocked".into()));
    apply(
        storage,
        &office
            .world()
            .changes(|builder| builder.update(&user, blocked).map(|_| ())),
    )
    .await;
    let stranger = Caller {
        user: office.world().id(),
        through: Through::Dashboard,
    };
    let find = Find {
        post_type: "post".into(),
        ..Find::default()
    };
    for caller in [person.clone(), ai(&person, "all", EVERYTHING), stranger] {
        assert!(matches!(content.list(&caller, &find).await, Err(Error::Refused(_))));
    }
}

impl<S: Storage> Office<'_, S> {
    async fn entry_of(&self, owner: &Caller, author: &Caller, status: PostStatus) -> EntryView {
        let mut post = self
            .site
            .world
            .post("Bread", &format!("bread-{}", self.site.world.id()));
        post.author_id = Some(author.user);
        post.status = status;
        let (post, _) = self.site.create(post).await;
        self.get(owner, post.id).await
    }

    async fn perform(&self, caller: &Caller, action: Action, entry: &EntryView) -> Result<()> {
        let content = self.content();
        let (id, version) = (entry.id, entry.version);
        match action {
            Action::Find => {
                let find = Find {
                    post_type: "post".into(),
                    ..Find::default()
                };
                content.list(caller, &find).await.map(drop)
            }
            Action::Read => content.get(caller, id).await.map(drop),
            Action::History => content.history(caller, id).await.map(drop),
            Action::Preview => content.preview(caller, id).await.map(drop),
            Action::Create => {
                let new = NewEntry {
                    post_type: "post".into(),
                    title: "New".into(),
                    ..NewEntry::default()
                };
                content.create(caller, &new).await.map(drop)
            }
            Action::Edit => {
                let edits = [EntryEdit::Title("Edited".into())];
                content.edit(caller, id, version, &edits).await.map(drop)
            }
            Action::Discard => content.discard(caller, id, version).await.map(drop),
            Action::Publish => content.publish(caller, id, version).await.map(drop),
            Action::Unpublish => content.unpublish(caller, id).await.map(drop),
            Action::Trash => content.trash(caller, id).await.map(drop),
            Action::Restore => content.restore(caller, id).await.map(drop),
            Action::Delete => content.delete(caller, id).await,
            _ => unreachable!("it isn't about an entry"),
        }
    }
}

/// Every change says who made it, through what, and what it was (record 0006, decision 17).
pub async fn history_says_who_did_what_through_which_tool<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    office.let_ai_publish().await;
    let content = office.content();
    let ada = office.person("editor").await;
    let tool = ai(&ada, "connection-1", EVERYTHING);
    let entry = office.post(&tool, "Bread", &["one two three"]).await;
    let edited = office
        .edit(&tool, &entry, say(&entry, 0, "one 2 three"))
        .await
        .unwrap()
        .entry;
    content.publish(&ada, entry.id, edited.version).await.unwrap();
    content.trash(&tool, entry.id).await.unwrap();
    content.restore(&ada, entry.id).await.unwrap();

    let history = content.history(&ada, entry.id).await.unwrap();
    let told: Vec<_> = history
        .iter()
        .map(|item| {
            (
                item.action.as_deref().unwrap_or_default(),
                item.by.tool.as_deref().unwrap_or_default(),
            )
        })
        .collect();
    let expected = [
        ("restore", "dashboard"),
        ("trash", "Claude"),
        ("publish", "dashboard"),
        ("edit", "Claude"),
        ("create", "Claude"),
    ];
    assert_eq!(told, expected);
    let by = &history[1].by;
    assert_eq!(
        (by.kind, by.id.as_deref(), by.acts_for),
        (ActorKind::McpClient, Some("connection-1"), Some(ada.user))
    );
    let json = history[1].to_json();
    assert_eq!(
        json["by"],
        json!({ "kind": "mcp_client", "user": ada.user.to_string(), "tool": "Claude" })
    );

    let compared = content
        .compare(&ada, entry.id, entry.version, edited.version)
        .await
        .unwrap();
    let words = &compared["blocks"][0]["words"];
    assert!(
        words.to_string().contains("two") && words.to_string().contains('2'),
        "{compared}"
    );
    assert_eq!(compared["status"], json!({ "was": "draft", "now": "draft" }));
    let log = storage.changes_after(Seq::START, 1_000).await.unwrap();
    let last = log.last().unwrap();
    assert_eq!(last.event.action.as_deref(), Some("restore"));
    assert_eq!(last.event.actor.tool.as_deref(), Some("dashboard"));
}

/// One change is taken back, and what others did elsewhere stays. If someone changed the same since, nothing
/// happens and both come back (record 0006, decision 18).
pub async fn one_change_is_undone_and_the_rest_stays<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let (ada, ben) = (office.person("editor").await, office.person("editor").await);
    let tool = ai(&ada, "connection-1", Permissions::default());
    let start = office.post(&ada, "Bread", &["one", "two"]).await;
    let id = start.id;
    let last = async || content.history(&ada, id).await.unwrap()[0].change;
    let by_tool = office.edit(&tool, &start, say(&start, 0, "TOOL")).await.unwrap().entry;
    let change = last().await;
    office.edit(&ben, &by_tool, say(&start, 1, "BEN")).await.unwrap();
    let of_ben = last().await;

    let undone = content.undo(&ada, id, change).await.unwrap();
    assert_eq!(texts(&undone.page), ["one", "BEN"]);
    let history = content.history(&ada, id).await.unwrap();
    assert_eq!((history.len(), history[0].action.as_deref()), (4, Some("undo")));
    // Once more changes nothing, and the undo can be undone.
    let before = office.written().await;
    assert_eq!(content.undo(&ada, id, change).await.unwrap(), undone);
    assert_eq!(office.written().await, before);
    let redone = content.undo(&ada, id, history[0].change).await.unwrap();
    assert_eq!(texts(&redone.page), ["TOOL", "BEN"]);

    let edited = office
        .edit(&ben, &redone, say(&start, 0, "BEN too"))
        .await
        .unwrap()
        .entry;
    let before = office.written().await;
    let refused = overtaken(content.undo(&ada, id, change).await);
    assert_eq!(refused.clashes.len(), 1);
    let clash = &refused.clashes[0];
    assert_eq!(
        (&clash.yours["text"], &clash.theirs["text"]),
        (&json!("one"), &json!("BEN too"))
    );
    assert_eq!(
        clash.by.as_ref().and_then(|by| by.id.clone()),
        Some(ben.user.to_string())
    );
    assert_eq!(office.written().await, before);
    assert_eq!(office.get(&ada, id).await, edited);

    // An AI tool takes back its own changes, not a person's.
    assert!(matches!(content.undo(&tool, id, of_ben).await, Err(Error::Refused(_))));
    let own = office.edit(&tool, &edited, say(&start, 1, "TOOL")).await.unwrap().entry;
    let own_change = last().await;
    let other_tool = ai(&ada, "connection-2", EVERYTHING);
    assert!(matches!(
        content.undo(&other_tool, id, own_change).await,
        Err(Error::Refused(_))
    ));
    let back = content.undo(&tool, id, own_change).await.unwrap();
    assert_eq!(said(&back), said(&edited));
    assert_ne!(own.version, back.version);
    assert!(matches!(
        content.undo(&ada, id, office.world().id()).await,
        Err(Error::Invalid(_))
    ));

    // Publishing, too. Undoing it takes the right to unpublish.
    let published = content.publish(&ada, id, back.version).await.unwrap();
    assert_eq!(published.post.status, PostStatus::Publish);
    let publish = last().await;
    let hidden = content.undo(&ben, id, publish).await.unwrap();
    assert_eq!(
        (hidden.post.status, hidden.post.published_at),
        (PostStatus::Draft, None)
    );
    assert_eq!(texts(&hidden.page), texts(&published.page));

    // The title is a part like any other.
    let title = |title: &str| json!([{ "do": "set_title", "title": title }]);
    let named = office.edit(&ada, &hidden, title("Ada")).await.unwrap().entry;
    let naming = last().await;
    let renamed = office.edit(&ben, &named, title("Ben")).await.unwrap().entry;
    let refused = overtaken(content.undo(&ada, id, naming).await);
    assert_eq!(
        (&refused.clashes[0].part, &refused.clashes[0].theirs),
        (&Part::Title, &json!("Ben"))
    );
    assert_eq!(office.get(&ada, id).await, renamed);

    // A tool that may no longer publish can't undo publishing either. What it may do about an entry that it made is in
    // `ai_tools`.
    office.let_ai_publish().await;
    let full = ai(&ada, "connection-1", EVERYTHING);
    let by_tool = office.post(&full, "By a tool", &["one"]).await;
    content.publish(&full, by_tool.id, by_tool.version).await.unwrap();
    let publishing = content.history(&ada, by_tool.id).await.unwrap()[0].change;
    let before = office.written().await;
    let undone = content.undo(&tool, by_tool.id, publishing).await;
    assert!(
        matches!(&undone, Err(Error::Refused(why)) if why.action == Action::Unpublish),
        "{undone:?}"
    );
    assert!(matches!(
        content.undo_session(&tool, publishing).await,
        Err(Error::Refused(_))
    ));
    assert_eq!(office.written().await, before);

    // Undoing the making of an entry puts it in the trash, if nobody has worked on it.
    let new = office.post(&ada, "New", &["one"]).await;
    let made = content.history(&ada, new.id).await.unwrap()[0].change;
    office.edit(&ben, &new, say(&new, 0, "work")).await.unwrap();
    overtaken(content.undo(&ada, new.id, made).await);
    let edited = content.history(&ada, new.id).await.unwrap()[0].change;
    content.undo(&ada, new.id, edited).await.unwrap();
    let gone = content.undo(&ada, new.id, made).await.unwrap();
    assert_eq!(gone.post.status, PostStatus::Trash);
}

/// Everything a tool did without a long pause is taken back at once, on all entries, or nothing is.
pub async fn a_session_is_undone_whole_or_not_at_all<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    office.let_ai_publish().await;
    let content = office.content();
    let ada = office.person("editor").await;
    let tool = ai(&ada, "connection-1", EVERYTHING);
    let other = ai(&ada, "connection-2", EVERYTHING);
    let (one, two) = (
        office.post(&ada, "One", &["a", "b"]).await,
        office.post(&ada, "Two", &["c"]).await,
    );
    let latest = async |id: Id| content.history(&ada, id).await.unwrap()[0].change;

    office.world().pass(QUIET_MINUTES * MINUTE);
    let early = office
        .edit(&tool, &one, say(&one, 0, "before the pause"))
        .await
        .unwrap()
        .entry;
    office.world().pass(QUIET_MINUTES * MINUTE);
    let edited = office
        .edit(&tool, &early, say(&one, 0, "in the session"))
        .await
        .unwrap()
        .entry;
    office.world().pass(QUIET_MINUTES * MINUTE - 1);
    let edited = content.publish(&tool, one.id, edited.version).await.unwrap();
    let middle = latest(one.id).await;
    office
        .edit(&other, &edited, say(&one, 1, "another tool"))
        .await
        .unwrap();
    office.world().pass(QUIET_MINUTES * MINUTE - 1);
    let two_now = office.edit(&tool, &two, say(&two, 0, "C")).await.unwrap().entry;
    let new = office.post(&tool, "Three", &["new"]).await;
    let lost = office.post(&tool, "Four", &["new"]).await;
    content.trash(&ada, lost.id).await.unwrap();
    content.delete(&ada, lost.id).await.unwrap();

    // Someone works on one of them, so nothing at all happens.
    let blocked = office.edit(&ada, &two_now, say(&two, 0, "ada")).await.unwrap().entry;
    let blocking = latest(two.id).await;
    let before = office.written().await;
    overtaken(content.undo_session(&ada, middle).await);
    assert_eq!(office.written().await, before);
    assert_eq!(office.get(&ada, two.id).await, blocked);
    content.undo(&ada, two.id, blocking).await.unwrap();

    assert!(matches!(
        content.undo_session(&other, middle).await,
        Err(Error::Refused(_))
    ));
    let undone = content.undo_session(&ada, middle).await.unwrap();
    let changed: BTreeSet<Id> = undone.entries.iter().map(|entry| entry.id).collect();
    assert_eq!(changed, [one.id, two.id, new.id].into());
    assert_eq!(undone.gone, 1);
    let now = office.get(&ada, one.id).await;
    assert_eq!(texts(&now.page), ["before the pause", "another tool"]);
    assert_eq!(now.post.status, PostStatus::Draft);
    assert_eq!(texts(&office.get(&ada, two.id).await.page), ["c"]);
    assert_eq!(office.get(&ada, new.id).await.post.status, PostStatus::Trash);

    // It was one change, which can be undone like any other, and doing it again changes nothing.
    let changes: BTreeSet<Id> = [latest(one.id).await, latest(two.id).await, latest(new.id).await].into();
    assert_eq!(changes.len(), 1);
    assert_eq!(content.undo_session(&ada, middle).await.unwrap().entries, []);
}

/// Any series of changes by people and AI tools, taken back one by one or session by session, gives back what
/// there was, exactly (record 0006, decision 18).
pub async fn any_series_of_changes_can_be_undone<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    office.let_ai_publish().await;
    let content = office.content();
    let (ada, ben) = (office.person("editor").await, office.person("administrator").await);
    let tool = ai(&ada, "connection-1", EVERYTHING);
    let program = Caller {
        through: Through::Program("importer".into()),
        ..ben.clone()
    };
    let callers = [&ada, &ben, &tool, &program];
    let pick = |count| office.site.pick(count);
    let (mut done, mut refused) = (0, 0);
    let rounds = crate::rounds(12);
    for round in 0..rounds {
        let by_session = round % 2 == 1;
        let start = office
            .post(&ada, &format!("Entry {round}"), &["one two", "three", "four five six"])
            .await;
        office.world().pass(QUIET_MINUTES * MINUTE);
        let first = content.history(&ada, start.id).await.unwrap().len();
        let mut before_session = vec![(office.world().now(), said(&start))];
        let mut entry = start.clone();
        let mut caller = callers[pick(4)];
        for _ in 0..25 {
            if by_session && pick(4) == 0 {
                caller = callers[pick(4)];
                office.world().pass(QUIET_MINUTES * MINUTE);
                before_session.push((office.world().now(), said(&entry)));
            } else if !by_session {
                caller = callers[pick(4)];
                office.world().pass(i64::try_from(pick(40)).unwrap() * MINUTE);
            }
            match office.anything(caller, &entry).await {
                Ok(()) => done += 1,
                Err(Error::Invalid(_) | Error::InTrash) => refused += 1,
                Err(error) => panic!("round {round}: {error}"),
            }
            entry = office.get(&ada, start.id).await;
        }

        let mut history = content.history(&ada, start.id).await.unwrap();
        history.truncate(history.len() - first);
        if by_session {
            while let Some((began, expected)) = before_session.pop() {
                if let Some(newest) = history.first().filter(|item| item.at >= began) {
                    // What is undone here isn't part of a session that is undone next.
                    office.world().pass(QUIET_MINUTES * MINUTE);
                    let undone = content.undo_session(&ben, newest.change).await.unwrap();
                    assert!(undone.from >= began);
                    history.retain(|item| item.at < began);
                }
                assert_eq!(said(&office.get(&ada, start.id).await), expected, "round {round}");
            }
        } else {
            for item in &history {
                content.undo(&ben, start.id, item.change).await.unwrap();
            }
        }
        assert_eq!(said(&office.get(&ada, start.id).await), said(&start), "round {round}");
    }
    assert!(
        done > 12 * rounds && 2 * refused > 3 * rounds,
        "both happened: {done} done, {refused} refused"
    );
}

impl<S: Storage> Office<'_, S> {
    /// Something that can be done to an entry, right or wrong.
    pub(crate) async fn anything(&self, caller: &Caller, entry: &EntryView) -> Result<()> {
        let pick = |count| self.site.pick(count);
        let content = self.content();
        let (id, version) = (entry.id, entry.version);
        let blocks: Vec<String> = entry
            .page
            .elements()
            .map(|block| block.id().as_str().to_owned())
            .collect();
        let any = || blocks.get(pick(blocks.len() + 1)).cloned();
        let at = || match (pick(3), any()) {
            (0, Some(id)) => json!({ "before": id }),
            (1, Some(id)) => json!({ "after": id }),
            _ => json!({ "end_of": null }),
        };
        let gone = || "zzzzzzzzzz".to_owned();
        let edit = |kind: usize| match kind {
            0 => json!({ "do": "set_title", "title": format!("Title {}", pick(5)) }),
            1 => json!({ "do": "set_slug", "slug": format!("slug-{id}-{}", pick(3)) }),
            2 | 3 => json!({ "do": "insert", "block": paragraph(&format!("new {}", pick(9))), "at": at() }),
            4 => json!({ "do": "move", "block": any().unwrap_or_else(gone), "at": at() }),
            5 => json!({ "do": "remove", "block": any().unwrap_or_else(gone) }),
            _ => {
                let text = format!("some {} words", pick(50));
                json!({ "do": "replace_text", "block": any().unwrap_or_else(gone), "text": text })
            }
        };
        match pick(14) {
            0 => content.publish(caller, id, version).await.map(drop),
            1 => content.unpublish(caller, id).await.map(drop),
            2 => content.trash(caller, id).await.map(drop),
            3 | 4 => content.restore(caller, id).await.map(drop),
            5 if matches!(caller.through, Through::Dashboard) => content.discard(caller, id, version).await.map(drop),
            _ => {
                let edits: Json = (0..=pick(3)).map(|_| edit(pick(9))).collect();
                self.edit(caller, entry, edits).await.map(drop)
            }
        }
    }
}

/// A draft holds a copy of everything, but only what was changed in it counts. The rest follows what is live,
/// such as a price that is the same in every language.
pub async fn a_draft_follows_what_changes_elsewhere<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    office.site.speak(&["nb"]).await;
    office.site.share(&["price", "color"]).await;
    let content = office.content();
    let ada = office.person("editor").await;
    let bread = NewEntry {
        post_type: "post".into(),
        title: "Bread".into(),
        fields: json!({ "price": 10, "color": "brown" }).as_object().unwrap().clone(),
        content: Some(json!({ "root": [paragraph("Fresh")] })),
        ..NewEntry::default()
    };
    let bread = content.create(&ada, &bread).await.unwrap();
    let bread = content.publish(&ada, bread.id, bread.version).await.unwrap();
    let translation = |language: &str| NewEntry {
        post_type: "post".into(),
        language: Some(tag(language)),
        translation_of: Some(bread.id),
        title: "Brød".into(),
        ..NewEntry::default()
    };
    // The copy would show a tool that may only write what it may not read.
    let blind = Permissions {
        read: false,
        ..Permissions::default()
    };
    let refused = content
        .create(&ai(&ada, "connection-1", blind), &translation("nb"))
        .await;
    assert!(
        matches!(&refused, Err(Error::Refused(why)) if why.action == Action::Read),
        "{refused:?}"
    );
    let brod = content.create(&ada, &translation("nb")).await.unwrap();
    assert_eq!(brod.page, bread.page, "it starts as a copy, with the same ids");
    assert_eq!(brod.fields, bread.fields);
    assert!(
        content.create(&ada, &translation("nb")).await.is_err(),
        "there is one already"
    );
    assert!(
        content.create(&ada, &translation("de")).await.is_err(),
        "the site doesn't have it"
    );

    let edits =
        json!([{ "do": "set_title", "title": "Rugbrød" }, { "do": "set_field", "field": "color", "value": "dark" }]);
    office.edit(&ada, &brod, edits).await.unwrap();
    let price = office
        .edit(
            &ada,
            &bread,
            json!([{ "do": "set_field", "field": "price", "value": 12 }]),
        )
        .await
        .unwrap()
        .entry;
    assert_eq!(
        office.get(&ada, brod.id).await.fields["price"],
        10,
        "nothing is published yet"
    );
    content.publish(&ada, bread.id, price.version).await.unwrap();

    let now = office.get(&ada, brod.id).await;
    assert_eq!(
        (now.title.as_str(), &now.fields["price"], &now.fields["color"]),
        ("Rugbrød", &json!(12), &json!("dark"))
    );
    let history = content.history(&ada, brod.id).await.unwrap();
    assert_eq!(history[0].action, None, "it only followed");
    content.publish(&ada, brod.id, now.version).await.unwrap();
    let bread = office.get(&ada, bread.id).await;
    assert_eq!(
        (&bread.fields["price"], &bread.fields["color"]),
        (&json!(12), &json!("dark"))
    );

    // Wrong values and unknown fields are refused, and nothing but text is in a text with formatting.
    let refused = office
        .edit(
            &ada,
            &bread,
            json!([{ "do": "set_field", "field": "price", "value": "cheap" }]),
        )
        .await;
    assert!(matches!(refused, Err(Error::Fields(_))), "{refused:?}");
    let rich = json!([{ "name": "notes", "type": "rich_text" }]);
    office
        .site
        .define("notes", Location::PostType("post".into()), rich)
        .await;
    let notes = |text: &str| json!([{ "do": "set_field", "field": "notes", "value": text }]);
    let refused = office.edit(&ada, &bread, notes("<script>alert(1)</script>")).await;
    assert!(matches!(refused, Err(Error::Fields(_))), "{refused:?}");
    let written = "<paragraph>Keep it <b>dry</b></paragraph>\n";
    let noted = office.edit(&ada, &bread, notes(written)).await.unwrap().entry;
    assert_eq!(noted.withheld, Vec::<String>::new());
    assert_eq!(noted.to_text_json()["fields"]["notes"], written);
    let compared = content
        .compare(&ada, bread.id, bread.version, noted.version)
        .await
        .unwrap();
    assert!(compared.to_string().contains("Keep it dry"), "{compared}");
    // Two who write in different places of it have both written.
    let mut hers = noted.fields["notes"].clone();
    hers["_text"][0]["props"] =
        json!({ "text": "Keep it very dry", "marks": [{ "type": "bold", "from": 8, "to": 16 }] });
    let inside = notes("<paragraph>Keep it <b>dry</b> inside</paragraph>");
    office.edit(&ada, &noted, inside).await.unwrap();
    let seen = json!({ "fields": { "notes": noted.fields["notes"] } });
    let save = json!({ "window": office.world().id().to_string(), "number": 1, "seen": seen });
    let save = Save::from_json(&save, &Elements::built_in()).unwrap();
    let edits = json!([{ "do": "set_field", "field": "notes", "value": hers }]);
    let edits = EntryEdit::list_from_json(&edits).unwrap();
    let answer = content
        .save(&ada, bread.id, noted.version, &edits, &save)
        .await
        .unwrap();
    assert_eq!(answer["overwritten"], json!([]));
    let now = office.get(&ada, bread.id).await.to_text_json();
    let now = now["fields"]["notes"].as_str().unwrap();
    assert!(now.contains("very") && now.contains("inside"), "{now}");
}

/// Whoever changes a value that is the same in every language changes the other versions, so that takes the right
/// to change those.
pub async fn shared_values_need_rights_to_every_version<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    office.site.speak(&["nb"]).await;
    office.site.share(&["price"]).await;
    let content = office.content();
    let (ada, eva) = (office.person("editor").await, office.person("author").await);
    let bread = office.post(&ada, "Bread", &["text"]).await;
    let price = |price: i64| json!([{ "do": "set_field", "field": "price", "value": price }]);
    let bread = office.edit(&ada, &bread, price(10)).await.unwrap().entry;
    let bread = content.publish(&ada, bread.id, bread.version).await.unwrap();
    let translation = NewEntry {
        post_type: "post".into(),
        language: Some(tag("nb")),
        translation_of: Some(bread.id),
        title: "Brød".into(),
        ..NewEntry::default()
    };
    let brod = content.create(&eva, &translation).await.unwrap();
    let brod = office.edit(&eva, &brod, price(1)).await.unwrap().entry;
    let before = office.written().await;
    let refused = content.publish(&eva, brod.id, brod.version).await;
    assert!(
        matches!(&refused, Err(Error::Refused(why)) if why.entry == Some(bread.id)),
        "{refused:?}"
    );
    assert_eq!(office.written().await, before);
    assert_eq!(office.get(&ada, bread.id).await, bread);
    let brod = office.edit(&eva, &brod, price(10)).await.unwrap().entry;
    let brod = content.publish(&eva, brod.id, brod.version).await.unwrap();

    // Two versions that share what changed can't be undone at once, and it says so.
    let now = office.edit(&ada, &bread, price(11)).await.unwrap().entry;
    content.publish(&ada, bread.id, now.version).await.unwrap();
    let now = office.get(&ada, brod.id).await;
    let now = office.edit(&ada, &now, price(12)).await.unwrap().entry;
    content.publish(&ada, brod.id, now.version).await.unwrap();
    let change = content.history(&ada, brod.id).await.unwrap()[0].change;
    let before = office.written().await;
    let refused = content.undo_session(&ada, change).await;
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(office.written().await, before);
    content.undo(&ada, brod.id, change).await.unwrap();
    for id in [bread.id, brod.id] {
        let live = &stored(storage, Kind::Post, id).await;
        assert_eq!(live.fields().unwrap()["price"], 11);
    }
}

/// The moment before something is asked of storage for the first time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Moment {
    Write,
    /// What the history said is kept may be gone by then.
    ReadRevisions,
    /// Records are asked for, and something was asked at least this many times before.
    Query(usize),
}

/// Storage in which something else happens at a [`Moment`], as when someone is a moment earlier. It counts what is
/// asked of it.
pub(crate) struct Meanwhile<'a, S> {
    storage: &'a S,
    moment: Moment,
    first: RefCell<Option<Pin<Box<dyn Future<Output = ()> + 'a>>>>,
    queries: Cell<usize>,
    /// How many of them were for posts with all they hold.
    whole_posts: Cell<usize>,
    /// How many whole versions of anything were read.
    versions: Cell<usize>,
}

impl<'a, S> Meanwhile<'a, S> {
    /// `first` happens right before the first write.
    pub(crate) fn new(storage: &'a S, first: impl Future<Output = ()> + 'a) -> Self {
        Self::at(storage, Moment::Write, first)
    }

    /// `first` happens after the history of something was read, and before its revisions are.
    pub(crate) fn before_revisions(storage: &'a S, first: impl Future<Output = ()> + 'a) -> Self {
        Self::at(storage, Moment::ReadRevisions, first)
    }

    /// `first` happens before records are asked for, once something was asked `times` times.
    fn after_queries(storage: &'a S, times: usize, first: impl Future<Output = ()> + 'a) -> Self {
        Self::at(storage, Moment::Query(times), first)
    }

    /// Whether what happens in between has happened.
    fn has_happened(&self) -> bool {
        self.first.borrow().is_none()
    }

    fn at(storage: &'a S, moment: Moment, first: impl Future<Output = ()> + 'a) -> Self {
        Self {
            storage,
            moment,
            first: RefCell::new(Some(Box::pin(first))),
            queries: Cell::new(0),
            whole_posts: Cell::new(0),
            versions: Cell::new(0),
        }
    }

    /// How many times something was asked since the last time this was.
    pub(crate) fn queries(&self) -> usize {
        self.queries.take()
    }

    async fn reach(&self, moment: Moment) {
        let first = (moment == self.moment).then(|| self.first.take()).flatten();
        if let Some(first) = first {
            first.await;
        }
    }

    /// How many times posts were read with all they hold since the last time this was asked.
    pub(crate) fn whole_posts(&self) -> usize {
        self.whole_posts.take()
    }

    /// How many whole versions were read since the last time this was asked.
    pub(crate) fn versions(&self) -> usize {
        self.versions.take()
    }

    /// The storage itself, for one query.
    fn ask(&self) -> &'a S {
        self.queries.set(self.queries.get() + 1);
        self.storage
    }
}

impl<S: Storage> Storage for Meanwhile<'_, S> {
    async fn load(&self, kind: Kind, id: Id) -> Result<Option<Record>> {
        if kind == Kind::Post {
            self.whole_posts.set(self.whole_posts.get() + 1);
        }
        self.ask().load(kind, id).await
    }

    async fn query(&self, query: &Query) -> Result<componentor_core::Page> {
        if matches!(self.moment, Moment::Query(times) if self.queries.get() >= times) {
            self.reach(self.moment).await;
        }
        if query.kind == Kind::Post {
            self.whole_posts.set(self.whole_posts.get() + 1);
        }
        self.ask().query(query).await
    }

    async fn rows(&self, query: &Query, columns: &[&str]) -> Result<Vec<Row>> {
        self.ask().rows(query, columns).await
    }

    async fn apply(&self, changes: &ChangeSet) -> Result<Applied> {
        self.reach(Moment::Write).await;
        self.ask().apply(changes).await
    }

    async fn newest_of_each(&self, query: &Query, most: u32, copies_by: Option<Id>) -> Result<Vec<Outline>> {
        self.ask().newest_of_each(query, most, copies_by).await
    }

    async fn last_save(&self, window: Id) -> Result<Option<Saved>> {
        self.ask().last_save(window).await
    }

    async fn places_left(&self, post_type: &str, language: &LanguageTag, slugs: &[String]) -> Result<Vec<PlaceLeft>> {
        self.ask().places_left(post_type, language, slugs).await
    }

    async fn published_parts(&self, size: u32) -> Result<Vec<Id>> {
        self.ask().published_parts(size).await
    }

    async fn changes_after(&self, after: Seq, limit: u32) -> Result<Vec<StoredChange>> {
        self.ask().changes_after(after, limit).await
    }

    async fn revisions(&self, kind: Kind, id: Id) -> Result<Vec<Revision>> {
        self.ask().revisions(kind, id).await
    }

    async fn history(&self, kind: Kind, id: Id) -> Result<Vec<RevisionInfo>> {
        self.ask().history(kind, id).await
    }

    async fn revision(&self, kind: Kind, id: Id, number: u64) -> Result<Option<Revision>> {
        self.ask().revision(kind, id, number).await
    }

    async fn revisions_numbered(&self, kind: Kind, id: Id, numbers: &[u64]) -> Result<Vec<Revision>> {
        self.reach(Moment::ReadRevisions).await;
        self.versions.set(self.versions.get() + numbers.len());
        self.ask().revisions_numbered(kind, id, numbers).await
    }

    async fn changes(&self, query: &ChangeQuery) -> Result<Vec<StoredChange>> {
        self.ask().changes(query).await
    }

    async fn set_aside(&self, key: &FileKey, until: Timestamp) -> Result<()> {
        self.ask().set_aside(key, until).await
    }

    async fn unused_files(&self, which: Unused<'_>, limit: u32) -> Result<Vec<FileKey>> {
        self.ask().unused_files(which, limit).await
    }

    async fn forget_files(&self, key: &FileKey) -> Result<()> {
        self.ask().forget_files(key).await
    }

    async fn count(&self, query: &Query) -> Result<u64> {
        self.ask().count(query).await
    }

    async fn space_used(&self) -> Result<u64> {
        self.ask().space_used().await
    }
}

/// Someone else gets in between reading and writing. Whatever it is, the operation sees it in the end.
pub async fn what_happens_right_before_a_write_is_seen<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let (ada, ben) = (office.person("editor").await, office.person("editor").await);
    let tool = ai(&ada, "connection-1", Permissions::default());
    let title = |title: &str| [EntryEdit::Title(title.into())];
    let entry = office.post(&ada, "Bread", &["one"]).await;
    let (id, version) = (entry.id, entry.version);
    let trash_and_delete = async {
        content.trash(&ben, id).await.unwrap();
        content.delete(&ben, id).await.unwrap();
    };
    let between = Meanwhile::new(storage, trash_and_delete);
    let edited = Content::new(&between, office.world())
        .edit(&ada, id, version, &title("x"))
        .await;
    assert_eq!(edited, Err(Error::NotFound));
    assert_eq!(
        storage.load(Kind::Draft, id).await,
        Ok(None),
        "no draft without an entry"
    );

    let entry = office.post(&ada, "Bread", &["one"]).await;
    let (id, version) = (entry.id, entry.version);
    let between = Meanwhile::new(storage, async {
        content.trash(&ben, id).await.unwrap();
    });
    let edited = Content::new(&between, office.world())
        .edit(&ada, id, version, &title("x"))
        .await;
    assert!(matches!(edited, Err(Error::InTrash)), "it's in the trash: {edited:?}");

    let entry = office.post(&ada, "Bread", &["one"]).await;
    let (id, version) = (entry.id, entry.version);
    let between = Meanwhile::new(storage, async {
        content.edit(&ben, id, version, &title("Ben")).await.unwrap();
    });
    let edited = Content::new(&between, office.world())
        .edit(&tool, id, version, &title("tool"))
        .await;
    overtaken(edited);
    let now = office.get(&ada, id).await;
    assert_eq!(now.title, "Ben");

    let between = Meanwhile::new(storage, async {
        content.edit(&ben, id, now.version, &title("Ben 2")).await.unwrap();
    });
    overtaken(
        Content::new(&between, office.world())
            .publish(&ada, id, now.version)
            .await,
    );
    assert_eq!(office.get(&ada, id).await.post.status, PostStatus::Draft);

    let change = content.history(&ada, id).await.unwrap()[0].change;
    let now = office.get(&ada, id).await;
    let between = Meanwhile::new(storage, async {
        content.edit(&ada, id, now.version, &title("Ada")).await.unwrap();
    });
    overtaken(Content::new(&between, office.world()).undo(&ben, id, change).await);
    assert_eq!(office.get(&ada, id).await.title, "Ada");

    // What comes out of the trash gets another address, also when somebody takes its own at the same moment.
    let [entry, other] = [
        office.post(&ada, "Buns", &["one"]).await,
        office.post(&ben, "Buns", &["one"]).await,
    ];
    let published = content.publish(&ada, entry.id, entry.version).await.unwrap();
    content.trash(&ada, entry.id).await.unwrap();
    let between = Meanwhile::new(storage, async {
        let took = content.publish(&ben, other.id, other.version).await.unwrap();
        assert_eq!(took.post.slug, published.post.slug);
    });
    let restored = Content::new(&between, office.world())
        .restore(&ada, entry.id)
        .await
        .unwrap();
    assert!(between.has_happened());
    assert_eq!(restored.post.status, PostStatus::Draft);
    assert_eq!(restored.post.slug, format!("{}-2", published.post.slug));
}

/// The trash, restoring, and deleting for good.
pub async fn the_trash_keeps_an_entry_until_it_is_deleted_for_good<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let ada = office.person("editor").await;
    let entry = office.post(&ada, "Bread", &["one"]).await;
    let entry = content.publish(&ada, entry.id, entry.version).await.unwrap();
    let edited = office.edit(&ada, &entry, say(&entry, 0, "two")).await.unwrap().entry;
    assert!(content.delete(&ada, entry.id).await.is_err(), "it isn't in the trash");
    assert!(content.restore(&ada, entry.id).await.is_err());

    let trashed = content.trash(&ada, entry.id).await.unwrap();
    assert!(office.edit(&ada, &trashed, say(&entry, 0, "x")).await.is_err());
    assert!(content.publish(&ada, entry.id, trashed.version).await.is_err());
    // Another entry takes the address meanwhile.
    let other = office.post(&ada, "Bread", &[]).await;
    let other = content.publish(&ada, other.id, other.version).await.unwrap();
    assert_eq!(other.slug, "bread");
    let restored = content.restore(&ada, entry.id).await.unwrap();
    assert_eq!(
        (restored.post.status, restored.slug.as_str()),
        (PostStatus::Draft, "bread-2")
    );
    assert_eq!(
        texts(&restored.page),
        texts(&edited.page),
        "the working copy came along"
    );
    let taken = office
        .edit(&ada, &restored, json!([{ "do": "set_slug", "slug": "bread" }]))
        .await;
    assert!(
        matches!(&taken, Err(Error::SlugTaken { free, .. }) if free == "bread-2"),
        "{taken:?}"
    );

    content.trash(&ada, entry.id).await.unwrap();
    content.delete(&ada, entry.id).await.unwrap();
    assert_eq!(content.get(&ada, entry.id).await, Err(Error::NotFound));
    for kind in [Kind::Post, Kind::Draft] {
        assert_eq!(storage.load(kind, entry.id).await, Ok(None));
    }
}

/// Lists hold what the caller may read, newest first, each entry once.
pub async fn lists_show_each_entry_once_and_only_what_may_be_read<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let (ada, eva) = (office.person("editor").await, office.person("author").await);
    let reader = office.person("subscriber").await;
    let mut entries = Vec::new();
    for number in 0..130 {
        office.world().pass(i64::try_from(office.site.pick(2)).unwrap());
        let by = if number % 3 == 0 { &eva } else { &ada };
        let entry = office.post(by, &format!("Entry {number}"), &[]).await;
        entries.push((entry, number % 3 == 0));
    }
    let mut published = BTreeSet::new();
    for _ in 0..60 {
        office.world().pass(1);
        let index = office.site.pick(entries.len());
        let now = office.get(&ada, entries[index].0.id).await;
        if office.site.pick(2) == 0 {
            content.publish(&ada, now.id, now.version).await.unwrap();
            published.insert(now.id);
        } else {
            let title = format!("{} Ærlig", now.title);
            let edits = json!([{ "do": "set_title", "title": title }]);
            office.edit(&ada, &now, edits).await.unwrap();
        }
    }

    let all = async |caller: &Caller, find: Find| {
        let mut find = Find {
            post_type: "post".into(),
            ..find
        };
        let mut found = Vec::new();
        loop {
            let page = content.list(caller, &find).await.unwrap();
            assert!(page.entries.len() <= find.limit.unwrap_or(20) as usize);
            found.extend(page.entries);
            let Some(next) = page.next else {
                return found;
            };
            find.after = Some(next);
        }
    };
    let few = Find {
        limit: Some(7),
        ..Find::default()
    };
    let everything = all(&ada, few.clone()).await;
    let ids: BTreeSet<Id> = everything.iter().map(|entry| entry.id).collect();
    assert_eq!((everything.len(), ids.len()), (130, 130));
    let order: Vec<_> = everything.iter().map(|entry| (entry.changed_at, entry.id)).collect();
    assert!(order.is_sorted_by(|one, next| one > next), "newest first");
    for entry in &everything {
        let now = office.get(&ada, entry.id).await;
        assert_eq!((&entry.title, entry.version), (&now.title, now.version));
        assert_eq!(entry.unpublished_changes, now.unpublished_changes);
    }
    let created = all(
        &ada,
        Find {
            sort: Sort::Created,
            ..few.clone()
        },
    )
    .await;
    assert_eq!(created.len(), 130);
    assert!(created.is_sorted_by(|one, next| (one.created_at, one.id) > (next.created_at, next.id)));

    let of_eva: BTreeSet<Id> = entries
        .iter()
        .filter(|(_, hers)| *hers)
        .map(|(entry, _)| entry.id)
        .collect();
    for (caller, expected) in [
        (&eva, of_eva.union(&published).copied().collect()),
        (&reader, published.clone()),
    ] {
        let found = all(caller, few.clone()).await;
        let ids: BTreeSet<Id> = found.iter().map(|entry| entry.id).collect();
        assert_eq!((ids.len(), &ids), (found.len(), &expected));
        for entry in &found {
            let now = office.get(caller, entry.id).await;
            assert_eq!(
                (&entry.title, entry.version),
                (&now.title, now.version),
                "no word about drafts"
            );
        }
    }

    // A role of the site's own that may edit what others make, but not what is private.
    let world = office.world();
    let role = world.id();
    let helper = office.person("subscriber").await;
    let mut builder = world.builder();
    let record = Record::new(Kind::Role, role).with("name", Scalar::Text("helper".into()));
    builder
        .insert(record.with("label", Scalar::Text("Helper".into())))
        .unwrap();
    for capability in ["read", "edit_posts", "edit_others_posts"] {
        let grant = Record::new(Kind::RoleCapability, world.id()).with("role_id", Scalar::Id(role));
        builder
            .insert(grant.with("capability", Scalar::Text(capability.into())))
            .unwrap();
    }
    apply(storage, &builder.build()).await;
    let mut builder = world.builder();
    roles::assign(storage, &mut builder, helper.user, "helper")
        .await
        .unwrap();
    apply(storage, &builder.build()).await;
    let private = office.entry_of(&ada, &ada, PostStatus::Private).await.id;
    let found = all(&helper, few.clone()).await;
    assert_eq!(found.len(), 130);
    assert!(found.iter().all(|entry| entry.id != private));
    let record = stored(storage, Kind::Post, private).await;
    apply(storage, &world.changes(|builder| builder.delete(&record).map(|_| ()))).await;

    let search = |text: &str| Find {
        search: Some(text.into()),
        ..few.clone()
    };
    let expected = everything.iter().filter(|entry| entry.title.contains("Ærlig")).count();
    assert!(expected > 5);
    assert_eq!(all(&ada, search("æRLIG")).await.len(), expected);
    assert_eq!(all(&ada, search("entry 12")).await.len(), 11, "12, and 120 to 129");
    for nothing in ["%", "_", "\\", "entry%1", "'", "zebra"] {
        assert!(all(&ada, search(nothing)).await.is_empty(), "{nothing}");
    }
    let live = Find {
        status: Some(PostStatus::Publish),
        ..few.clone()
    };
    assert_eq!(all(&ada, live).await.len(), published.len());
    let norwegian = Find {
        language: Some(tag("nb")),
        ..few.clone()
    };
    assert!(all(&ada, norwegian).await.is_empty());

    content.trash(&ada, everything[0].id).await.unwrap();
    assert_eq!(all(&ada, few.clone()).await.len(), 129);
    let trash = Find {
        status: Some(PostStatus::Trash),
        ..few.clone()
    };
    assert_eq!(all(&ada, trash).await.len(), 1);
    for wrong in [
        Find {
            limit: Some(0),
            ..few.clone()
        },
        Find {
            limit: Some(101),
            ..few.clone()
        },
        Find {
            after: Some("1.x".into()),
            ..few.clone()
        },
    ] {
        let wrong = Find {
            post_type: "post".into(),
            ..wrong
        };
        assert!(
            matches!(content.list(&ada, &wrong).await, Err(Error::Invalid(_))),
            "{wrong:?}"
        );
    }
    let unknown = Find {
        post_type: "nothing".into(),
        ..few
    };
    assert!(content.list(&ada, &unknown).await.is_err());
}

/// Only pages have a parent, and it must be there.
pub async fn new_entries_are_checked<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let (ada, author) = (office.person("editor").await, office.person("author").await);
    let page = NewEntry {
        post_type: "page".into(),
        title: "About".into(),
        slug: "about".into(),
        ..NewEntry::default()
    };
    let about = content.create(&ada, &page).await.unwrap();
    let child = NewEntry {
        parent: Some(about.id),
        ..page.clone()
    };
    let child = content.create(&ada, &child).await.unwrap();
    assert_eq!(child.parent, Some(about.id));
    let refused = content.create(&author, &page).await;
    assert!(matches!(refused, Err(Error::Refused(_))), "{refused:?}");
    let new = |json: Json| NewEntry::from_json("post", &json);
    for (wrong, says) in [
        (json!({ "slug": "Not/A slug" }), "address"),
        (json!({ "parent": about.id.to_string() }), "parent"),
        (
            json!({ "content": { "root": [{ "type": "core/unknown" }] } }),
            "core/unknown",
        ),
        (json!({ "language": "de" }), "de"),
    ] {
        let error = content.create(&ada, &new(wrong).unwrap()).await.unwrap_err();
        assert!(error.to_string().contains(says), "{error}");
    }
    assert!(new(json!({ "titel": "x" })).is_err() && new(json!({ "fields": { "content": 1 } })).is_err());
    let unknown = NewEntry {
        post_type: "nothing".into(),
        ..NewEntry::default()
    };
    assert!(content.create(&ada, &unknown).await.is_err());
    // Its own parent, or something that isn't there.
    for parent in [child.id, office.world().id()] {
        let edits = json!([{ "do": "set_parent", "parent": parent.to_string() }]);
        let moved = office.edit(&ada, &about, edits).await;
        let moved = match moved {
            Ok(moved) => content.publish(&ada, about.id, moved.entry.version).await.map(drop),
            Err(error) => Err(error),
        };
        assert!(moved.is_err());
        let now = office.get(&ada, about.id).await;
        content.discard(&ada, about.id, now.version).await.unwrap();
    }
    let count = storage.query(&Query::new(Kind::Post)).await.unwrap().records.len();
    assert_eq!(count, 2);
}

/// Someone changes an entry at any moment while a list is read. It's in the list once all the same.
pub async fn lists_miss_nothing_that_changes_while_they_are_read<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let ada = office.person("editor").await;
    let mut ids = Vec::new();
    for title in ["Oldest", "Middle", "Newest"] {
        office.world().pass(1);
        ids.push(office.post(&ada, title, &["text"]).await.id);
    }
    ids.sort();
    let first = Find {
        post_type: "post".into(),
        ..Find::default()
    };
    // From the end back to the beginning.
    let back = Find {
        before: Some(format!("0.{}", ids[0])),
        ..first.clone()
    };
    for find in [&first, &back] {
        for what in ["the first change", "another change", "publish"] {
            for times in 0.. {
                // The oldest is the one that moves the furthest.
                let id = ids[times % ids.len()];
                let title = |title: &str| [EntryEdit::Title(format!("{title} {times}"))];
                let now = office.get(&ada, id).await;
                if what == "the first change" && now.unpublished_changes {
                    content.publish(&ada, id, now.version).await.unwrap();
                } else if what != "the first change" && !now.unpublished_changes {
                    content.edit(&ada, id, now.version, &title("Draft")).await.unwrap();
                }
                let between = Meanwhile::after_queries(storage, times, async {
                    office.world().pass(1);
                    let now = office.get(&ada, id).await;
                    if what == "publish" {
                        content.publish(&ada, id, now.version).await.unwrap();
                    } else {
                        content.edit(&ada, id, now.version, &title("Changed")).await.unwrap();
                    }
                });
                let found = Content::new(&between, office.world()).list(&ada, find).await.unwrap();
                let places: Vec<_> = found.entries.iter().map(|entry| (entry.changed_at, entry.id)).collect();
                assert!(
                    places.is_sorted_by(|one, next| one > next),
                    "{what} after {times} questions"
                );
                let mut listed: Vec<Id> = found.entries.iter().map(|entry| entry.id).collect();
                listed.sort();
                assert_eq!(listed, ids, "{what} after {times} questions, {find:?}");
                if !between.has_happened() {
                    assert!(times > ids.len(), "each changed at some moment");
                    break;
                }
                office.world().pass(1);
            }
        }
    }
}

/// Back and forth give the same pages, and the filters leave out the same entries both ways.
pub async fn lists_are_read_both_ways<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let (ada, eva) = (office.person("editor").await, office.person("author").await);
    for number in 0..23 {
        // Some at the same time.
        office.world().pass(number % 2);
        let by = if number % 4 == 0 { &eva } else { &ada };
        let entry = office.post(by, &format!("Entry {number}"), &["text"]).await;
        if number % 3 == 0 {
            let live = content.publish(&ada, entry.id, entry.version).await.unwrap();
            if number % 2 == 0 {
                office.world().pass(1);
                office.edit(&ada, &live, say(&live, 0, "changed")).await.unwrap();
            }
        }
    }
    let post = Find {
        post_type: "post".into(),
        limit: Some(4),
        ..Find::default()
    };
    for (find, count) in [
        (post.clone(), 23),
        (
            Find {
                sort: Sort::Created,
                ..post.clone()
            },
            23,
        ),
        (
            Find {
                author: Some(eva.user),
                ..post.clone()
            },
            6,
        ),
        (
            Find {
                changed: true,
                ..post.clone()
            },
            4,
        ),
    ] {
        let mut pages = vec![content.list(&ada, &find).await.unwrap()];
        assert_eq!(pages[0].previous, None, "nothing is before the first");
        while let Some(next) = pages.last().unwrap().next.clone() {
            let after = Some(next);
            pages.push(content.list(&ada, &Find { after, ..find.clone() }).await.unwrap());
        }
        let total: usize = pages.iter().map(|page| page.entries.len()).sum();
        assert_eq!(total, count, "{find:?}");
        for index in (1..pages.len()).rev() {
            if pages[index].entries.is_empty() {
                continue;
            }
            let before = pages[index].previous.clone();
            assert!(before.is_some());
            let back = content.list(&ada, &Find { before, ..find.clone() }).await.unwrap();
            assert_eq!(back.entries, pages[index - 1].entries, "{find:?}");
            assert_eq!(back.previous.is_some(), index > 1, "{find:?}");
            let after = back.next;
            let on = content.list(&ada, &Find { after, ..find.clone() }).await.unwrap();
            assert_eq!(on.entries, pages[index].entries, "{find:?}");
        }
    }
    // Who changed it last is for those who may see the history.
    let all = content
        .list(
            &eva,
            &Find {
                limit: Some(100),
                ..post.clone()
            },
        )
        .await
        .unwrap();
    for entry in &all.entries {
        let mine = entry.post.author_id == Some(eva.user);
        assert_eq!(entry.changed_by.is_some(), mine);
    }
    let both = Find {
        after: all.entries.first().map(|entry| format!("1.{}", entry.id)),
        before: all.entries.first().map(|entry| format!("1.{}", entry.id)),
        ..post
    };
    assert!(matches!(content.list(&ada, &both).await, Err(Error::Invalid(_))));
}

/// Someone with two windows open is told what the one wrote over the other, and it stays in the history.
pub async fn what_someone_writes_over_is_told_and_kept<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let ada = office.person("editor").await;
    let start = office.post(&ada, "Bread", &["one", "two"]).await;
    let first = office.edit(&ada, &start, say(&start, 0, "first window")).await.unwrap();
    // The same again, as when the answer got lost: nothing is lost, and nothing is said.
    let again = office.edit(&ada, &start, say(&start, 0, "first window")).await.unwrap();
    assert_eq!((again.overwritten.len(), again.entry.version), (0, first.entry.version));
    // Another window that still has the old text.
    let second = office
        .edit(&ada, &start, say(&start, 0, "second window"))
        .await
        .unwrap();
    assert_eq!(second.overwritten.len(), 1);
    assert_eq!(second.overwritten[0].theirs["text"], "first window");
    assert_eq!(texts(&second.entry.page), ["second window", "two"]);
    let elsewhere = office.edit(&ada, &start, say(&start, 1, "zwei")).await.unwrap();
    assert_eq!((elsewhere.overwritten.len(), elsewhere.changed_by_others.len()), (0, 1));
    let items = content.history(&ada, start.id).await.unwrap();
    let kept = content
        .compare(&ada, start.id, items[2].version, items[1].version)
        .await
        .unwrap();
    assert!(kept.to_string().contains("first window"), "{kept}");
}

/// An element that was taken away and put back with other words isn't what someone saw before that, though nobody
/// changed its text.
pub async fn what_was_put_back_is_written_over_like_anything_else<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let (ada, ben) = (office.person("editor").await, office.person("editor").await);
    let start = office.post(&ada, "Bread", &["one", "two"]).await;
    let remove = json!([{ "do": "remove", "block": block(&start, 1) }]);
    let removed = office.edit(&ada, &start, remove).await.unwrap().entry;
    let words = json!({ "id": block(&start, 1), "type": "core/paragraph", "props": { "text": "deux" } });
    let back = json!([{ "do": "insert", "block": words, "at": { "end_of": null } }]);
    office.edit(&ben, &removed, back).await.unwrap();

    // An AI tool doesn't write over it.
    let tool = ai(&ada, "connection-1", Permissions::default());
    let refused = overtaken(office.edit(&tool, &start, say(&start, 1, "zwei")).await);
    assert_eq!(refused.clashes[0].theirs["text"], "deux");
    // A person does, and hears what it said and who wrote it.
    let over = office.edit(&ada, &start, say(&start, 1, "zwei")).await.unwrap();
    assert_eq!(texts(&over.entry.page), ["one", "zwei"]);
    let [clash] = over.overwritten.as_slice() else {
        panic!("{:?}", over.overwritten)
    };
    assert_eq!(clash.theirs["text"], "deux");
    assert_eq!(
        clash.by.as_ref().and_then(|by| by.id.clone()),
        Some(ben.user.to_string())
    );
}

/// Every version since is read to see what an edit writes over. So an AI tool that read the entry long ago has to
/// read it again. A person has room for much more, and is told what they write over as ever.
pub async fn an_edit_is_only_so_far_behind<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let (ada, ben) = (office.person("editor").await, office.person("editor").await);
    let tool = ai(&ada, "connection-1", Permissions::default());
    let start = office.post(&ada, "Bread", &["one", "two"]).await;
    let mut now = start.clone();
    // They take turns, so that no save takes the place of the last one.
    for index in 0..MOST_BEHIND_FOR_AI {
        let who = [&ada, &ben][index % 2];
        now = office
            .edit(who, &now, say(&now, 0, &format!("one {index}")))
            .await
            .unwrap()
            .entry;
    }
    let fits = office.edit(&tool, &start, say(&start, 1, "zwei")).await.unwrap();
    assert_eq!(fits.changed_by_others.len(), 1);

    let before = office.written().await;
    let refused = office.edit(&tool, &start, say(&start, 1, "deux")).await;
    let Err(Error::ReadAgain(says)) = refused else {
        panic!("{refused:?}")
    };
    assert!(says.contains("Read it again"), "{says}");
    assert_eq!(office.written().await, before, "nothing was written");
    let now = office.get(&tool, start.id).await;
    office.edit(&tool, &now, say(&now, 1, "deux")).await.unwrap();
    let late = office.edit(&ben, &start, say(&start, 0, "uno")).await.unwrap();
    assert_eq!(late.overwritten.len(), 1);
}

async fn at<S: Storage>(storage: &S, path: &str) -> Option<Shown> {
    let visitors = Visitors::new(storage, Elements::built_in())
        .await
        .unwrap()
        .expect("the site has a language");
    let parts: Vec<String> = path.split('/').skip(1).map(str::to_owned).collect();
    match visitors.at(&parts).await {
        Ok(At::Entry(shown)) => {
            assert_eq!(shown.address, path);
            Some(*shown)
        }
        Ok(At::Newest(_) | At::Moved(_)) | Err(Error::NotFound) => None,
        Err(error) => panic!("{error}"),
    }
}

fn version(language: &str, address: &str) -> OtherVersion {
    OtherVersion {
        language: tag(language),
        address: address.into(),
        is_hidden: false,
    }
}

/// Only the published version, and only while it is published.
pub async fn visitors_only_see_what_is_published<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let ada = office.person("editor").await;
    let visitors = Visitors::new(storage, Elements::built_in()).await.unwrap().unwrap();
    let entry = office.post(&ada, "Our bread", &["Rye & wheat."]).await;
    let front = async || visitors.newest(&tag("en"), None, 10).await.unwrap().posts.len();
    assert!(at(storage, "/post/our-bread").await.is_none(), "a draft");
    let live = content.publish(&ada, entry.id, entry.version).await.unwrap();
    let shown = at(storage, "/post/our-bread").await.unwrap();
    assert_eq!(shown.description(), "Rye & wheat.");
    assert_eq!(front().await, 1);
    for wrong in [
        "/our-bread",
        "/page/our-bread",
        "/post/Our-bread",
        "/post/our-bread/x",
        "/post",
    ] {
        assert!(at(storage, wrong).await.is_none(), "{wrong}");
    }

    let edits = json!([{ "do": "set_title", "title": "Secret" }, { "do": "set_slug", "slug": "secret" }]);
    let changed = office.edit(&ada, &live, edits).await.unwrap().entry;
    assert_eq!(at(storage, "/post/our-bread").await.unwrap().post.title, "Our bread");
    assert!(at(storage, "/post/secret").await.is_none());
    content.discard(&ada, changed.id, changed.version).await.unwrap();

    content.unpublish(&ada, entry.id).await.unwrap();
    assert!(at(storage, "/post/our-bread").await.is_none());
    for status in [PostStatus::Private, PostStatus::Future, PostStatus::Pending] {
        let other = office.entry_of(&ada, &ada, status).await;
        let path = format!("/post/{}", other.slug);
        assert!(at(storage, &path).await.is_none(), "{status}");
    }
    let now = office.get(&ada, entry.id).await;
    content.publish(&ada, entry.id, now.version).await.unwrap();
    content.trash(&ada, entry.id).await.unwrap();
    assert!(at(storage, "/post/our-bread").await.is_none());
    assert_eq!(front().await, 0);

    for number in 0..7 {
        office.world().pass(1);
        let entry = office.post(&ada, &format!("Post {number}"), &[]).await;
        content.publish(&ada, entry.id, entry.version).await.unwrap();
    }
    let (mut titles, mut after) = (Vec::new(), None);
    loop {
        let newest = visitors.newest(&tag("en"), after.as_deref(), 3).await.unwrap();
        titles.extend(newest.posts.into_iter().map(|shown| shown.post.title));
        after = newest.older;
        if after.is_none() {
            break;
        }
    }
    let expected: Vec<String> = (0..7).rev().map(|number| format!("Post {number}")).collect();
    assert_eq!(titles, expected);
    let nonsense = visitors.newest(&tag("en"), Some("x"), 3).await;
    assert_eq!(nonsense, Err(Error::NotFound));
}

/// Pages under each other, and the addresses that no page can have.
pub async fn an_address_belongs_to_one_thing<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let ada = office.person("editor").await;
    let recipe = Record::new(Kind::PostType, office.world().id())
        .with("name", Scalar::Text("recipe".into()))
        .with("labels", Scalar::Json(json!({ "plural": "Recipes" })))
        .with("settings", Scalar::Json(json!({ "hidden": true })))
        .with("source", Scalar::Text("site".into()))
        .with("schema_version", Scalar::Int(1));
    office.world().insert(storage, recipe).await;
    let make = async |title: &str, slug: &str, parent: Option<Id>| {
        office.world().pass(1);
        let new = NewEntry {
            post_type: "page".into(),
            title: title.into(),
            slug: slug.into(),
            parent,
            ..NewEntry::default()
        };
        content.create(&ada, &new).await
    };
    let put_live = async |entry: &EntryView| content.publish(&ada, entry.id, entry.version).await;
    for taken in ["api", "dashboard", "post", "page", "recipe", "en", "fonts", "media"] {
        let refused = make("x", taken, None).await;
        let free = format!("{taken}-2");
        assert_eq!(
            refused,
            Err(Error::SlugTaken {
                slug: taken.into(),
                free
            }),
            "{taken}"
        );
    }
    let page = make("Dashboard", "", None).await.unwrap();
    assert_eq!(put_live(&page).await.unwrap().slug, "dashboard-2");

    let nameless = make("About", "", None).await.unwrap();
    let child = make("History", "history", Some(nameless.id)).await.unwrap();
    assert_eq!(put_live(&child).await.unwrap_err(), Error::AboveUnpublished);
    put_live(&nameless).await.unwrap();
    put_live(&child).await.unwrap();
    let other = make("History of bread", "history", None).await.unwrap();
    put_live(&other).await.unwrap();
    assert_eq!(at(storage, "/about/history").await.unwrap().post.id, child.id);
    assert_eq!(at(storage, "/history").await.unwrap().post.id, other.id);
    // Moving one to where the other is.
    let edits = json!([{ "do": "set_parent", "parent": null }]);
    let live = office.get(&ada, child.id).await;
    let refused = office.edit(&ada, &live, edits).await.map(drop);
    assert!(matches!(refused, Err(Error::SlugTaken { .. })), "{refused:?}");
    let menu = Visitors::new(storage, Elements::built_in()).await.unwrap().unwrap();
    let menu = header(&menu, "en").await;
    let menu: Vec<_> = menu.iter().map(|(_, address)| address.as_str()).collect();
    assert_eq!(menu, ["/dashboard-2", "/about", "/history"]);
}

/// Every page of the site has the menu, also the one that says there is nothing. So it reads titles, and not what
/// is on the pages.
pub async fn a_menu_reads_no_content<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let ada = office.person("editor").await;
    office.site.speak(&["nb"]).await;
    let make = async |title: &str, parent: Option<Id>, original: Option<Id>| {
        let new = NewEntry {
            post_type: "page".into(),
            title: title.into(),
            language: original.map(|_| tag("nb")),
            translation_of: original,
            parent,
            ..NewEntry::default()
        };
        let entry = content.create(&ada, &new).await.unwrap();
        content.publish(&ada, entry.id, entry.version).await.unwrap()
    };
    let about = make("About us", None, None).await;
    let history = make("Our history", Some(about.id), None).await;
    let om = make("Om oss", None, Some(about.id)).await;
    make("Historien", Some(om.id), Some(history.id)).await;

    let counting = Meanwhile::new(storage, async {});
    let visitors = Visitors::new(&counting, Elements::built_in()).await.unwrap().unwrap();
    counting.whole_posts();
    let menu = async |language: &str| header(&visitors, language).await;
    assert_eq!(menu("en").await, [("About us".to_owned(), "/about-us".to_owned())]);
    assert_eq!(menu("nb").await, [("Om oss".to_owned(), "/nb/om-oss".to_owned())]);
    assert_eq!(
        visitors.address(&history.post).await.unwrap().as_deref(),
        Some("/about-us/our-history")
    );
    assert_eq!(
        visitors.versions(&history.post).await.unwrap(),
        [version("nb", "/nb/om-oss/historien")]
    );
    assert_eq!(counting.whole_posts(), 0);
    let nowhere = visitors.at(&["nowhere".into()]).await;
    assert_eq!((nowhere, counting.whole_posts()), (Err(Error::NotFound), 1));
}

/// Each language has its own addresses, and one that is hidden has none.
pub async fn visitors_see_each_language_apart<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let ada = office.person("editor").await;
    office.site.speak(&["nb"]).await;
    let english = office.post(&ada, "Bread", &["Good."]).await;
    content.publish(&ada, english.id, english.version).await.unwrap();
    let new = NewEntry {
        post_type: "post".into(),
        title: "Brød".into(),
        language: Some(tag("nb")),
        translation_of: Some(english.id),
        ..NewEntry::default()
    };
    let norwegian = content.create(&ada, &new).await.unwrap();
    let visitors = Visitors::new(storage, Elements::built_in()).await.unwrap().unwrap();
    assert!(visitors.versions(&english.post).await.unwrap().is_empty(), "a draft");
    content.publish(&ada, norwegian.id, norwegian.version).await.unwrap();
    let shown = at(storage, "/nb/post/brød").await.unwrap();
    assert_eq!(shown.post.language, tag("nb"));
    assert_eq!(
        visitors.versions(&shown.post).await.unwrap(),
        [version("en", "/post/bread")]
    );
    assert!(at(storage, "/post/brød").await.is_none() && at(storage, "/nb/post/bread").await.is_none());
    assert_eq!(visitors.at(&["nb".into()]).await, Ok(At::Newest(tag("nb"))));
    assert_eq!(visitors.at(&[]).await, Ok(At::Newest(tag("en"))));
    assert_eq!(visitors.front(&tag("nb")).as_deref(), Some("/nb"));

    let (language, before) = componentor_core::content::language::find(storage, &tag("nb"))
        .await
        .unwrap()
        .unwrap();
    let hidden = componentor_core::content::Language {
        visible: false,
        ..language
    };
    let hide = office
        .world()
        .changes(|builder| builder.update(&before, hidden.write_into(before.clone())).map(drop));
    apply(storage, &hide).await;
    assert!(at(storage, "/nb/post/brød").await.is_none());
    let visitors = Visitors::new(storage, Elements::built_in()).await.unwrap().unwrap();
    assert_eq!(visitors.at(&["nb".into()]).await, Err(Error::NotFound));
    assert!(visitors.versions(&english.post).await.unwrap().is_empty());
}

/// With a page chosen, each language shows its own version of it, and every link says so. Without it, visitors get the newest
/// posts again, and never an error (record 0017).
pub async fn a_page_can_be_the_front_page<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let (ada, eve) = (office.person("administrator").await, office.person("editor").await);
    office.site.speak(&["nb", "fr"]).await;
    let fronts = FrontPages::new(storage, office.world());
    let visitors = async || Visitors::new(storage, Elements::built_in()).await.unwrap().unwrap();
    let make = async |title: &str, original: Option<Id>, parent: Option<Id>| {
        office.world().pass(1);
        let new = NewEntry {
            post_type: "page".into(),
            title: title.into(),
            language: original.map(|_| tag("nb")),
            translation_of: original,
            parent,
            ..NewEntry::default()
        };
        content.create(&eve, &new).await.unwrap()
    };
    let publish = async |entry: &EntryView| {
        let now = office.get(&eve, entry.id).await;
        content.publish(&eve, entry.id, now.version).await.unwrap()
    };
    // What is at an address, and where visitors are sent from there.
    let get = async |path: &str| {
        let parts: Vec<String> = path
            .split('/')
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect();
        let visitors = visitors().await;
        match visitors.at(&parts).await.unwrap() {
            At::Newest(tag) => ("posts".to_owned(), visitors.posts(&tag).unwrap()),
            At::Entry(shown) => (shown.post.title.clone(), shown.address),
            At::Moved(address) => ("moved".to_owned(), address),
        }
    };
    let is = |what: &str, address: &str| (what.to_owned(), address.to_owned());

    let post = office.post(&eve, "Rye", &["Dark."]).await;
    publish(&post).await;
    let welcome = make("Welcome", None, None).await;
    let refused = fronts.change(&ada, 0, Some(post.id)).await;
    assert!(matches!(refused, Err(Error::Invalid(_))), "a post: {refused:?}");
    assert_eq!(
        fronts.change(&ada, 0, Some(office.world().id())).await,
        Err(Error::NotFound)
    );
    assert_eq!(visitors().await.to_offer().await.unwrap(), None, "no page is published");
    let live = publish(&welcome).await;
    let group = live.post.translation_group;
    let offered = visitors().await.to_offer().await.unwrap();
    assert_eq!(offered, Some((welcome.id, group, "Welcome".to_owned())));
    assert_eq!(get("/").await, is("posts", "/"));
    assert_eq!(get("/post").await, is("posts", "/"));
    assert_eq!(get("/welcome").await, is("Welcome", "/welcome"));

    // Whoever writes sees it, and only those who may change the settings choose.
    assert!(matches!(
        fronts.change(&eve, 0, Some(welcome.id)).await,
        Err(Error::Refused(_))
    ));
    assert_eq!(fronts.get(&eve).await.unwrap().allowed, [Action::UseFrontPage]);
    let subscriber = office.person("subscriber").await;
    assert!(matches!(fronts.get(&subscriber).await, Err(Error::Refused(_))));

    let chosen = fronts.change(&ada, 0, Some(welcome.id)).await.unwrap();
    assert_eq!((chosen.version, chosen.page.as_ref().unwrap().id), (1, welcome.id));
    let changes = storage.changes_after(Seq(0), 500).await.unwrap();
    assert_eq!(fronts.news(&eve, &changes).await.unwrap().len(), 1);
    assert!(fronts.news(&subscriber, &changes).await.unwrap().is_empty());
    let late = fronts.change(&ada, 0, None).await;
    assert!(matches!(late, Err(Error::ReadAgain(_))), "{late:?}");
    let same = fronts.change(&ada, 1, Some(welcome.id)).await.unwrap();
    assert_eq!(same.version, 1, "nothing was written");

    let team = make("Team", None, Some(welcome.id)).await;
    publish(&team).await;
    assert_eq!(get("/").await, is("Welcome", "/"));
    assert_eq!(get("/welcome").await, is("Welcome", "/"), "its own address leads there");
    assert_eq!(get("/welcome/team").await, is("Team", "/welcome/team"));
    assert_eq!(get("/post").await, is("posts", "/post"));
    assert_eq!(get("/post/rye").await, is("Rye", "/post/rye"));
    // Not translated yet.
    assert_eq!(get("/nb").await, is("posts", "/nb"));
    assert_eq!(get("/nb/post").await, is("posts", "/nb"));
    let velkommen = make("Velkommen", Some(welcome.id), None).await;
    assert_eq!(get("/nb").await, is("posts", "/nb"), "a draft");
    publish(&velkommen).await;
    assert_eq!(get("/nb").await, is("Velkommen", "/nb"));
    assert_eq!(get("/nb/velkommen").await, is("Velkommen", "/nb"));
    assert_eq!(get("/nb/post").await, is("posts", "/nb/post"));
    let now = visitors().await;
    let versions = now.versions(&live.post).await.unwrap();
    assert_eq!(versions.len(), 1);
    assert_eq!(
        (&versions[0].language, versions[0].address.as_str()),
        (&tag("nb"), "/nb")
    );
    assert_eq!(now.address(&live.post).await.unwrap().as_deref(), Some("/"));
    assert_eq!(now.own_address(&live.post).await.unwrap().as_deref(), Some("/welcome"));
    assert_eq!(header(&now, "en").await, [is("Welcome", "/")]);
    let posts = async |language: &str| {
        now.trees(&tag(language), &crate::menus::locations(), None)
            .await
            .unwrap()
            .posts
    };
    assert_eq!(posts("en").await.as_deref(), Some("/post"));
    assert_eq!((posts("nb").await, posts("fr").await), (None, None), "it has no posts");
    let view = fronts.get(&eve).await.unwrap();
    let seen: Vec<_> = view
        .languages
        .iter()
        .map(|one| {
            (
                one.address.as_str(),
                one.page.as_ref().map(|page| page.title.as_str()),
                one.posts.as_str(),
            )
        })
        .collect();
    let expected = [
        ("/", Some("Welcome"), "/post"),
        ("/fr", None, "/fr"),
        ("/nb", Some("Velkommen"), "/nb/post"),
    ];
    let mut sorted = seen.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, expected);

    // It's only a translation that goes, and then all of it.
    content.unpublish(&eve, welcome.id).await.unwrap();
    assert_eq!(get("/").await, is("posts", "/"));
    assert_eq!(get("/post").await, is("posts", "/"));
    assert_eq!(get("/nb").await, is("Velkommen", "/nb"));
    content.trash(&eve, velkommen.id).await.unwrap();
    assert_eq!(get("/nb").await, is("posts", "/nb"));
    let waits = fronts.get(&ada).await.unwrap();
    assert_eq!((waits.version, waits.page.unwrap().status.is_live()), (1, false));
    publish(&welcome).await;
    assert_eq!(get("/").await, is("Welcome", "/"), "it's chosen still");
    content.delete(&ada, velkommen.id).await.unwrap();

    // Another page, and the newest posts, which aren't the same as that nobody has chosen.
    let about = make("About", None, None).await;
    publish(&about).await;
    // Each page once, and as visitors see it if they do. One that isn't published is there too.
    make("Draft", None, None).await;
    make("Laget", Some(team.id), None).await;
    let choices = fronts.choices(&ada).await.unwrap();
    let choices: Vec<_> = choices
        .iter()
        .map(|page| (page.title.as_str(), page.status.is_live()))
        .collect();
    assert_eq!(
        choices,
        [("About", true), ("Draft", false), ("Team", true), ("Welcome", true)]
    );
    fronts.change(&ada, 1, Some(about.id)).await.unwrap();
    assert_eq!(
        (get("/").await, get("/welcome").await),
        (is("About", "/"), is("Welcome", "/welcome"))
    );
    for id in [about.id, team.id, welcome.id] {
        content.trash(&eve, id).await.unwrap();
    }
    content.delete(&ada, about.id).await.unwrap();
    let gone = fronts.get(&ada).await.unwrap();
    assert_eq!((gone.version, gone.page), (2, None));
    assert_eq!(get("/").await, is("posts", "/"));
    fronts.change(&ada, 2, None).await.unwrap();
    content.restore(&eve, welcome.id).await.unwrap();
    publish(&welcome).await;
    assert_eq!(
        visitors().await.to_offer().await.unwrap(),
        None,
        "somebody has chosen the posts"
    );
    assert_eq!(get("/").await, is("posts", "/"));
}

/// A page can be chosen before it's published. Visitors get the newest posts until it is, whoever publishes it, and nobody has to
/// give it an address (record 0017).
pub async fn a_draft_can_wait_to_be_the_front_page<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let (ada, eve) = (office.person("administrator").await, office.person("editor").await);
    let fronts = FrontPages::new(storage, office.world());
    let front = async || {
        let visitors = Visitors::new(storage, Elements::built_in()).await.unwrap().unwrap();
        match visitors.at(&[]).await.unwrap() {
            At::Newest(_) => None,
            At::Entry(shown) => Some((shown.post.title.clone(), shown.address)),
            At::Moved(address) => panic!("{address}"),
        }
    };
    let make = async |title: &str| {
        office.world().pass(1);
        let new = NewEntry {
            post_type: "page".into(),
            title: title.into(),
            ..NewEntry::default()
        };
        content.create(&eve, &new).await.unwrap()
    };
    let is = |title: &str| Some((title.to_owned(), "/".to_owned()));

    let welcome = make("Welcome").await;
    assert_eq!(welcome.post.slug, "");
    assert!(matches!(
        fronts.change(&eve, 0, Some(welcome.id)).await,
        Err(Error::Refused(_))
    ));
    let waits = fronts.change(&ada, 0, Some(welcome.id)).await.unwrap();
    assert_eq!(waits.page.unwrap().status, PostStatus::Draft);
    assert!(waits.languages.iter().all(|one| one.page.is_none()));
    assert_eq!(front().await, None);
    // Somebody who may not choose publishes it. It was chosen by somebody who may.
    let live = content.publish(&eve, welcome.id, welcome.version).await.unwrap();
    assert_eq!(front().await, is("Welcome"));
    assert_eq!(
        live.post.slug, "welcome",
        "it has a place for when another page is chosen"
    );

    // Another one that isn't published takes its place, and gives it back.
    let about = make("About").await;
    fronts.change(&ada, 1, Some(about.id)).await.unwrap();
    assert_eq!(front().await, None);
    content.trash(&eve, about.id).await.unwrap();
    fronts.change(&ada, 2, Some(welcome.id)).await.unwrap();
    assert_eq!(front().await, is("Welcome"));
    let refused = fronts.change(&ada, 3, Some(about.id)).await;
    assert!(matches!(refused, Err(Error::Invalid(_))), "in the trash: {refused:?}");
    let titles: Vec<_> = fronts.choices(&ada).await.unwrap();
    assert_eq!(titles.len(), 1);
}

/// A page that nobody gave a title is called what its first heading says, everywhere, and gets its address from that. The front page
/// needs neither: it's the site.
pub async fn a_page_without_a_title_is_called_something<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let ada = office.person("administrator").await;
    let make = async |title: &str, slug: &str, root: Json| {
        office.world().pass(1);
        let new = NewEntry {
            post_type: "page".into(),
            title: title.into(),
            slug: slug.into(),
            content: Some(json!({ "root": root })),
            ..NewEntry::default()
        };
        content.create(&ada, &new).await.unwrap()
    };
    let publish = async |page: &EntryView| content.publish(&ada, page.id, page.version).await;
    let heading = |level: u8, text: &str| json!({ "type": "core/heading", "props": { "level": level, "text": text } });

    let words = paragraph("We open at ten.");
    let spoken = json!([words, heading(2, "Our  opening hours"), heading(1, "Later")]);
    let spoken = publish(&make(" ", "", spoken).await).await.unwrap();
    assert_eq!((spoken.title.trim(), spoken.slug.as_str()), ("", "our-opening-hours"));
    let silent = make("", "", json!([words])).await;
    assert_eq!(publish(&silent).await.unwrap_err(), Error::NeedsTitle);
    let odd = make("", "", json!([heading(1, "?!")])).await;
    assert_eq!(publish(&odd).await.unwrap_err(), Error::NeedsTitle);
    publish(&make("", "find-us", json!([words])).await).await.unwrap();
    publish(&make("Bread", "", json!([heading(1, "Loaves")])).await)
        .await
        .unwrap();

    // The front page can be published without a title and a heading, and keeps an address for later.
    let fronts = FrontPages::new(storage, office.world());
    fronts.change(&ada, 0, Some(silent.id)).await.unwrap();
    let front = publish(&silent).await.unwrap();
    assert_eq!(front.slug, "home");

    let visitors = Visitors::new(storage, Elements::built_in()).await.unwrap().unwrap();
    let main = visitors.main().clone();
    let mut names = Vec::new();
    for address in ["our-opening-hours", "find-us", "bread", ""] {
        let parts: Vec<String> = address
            .split('/')
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect();
        let At::Entry(shown) = visitors.at(&parts).await.unwrap() else {
            panic!("{address}");
        };
        names.push((
            visitors.name(&shown).map(str::to_owned),
            shown.has_own_title,
            shown.says_title(),
        ));
    }
    let name = |name: &str| Some(name.to_owned());
    assert_eq!(
        names,
        [
            (name("Our opening hours"), false, true),
            (None, false, false),
            (name("Bread"), true, true),
            (None, false, false)
        ]
    );
    // The menu that is there by itself, and the list for AI tools. What has no other name has the end of its address, and the
    // front page is called what it is in each language.
    let trees = visitors.trees(&main, &["header"].into(), None).await.unwrap();
    let (menus, _) = visitors.menus(&main, trees, &Viewer::Visitor).await.unwrap();
    let mut in_menu: Vec<_> = menus["header"].iter().map(|link| link.name.clone()).collect();
    in_menu.sort();
    assert_eq!(
        in_menu,
        [None, name("Bread"), name("Our opening hours"), name("find-us")]
    );
    let listed = visitors.listing(&main).await.unwrap().pages;
    let mut listed: Vec<_> = listed.into_iter().map(|one| (one.address, one.title)).collect();
    listed.sort();
    let listed: Vec<_> = listed
        .iter()
        .map(|(address, title)| (address.as_str(), title.as_str()))
        .collect();
    assert_eq!(
        listed,
        [
            ("/", ""),
            ("/bread", "Bread"),
            ("/find-us", "find-us"),
            ("/our-opening-hours", "Our opening hours")
        ]
    );

    // The next one gets an address of its own, and what was in front has its own again.
    let next = make("", "", json!([words])).await;
    fronts.change(&ada, 1, Some(next.id)).await.unwrap();
    assert_eq!(publish(&next).await.unwrap().slug, "home-2");
}

/// A content type is made with its fields, and the built-in roles can work with it at once. Only someone who may
/// change the site's settings can make one, or a tool that such a person has let.
pub async fn a_content_type_is_made_with_its_fields<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let (boss, author) = (office.person("administrator").await, office.person("author").await);
    let recipe = json!({
        "name": "recipe", "label": "Recipes",
        "fields": [{ "name": "minutes", "label": "Minutes", "type": "number", "min": 1, "whole": true }],
    });
    let new = NewType::from_json(&recipe).unwrap();
    let no_types = Permissions {
        types: false,
        ..EVERYTHING
    };
    let written = office.written().await;
    for caller in [
        author.clone(),
        ai(&author, "all", EVERYTHING),
        ai(&boss, "most", no_types),
    ] {
        assert!(matches!(
            content.create_type(&caller, &new).await,
            Err(Error::Refused(_))
        ));
        assert!(!content.site(&caller).await.unwrap().may_create_types);
    }
    assert_eq!(office.written().await, written);

    let tool = ai(&boss, "all", EVERYTHING);
    assert!(content.site(&tool).await.unwrap().may_create_types);
    let made = content.create_type(&tool, &new).await.unwrap();
    assert!(made.may_create);
    assert_eq!(made.fields[0].name, "minutes");
    let site = content.site(&author).await.unwrap();
    let names: Vec<_> = site.types.iter().map(|view| view.ty.name.as_str()).collect();
    assert_eq!(names, ["post", "page", "recipe"]);
    assert_eq!(site.types[2], made, "an author may write recipes too");
    assert!(site.may_publish && site.may_trash && !site.may_create_types);
    let entry = |minutes: i64| NewEntry {
        post_type: "recipe".into(),
        title: "Bread".into(),
        fields: json!({ "minutes": minutes }).as_object().unwrap().clone(),
        ..NewEntry::default()
    };
    content.create(&author, &entry(40)).await.unwrap();
    assert!(matches!(
        content.create(&author, &entry(0)).await,
        Err(Error::Fields(_))
    ));

    // A tool that may not read learns nothing about the site.
    let blind = Permissions {
        read: false,
        ..EVERYTHING
    };
    assert!(matches!(
        content.site(&ai(&boss, "blind", blind)).await,
        Err(Error::Refused(_))
    ));
}

/// The names of roles' rights are made from the names of types. So a type can't have a name that would turn into
/// a right to something else, or an address that is taken.
pub async fn a_content_type_takes_no_name_that_means_something<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let boss = office.person("administrator").await;
    let about = NewEntry {
        post_type: "page".into(),
        title: "About".into(),
        slug: "about".into(),
        ..NewEntry::default()
    };
    content.create(&boss, &about).await.unwrap();
    let named = |name: &str| NewType {
        name: name.into(),
        label: "Things".into(),
        ..NewType::default()
    };
    let before = roles::list(storage).await.unwrap();
    for name in [
        "post",
        "page",
        "others_post",
        "published_page",
        "private_post",
        "user",
        "dashboard",
        "api",
        "mcp",
        "oauth",
        "about",
        "",
        "Recipe",
        "a b",
        "../x",
        "recipe-",
        "a_name_that_is_too_long",
    ] {
        let refused = content.create_type(&boss, &named(name)).await;
        assert!(matches!(refused, Err(Error::Invalid(_))), "{name}: {refused:?}");
    }
    assert_eq!(roles::list(storage).await.unwrap(), before, "nobody may do more");
    content.create_type(&boss, &named("recipe")).await.unwrap();
    // Neither twice, nor one whose rights would be those of the first.
    for name in ["recipe", "others_recipe"] {
        assert!(content.create_type(&boss, &named(name)).await.is_err(), "{name}");
    }
    // And the other way around.
    content.create_type(&boss, &named("others_thing")).await.unwrap();
    assert!(content.create_type(&boss, &named("thing")).await.is_err());
}

/// Name and address of what is in the header.
async fn header<S: Storage>(visitors: &Visitors<'_, S>, language: &str) -> Vec<(String, String)> {
    let links = crate::menus::seen(visitors, language, None, &Viewer::Visitor)
        .await
        .remove("header");
    let links = links.unwrap_or_default().into_iter();
    links
        .map(|link| (link.name.unwrap_or_default(), link.to.unwrap().address))
        .collect()
}
