//! The cases about what AI tools do with content in ways of their own (record 0006): taking back what they made, and
//! finding and reading before they change something.

use componentor_core::access::{Action, Caller, Permissions, Through};
use componentor_core::content::PostStatus;
use componentor_core::operations::{Content, EntryView, Find, FoundEntry, NewEntry};
use componentor_core::ports::Storage;
use componentor_core::schema::Location;
use componentor_core::{Error, Id, Result};
use serde_json::{Value as Json, json};

use crate::operations::{EVERYTHING, Meanwhile, Office, ai, block, say, texts};

/// Everything but the trash.
const NO_TRASH: Permissions = Permissions {
    trash: false,
    ..EVERYTHING
};

fn title(title: &str) -> Json {
    json!([{ "do": "set_title", "title": title }])
}

impl<S: Storage> Office<'_, S> {
    async fn making(&self, by: &Caller, id: Id) -> Id {
        let history = self.content().history(by, id).await.expect("it has a history");
        history.last().expect("it was made").change
    }

    async fn page(&self, by: &Caller, title: &str, parent: Option<Id>) -> EntryView {
        let new = NewEntry {
            post_type: "page".into(),
            title: title.into(),
            parent,
            ..NewEntry::default()
        };
        self.content().create(by, &new).await.expect("the page is valid")
    }
}

#[track_caller]
fn refused<T: std::fmt::Debug>(result: Result<T>, because: &str) {
    let Err(Error::Refused(refusal)) = result else {
        panic!("it should be refused: {result:?}");
    };
    assert_eq!(refusal.action, Action::Trash);
    assert!(refusal.reason.contains(because), "{refusal}");
    assert!(!refusal.allowed.contains(&Action::Trash), "{refusal}");
}

/// A tool that may write takes back a draft that only it has worked on, with what is under it, although it may not move
/// anything to the trash.
pub async fn a_tool_takes_back_its_own_draft_without_the_trash<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let (content, ada) = (office.content(), office.person("editor").await);
    let tool = ai(&ada, "connection-1", Permissions::default());

    let one = office.post(&tool, "One", &["a"]).await;
    let made = office.making(&ada, one.id).await;
    refused(content.trash(&tool, one.id).await, "wasn't given permission");
    let undone = content.undo(&tool, one.id, made).await.unwrap();
    assert_eq!(undone.post.status, PostStatus::Trash);
    // Nothing more comes with it: it can't be brought back, and once more changes nothing.
    let thrown = content.history(&ada, one.id).await.unwrap()[0].change;
    let back = content.undo(&tool, one.id, thrown).await;
    assert!(
        matches!(&back, Err(Error::Refused(why)) if why.action == Action::Restore),
        "{back:?}"
    );
    let before = office.written().await;
    content.undo(&tool, one.id, made).await.unwrap();
    assert_eq!(office.written().await, before);

    // A whole sitting: what it changed for someone, a new page that it changed again, and one under that.
    let hers = office.post(&ada, "Hers", &["before"]).await;
    let edited = office.edit(&tool, &hers, say(&hers, 0, "after")).await.unwrap().entry;
    let parent = office.page(&tool, "Parent", None).await;
    office.edit(&tool, &parent, title("Parent, again")).await.unwrap();
    let child = office.page(&tool, "Child", Some(parent.id)).await;
    let moved = office.page(&tool, "Moved", None).await;
    let under = json!([{ "do": "set_parent", "parent": parent.id.to_string() }]);
    office.edit(&tool, &moved, under).await.unwrap();
    let change = content.history(&ada, hers.id).await.unwrap()[0].change;
    let undone = content.undo_session(&tool, change).await.unwrap();
    assert_eq!(undone.entries.len(), 4);
    for id in [parent.id, child.id, moved.id] {
        assert_eq!(office.get(&ada, id).await.post.status, PostStatus::Trash);
    }
    let now = office.get(&ada, hers.id).await;
    assert_eq!(texts(&now.page), ["before"]);
    assert_eq!(now.post.status, PostStatus::Draft);
    assert_ne!(now.version, edited.version);
}

/// It's no way to throw away what anyone else has had anything to do with.
pub async fn a_tool_takes_back_nothing_that_others_had_to_do_with<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    office.let_ai_publish().await;
    let (content, ada, ben) = (
        office.content(),
        office.person("editor").await,
        office.person("editor").await,
    );
    let tool = ai(&ada, "connection-1", NO_TRASH);
    let other = ai(&ada, "connection-2", NO_TRASH);
    let both = async |id: Id, because: &str| {
        let made = office.making(&ada, id).await;
        refused(content.undo(&tool, id, made).await, because);
        refused(content.undo_session(&tool, made).await, because);
        assert_ne!(office.get(&ada, id).await.post.status, PostStatus::Trash);
        // So that what is tried next is a sitting of its own.
        office.world().pass(60 * crate::operations::MINUTE);
    };
    let last = async |id: Id| content.history(&ada, id).await.unwrap()[0].change;

    // Published once, by the tool itself, also when nobody sees it any more.
    let live = office.post(&tool, "Live", &["a"]).await;
    let shown = content.publish(&tool, live.id, live.version).await.unwrap();
    let made = office.making(&ada, live.id).await;
    let single = content.undo(&tool, live.id, made).await;
    assert!(matches!(single, Err(Error::Overtaken(_))), "{single:?}");
    refused(content.undo_session(&tool, made).await, "wasn't given permission");
    assert_eq!(office.get(&ada, live.id).await.post.status, shown.post.status);
    content.unpublish(&tool, live.id).await.unwrap();
    office.world().pass(60 * crate::operations::MINUTE);
    let made = office.making(&ada, live.id).await;
    refused(content.undo_session(&tool, made).await, "published");
    let hidden = office.post(&tool, "Hidden", &["a"]).await;
    content.publish(&tool, hidden.id, hidden.version).await.unwrap();
    let publishing = last(hidden.id).await;
    content.undo(&tool, hidden.id, publishing).await.unwrap();
    both(hidden.id, "published").await;

    // Made by another connection of the same person, or by that person in the dashboard or with a program.
    let program = Caller {
        through: Through::Program("importer".into()),
        ..ada.clone()
    };
    for by in [&other, &ada, &program] {
        let entry = office.post(by, "Someone's", &["a"]).await;
        let made = office.making(&ada, entry.id).await;
        for undone in [
            content.undo(&tool, entry.id, made).await.map(drop),
            content.undo_session(&tool, made).await.map(drop),
        ] {
            let Err(Error::Refused(refusal)) = undone else {
                panic!("{undone:?}");
            };
            assert!(refusal.reason.contains("only undo what it did itself"), "{refusal}");
        }
        // What the tool did to it is another matter, and that it did something doesn't make it the tool's.
        let edited = office.edit(&tool, &entry, say(&entry, 0, "by the tool")).await.unwrap();
        let change = last(edited.entry.id).await;
        content.undo(&tool, entry.id, change).await.unwrap();
        assert_eq!(office.get(&ada, entry.id).await.post.status, PostStatus::Draft);
    }

    // Someone changed it since, also when it says the same again.
    for by in [&ada, &ben, &other] {
        let entry = office.post(&tool, "Changed", &["a"]).await;
        let edited = office.edit(by, &entry, say(&entry, 0, "b")).await.unwrap().entry;
        let made = office.making(&ada, entry.id).await;
        let theirs = content.undo(&tool, entry.id, made).await;
        assert!(matches!(theirs, Err(Error::Overtaken(_))), "{theirs:?}");
        office.edit(by, &edited, say(&entry, 0, "a")).await.unwrap();
        both(entry.id, "someone else has worked on it").await;
    }

    // Restored from the trash, by a person or by the tool when it still could.
    let restored = office.post(&tool, "Restored", &["a"]).await;
    content.trash(&ada, restored.id).await.unwrap();
    content.restore(&ada, restored.id).await.unwrap();
    both(restored.id, "someone else has worked on it").await;
    let all = ai(&ada, "connection-1", EVERYTHING);
    let restored = office.post(&tool, "Restored again", &["a"]).await;
    content.trash(&all, restored.id).await.unwrap();
    content.restore(&all, restored.id).await.unwrap();
    both(restored.id, "in the trash").await;
    let restoring = last(restored.id).await;
    refused(
        content.undo(&tool, restored.id, restoring).await,
        "wasn't given permission",
    );

    // A person kept it, or has something under it or that leads to it.
    let kept = office.post(&tool, "Kept", &["a"]).await;
    content.keep(&ada, kept.id, kept.version, None).await.unwrap();
    both(kept.id, "someone has kept it").await;
    let parent = office.page(&tool, "Parent", None).await;
    office.page(&ben, "Child", Some(parent.id)).await;
    both(parent.id, "someone else uses it").await;
    let field = json!([{ "name": "related", "type": "relation", "to": "posts" }]);
    office
        .site
        .define("links", Location::PostType("post".into()), field)
        .await;
    let target = office.post(&tool, "Target", &["a"]).await;
    let from = office.post(&ben, "From", &["a"]).await;
    let leads = json!([{ "do": "set_field", "field": "related", "value": target.id.to_string() }]);
    office.edit(&ben, &from, leads).await.unwrap();
    both(target.id, "someone else uses it").await;

    // Only what the connection and the person may do now.
    let entry = office.post(&tool, "Now", &["a"]).await;
    let made = office.making(&ada, entry.id).await;
    let reads = ai(
        &ada,
        "connection-1",
        Permissions {
            write: false,
            ..NO_TRASH
        },
    );
    refused(content.undo(&reads, entry.id, made).await, "permission to write");

    // Someone begins to work on it, uses it or keeps it right before the undo is written.
    for what in 0..3 {
        let entry = office.page(&tool, "Meanwhile", None).await;
        let made = office.making(&ada, entry.id).await;
        let between = Meanwhile::new(storage, async {
            match what {
                0 => drop(office.edit(&ben, &entry, title("Ben's")).await.unwrap()),
                1 => drop(office.page(&ben, "Child", Some(entry.id)).await),
                _ => drop(content.keep(&ben, entry.id, entry.version, None).await.unwrap()),
            }
        });
        let raced = Content::new(&between, office.world());
        let undone = raced.undo(&tool, entry.id, made).await;
        assert!(
            matches!(undone, Err(Error::Refused(_) | Error::Overtaken(_))),
            "{what}: {undone:?}"
        );
        assert_eq!(office.get(&ada, entry.id).await.post.status, PostStatus::Draft);
    }
}

impl<S: Storage> Office<'_, S> {
    /// Every post that a search in the texts finds, a few at a time.
    async fn search(&self, by: &Caller, text: &str) -> Vec<FoundEntry> {
        let mut find = Find {
            post_type: "post".into(),
            search: Some(text.into()),
            in_texts: true,
            limit: Some(3),
            ..Find::default()
        };
        let mut found = Vec::new();
        loop {
            let page = self.content().list(by, &find).await.expect("the search is fine");
            assert!(page.entries.len() <= 3);
            found.extend(page.entries);
            match page.next {
                Some(next) => find.after = Some(next),
                None => return found,
            }
        }
    }

    async fn titles(&self, by: &Caller, text: &str) -> Vec<String> {
        let mut titles: Vec<_> = self
            .search(by, text)
            .await
            .into_iter()
            .map(|entry| entry.title)
            .collect();
        titles.sort();
        titles
    }
}

/// The same on every database, whatever the letters.
pub async fn a_search_finds_words_on_the_pages<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let ada = office.person("editor").await;
    let long = format!(
        "{}we close at 14 on Saturdays{}",
        "before ".repeat(20),
        " after".repeat(20)
    );
    let hours = office.post(&ada, "Hours", &["Welcome", &long]).await;
    office
        .post(&ada, "Letters", &["Ærlig BLÅBÆR og rømme", "ΟΔΟΣ", "İstanbul"])
        .await;
    office
        .post(
            &ada,
            "Signs",
            &["100% rye_bread", r"C:\bread", r#"She said "hello" to us"#],
        )
        .await;
    office.post(&ada, "Plain", &["1000 rye bread", "C: bread"]).await;
    let many: Vec<&str> = std::iter::repeat_n("many loaves", 7).collect();
    office.post(&ada, "Many loaves", &many).await;

    for (search, titles) in [
        ("14 ON saturdays", &["Hours"][..]),
        ("æRLIG blåbær OG RØMME", &["Letters"]),
        ("å", &["Letters"]),
        ("οδος", &["Letters"]),
        ("İstan", &["Letters"]),
        ("%", &["Signs"]),
        ("0% r", &["Signs"]),
        ("_", &["Signs"]),
        ("rye_b", &["Signs"]),
        (r"\", &["Signs"]),
        (r":\b", &["Signs"]),
        (r#"said "hello""#, &["Signs"]),
        ("rye", &["Plain", "Signs"]),
        ("hours", &["Hours"]),
        // The names in what is stored aren't words on a page.
        ("core/paragraph", &[]),
        ("props", &[]),
        ("'", &[]),
        ("%rye%", &[]),
        ("saturdays 14", &[]),
        (&hours.page.root()[0].id().as_str()[..8], &[]),
    ] {
        assert_eq!(office.titles(&ada, search).await, titles, "{search}");
    }

    let found = &office.search(&ada, "14 on saturdays").await[0];
    let found_in = found.found_in.as_ref().unwrap();
    assert_eq!((found_in.places.len(), found_in.count), (1, 1));
    let place = &found_in.places[0];
    assert_eq!(place.block.as_ref().unwrap().as_str(), block(&hours, 1));
    assert!(place.text.contains("close at 14 on Saturdays after"), "{}", place.text);
    assert!(
        place.text.starts_with('…') && place.text.ends_with('…'),
        "{}",
        place.text
    );
    assert!(place.text.chars().count() < 100, "{}", place.text);
    let json = found.to_json();
    assert_eq!(json["found_in"][0]["block"], block(&hours, 1).as_str());
    assert_eq!(json["places"], 1);

    let found = office.search(&ada, "MANY").await.remove(0).found_in.unwrap();
    assert_eq!((found.places.len(), found.count), (5, 8), "with the title");
    assert_eq!((found.places[0].part, found.places[0].block), ("title", None));

    // A search in titles is as it was.
    let find = Find {
        post_type: "post".into(),
        search: Some("saturdays".into()),
        ..Find::default()
    };
    assert_eq!(office.content().list(&ada, &find).await.unwrap().entries, []);
    let too_long = Find {
        search: Some("x".repeat(201)),
        in_texts: true,
        ..find
    };
    let refused = office.content().list(&ada, &too_long).await;
    assert!(matches!(refused, Err(Error::Invalid(_))), "{refused:?}");
}

/// Whoever may see the draft finds what it says. Everyone else finds what is live, and isn't told more.
pub async fn a_search_finds_only_what_may_be_read<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let (ada, eva) = (office.person("editor").await, office.person("author").await);
    let reader = office.person("subscriber").await;
    let tool = ai(&eva, "connection-1", Permissions::default());
    let all = ai(&ada, "connection-2", Permissions::default());

    let hours = office.post(&ada, "Hours", &["open until sixteen"]).await;
    let live = content.publish(&ada, hours.id, hours.version).await.unwrap();
    office
        .edit(&ada, &live, say(&live, 0, "open until fourteen"))
        .await
        .unwrap();
    office.post(&ada, "Hidden", &["a secret plan"]).await;
    let thrown = office.post(&ada, "Thrown away", &["a secret plan"]).await;
    content.trash(&ada, thrown.id).await.unwrap();

    for sees_drafts in [&ada, &all] {
        assert_eq!(office.titles(sees_drafts, "fourteen").await, ["Hours"]);
        assert_eq!(office.titles(sees_drafts, "sixteen").await, [""; 0]);
        assert_eq!(office.titles(sees_drafts, "secret plan").await, ["Hidden"]);
    }
    for sees_only_live in [&eva, &tool, &reader] {
        assert_eq!(office.titles(sees_only_live, "fourteen").await, [""; 0]);
        assert_eq!(office.titles(sees_only_live, "secret plan").await, [""; 0]);
        let found = office.search(sees_only_live, "sixteen").await;
        assert_eq!(found.len(), 1);
        assert!(!found[0].unpublished_changes);
        assert_eq!(found[0].found_in.as_ref().unwrap().places[0].text, "open until sixteen");
    }
    let blind = ai(
        &ada,
        "connection-3",
        Permissions {
            read: false,
            ..EVERYTHING
        },
    );
    let find = Find {
        post_type: "post".into(),
        search: Some("secret".into()),
        in_texts: true,
        ..Find::default()
    };
    assert!(matches!(content.list(&blind, &find).await, Err(Error::Refused(_))));
}

/// Also when the database can't leave out the entries that don't have it, as with a word that is in every page as it's
/// stored.
pub async fn a_search_takes_few_queries<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let ada = office.person("editor").await;
    for number in 0..120 {
        let entry = office.post(&ada, &format!("Entry {number}"), &["one"]).await;
        if number % 4 == 0 {
            office.edit(&ada, &entry, say(&entry, 0, "two")).await.unwrap();
        }
    }
    let counted = Meanwhile::new(storage, async {});
    let find = Find {
        post_type: "post".into(),
        search: Some("paragraph".into()),
        in_texts: true,
        ..Find::default()
    };
    let content = Content::new(&counted, office.world());
    counted.queries();
    let found = content.list(&ada, &find).await.unwrap();
    assert_eq!((found.entries.len(), found.next), (0, None));
    let queries = counted.queries();
    assert!((5..=20).contains(&queries), "{queries} queries");
}

/// What is live, for someone who may see the draft too, and what one change did.
pub async fn what_visitors_see_is_read_beside_the_draft<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let (ada, reader) = (office.person("editor").await, office.person("subscriber").await);
    let tool = ai(&ada, "connection-1", Permissions::default());
    let entry = office.post(&ada, "Hours", &["until 16", "closed on Sundays"]).await;
    let nothing = content.live(&tool, entry.id).await;
    assert!(
        matches!(&nothing, Err(Error::Invalid(says)) if says.contains("`draft`")),
        "{nothing:?}"
    );
    assert_eq!(content.live(&reader, entry.id).await, Err(Error::NotFound));

    let live = content.publish(&ada, entry.id, entry.version).await.unwrap();
    let draft = office.edit(&ada, &live, say(&live, 0, "until 14")).await.unwrap().entry;
    let seen = content.live(&tool, entry.id).await.unwrap();
    assert_eq!(texts(&seen.page), ["until 16", "closed on Sundays"]);
    assert!(!seen.working_copy && seen.unpublished_changes);
    assert_eq!(seen.version, live.version);
    assert_eq!(texts(&office.get(&tool, entry.id).await.page)[0], "until 14");
    assert!(!content.live(&reader, entry.id).await.unwrap().unpublished_changes);
    // Someone who starts from there writes over nothing in the draft without knowing it.
    let over = office.edit(&tool, &seen, say(&seen, 0, "until 15")).await;
    let Err(Error::Overtaken(overtaken)) = over else {
        panic!("{over:?}");
    };
    assert!(overtaken.to_string().contains(" 1 part differs. "), "{overtaken}");
    assert_eq!(office.get(&ada, entry.id).await.version, draft.version);

    let history = content.history(&tool, entry.id).await.unwrap();
    let (item, differs) = content.one_change(&tool, entry.id, history[0].change).await.unwrap();
    assert_eq!(item, history[0]);
    let differs = differs.unwrap();
    let blocks = differs["blocks"].as_array().unwrap();
    assert_eq!((blocks.len(), &blocks[0]["block"]), (1, &json!(block(&live, 0))));
    assert!(blocks[0].to_string().contains("14"), "{differs}");
    let (_, published) = content.one_change(&tool, entry.id, history[1].change).await.unwrap();
    assert_eq!(
        published.unwrap()["status"],
        json!({ "was": "draft", "now": "publish" })
    );
    let making = history.last().unwrap().change;
    assert_eq!(content.one_change(&tool, entry.id, making).await.unwrap().1, None);
    let never = content.one_change(&tool, entry.id, entry.id).await;
    assert!(matches!(never, Err(Error::Invalid(_))), "{never:?}");
    assert!(content.one_change(&reader, entry.id, making).await.is_err());
}
