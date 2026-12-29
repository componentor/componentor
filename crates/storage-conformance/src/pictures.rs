//! The cases about pictures in entries (record 0009, build step 3): which entries use a picture, who may use one, and
//! what becomes of a page when its picture is thrown away, replaced or deleted, also at the same moment.

use componentor_core::access::{Action, Caller, Permissions};
use componentor_core::content::relation;
use componentor_core::operations::library::Incoming;
use componentor_core::operations::{Content, EditedEntry, EntryEdit, EntryView, Library, NewEntry, NewType};
use componentor_core::page::Elements;
use componentor_core::ports::{ChangeQuery, Storage};
use componentor_core::visitors::{At, Shown, Visitors};
use componentor_core::{Error, Id, Kind, Result};
use serde_json::{Value as Json, json};

use crate::library::{Rooms, is_refused};
use crate::operations::{EVERYTHING, Meanwhile, ai, block, say, texts};

fn put(picture: Id) -> Json {
    let block = json!({ "type": "core/picture", "props": { "picture": picture.to_string() } });
    json!([{ "do": "insert", "block": block, "at": { "end_of": null } }])
}

fn set(entry: &EntryView, index: usize, settings: &Json) -> Json {
    json!([{ "do": "set", "block": block(entry, index), "settings": settings }])
}

/// The pictures that an entry, or its working copy, points at in the index.
async fn index<S: Storage>(storage: &S, kind: Kind, id: Id) -> Vec<(String, Id)> {
    let found = relation::pointing_from(storage, kind, id)
        .await
        .expect("the index loads");
    let mut found: Vec<_> = found
        .into_iter()
        .filter(|relation| relation.to_kind == Kind::Media)
        .map(|relation| (relation.field, relation.position, relation.to_id))
        .collect();
    found.sort_unstable();
    found.into_iter().map(|(field, _, id)| (field, id)).collect()
}

async fn visit<S: Storage>(storage: &S, path: &[&str]) -> Shown {
    let visitors = Visitors::new(storage, Elements::built_in())
        .await
        .unwrap()
        .expect("the site has a language");
    let parts: Vec<String> = path.iter().map(|part| (*part).to_owned()).collect();
    match visitors.at(&parts).await.expect("something is there") {
        At::Entry(shown) => *shown,
        At::Newest(_) => panic!("it's the front page"),
    }
}

/// Edit through a storage where something else happens right before the write.
async fn edit_on<S: Storage>(
    storage: &S,
    rooms: &Rooms<'_, impl Storage>,
    by: &Caller,
    from: &EntryView,
    edits: &Json,
) -> Result<EditedEntry> {
    let edits = EntryEdit::list_from_json(edits)?;
    let content = Content::new(storage, rooms.world());
    content.edit(by, from.id, from.version, &edits).await
}

/// Decision 25: the index says it for the working copy and for what visitors see, each for itself, in the same change as
/// the page.
pub async fn an_entry_says_which_pictures_it_uses<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let (library, content, ada) = (rooms.library(), rooms.office.content(), rooms.person("editor").await);
    let one = rooms.upload(&ada, "1.jpg", 1).await.picture.id;
    let two = rooms.upload(&ada, "2.jpg", 2).await.picture.id;
    let on_page = |id: Id| ("content".to_owned(), id);
    let used = async |id: Id| library.get(&ada, id).await.unwrap().used_in.entries.len();

    let post = rooms.office.post(&ada, "Bread", &["Fresh"]).await;
    let mut entry = rooms.office.edit(&ada, &post, put(one)).await.unwrap().entry;
    assert_eq!(index(storage, Kind::Draft, post.id).await, [on_page(one)]);
    assert_eq!(index(storage, Kind::Post, post.id).await, []);
    assert_eq!(used(one).await, 1);
    // Two of the same count once, and they are in the order of the page.
    entry = rooms.office.edit(&ada, &entry, put(two)).await.unwrap().entry;
    entry = rooms.office.edit(&ada, &entry, put(one)).await.unwrap().entry;
    assert_eq!(index(storage, Kind::Draft, post.id).await, [on_page(one), on_page(two)]);

    entry = content.publish(&ada, post.id, entry.version).await.unwrap();
    assert_eq!(index(storage, Kind::Post, post.id).await, [on_page(one), on_page(two)]);
    assert_eq!(
        index(storage, Kind::Draft, post.id).await,
        [],
        "the working copy is gone"
    );

    // Taken off the page, but visitors still see it.
    let removed = json!([{ "do": "remove", "block": block(&entry, 2) }]);
    entry = rooms.office.edit(&ada, &entry, removed).await.unwrap().entry;
    assert_eq!(index(storage, Kind::Draft, post.id).await, [on_page(one)]);
    assert_eq!(used(two).await, 1);
    let told = library.used_in(&ada, &[two]).await.unwrap().entries;
    assert_eq!((told[0].title.as_str(), told[0].is_changed), ("Bread", true));
    entry = content.publish(&ada, post.id, entry.version).await.unwrap();
    assert_eq!(used(two).await, 0);

    // A working copy that is thrown away takes its own along.
    entry = rooms.office.edit(&ada, &entry, put(two)).await.unwrap().entry;
    assert_eq!(used(two).await, 1);
    content.discard(&ada, post.id, entry.version).await.unwrap();
    assert_eq!((used(one).await, used(two).await), (1, 0));
    assert_eq!(index(storage, Kind::Draft, post.id).await, []);

    // So does an entry that is deleted.
    let entry = rooms.office.get(&ada, post.id).await;
    rooms.office.edit(&ada, &entry, put(two)).await.unwrap();
    content.trash(&ada, post.id).await.unwrap();
    assert_eq!((used(one).await, used(two).await), (1, 1), "it can come back");
    content.delete(&ada, post.id).await.unwrap();
    assert_eq!((used(one).await, used(two).await), (0, 0));
    for kind in [Kind::Post, Kind::Draft] {
        assert_eq!(index(storage, kind, post.id).await, []);
    }
}

/// Decisions 9 and 21: contributors use pictures, and so do their AI tools, if those may read. A tool that may only write
/// can't put one in, and that says nothing about the rest of the page.
pub async fn whoever_puts_a_picture_in_may_use_pictures<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let content = rooms.office.content();
    let (ada, cleo) = (rooms.person("editor").await, rooms.person("contributor").await);
    let id = rooms.upload(&ada, "1.jpg", 1).await.picture.id;
    let other = rooms.upload(&ada, "2.jpg", 2).await.picture.id;
    let hers = rooms.office.post(&cleo, "Bread", &["Fresh"]).await;
    let hers = rooms.office.edit(&cleo, &hers, put(id)).await.unwrap().entry;

    let main = json!([{ "do": "set_field", "field": "main_picture", "value": other.to_string() }]);
    let new = NewEntry {
        post_type: "post".into(),
        content: Some(json!({ "root": [put(other)[0]["block"]] })),
        ..NewEntry::default()
    };
    let blind = Permissions {
        read: false,
        ..EVERYTHING
    };
    let blind = ai(&cleo, "connection-1", blind);
    is_refused(content.create(&blind, &new).await, Action::UsePicture);

    // Everything a tool does with it is marked, and can be taken back.
    let tool = ai(&cleo, "connection-2", Permissions::default());
    let entry = rooms.office.edit(&tool, &hers, put(other)).await.unwrap().entry;
    let entry = rooms.office.edit(&tool, &entry, main).await.unwrap().entry;
    assert_eq!(entry.fields["main_picture"], json!({ "picture": other.to_string() }));
    let said = json!({ "description": "A loaf", "caption": "Ours", "width": "wide" });
    let entry = rooms
        .office
        .edit(&tool, &entry, set(&entry, 2, &said))
        .await
        .unwrap()
        .entry;
    let marks = content.marks(&cleo, hers.id).await.unwrap().marks;
    assert_eq!(marks.len(), 2, "the picture on the page, and the main one: {marks:?}");
    let history = content.history(&cleo, hers.id).await.unwrap();
    assert_eq!(history[0].by.tool.as_deref(), Some("Claude"));
    let undone = content.undo_session(&tool, history[0].change).await.unwrap();
    assert_eq!(undone.entries[0].page, hers.page);
    assert_eq!(undone.entries[0].fields.len(), 0);
    assert_eq!(entry.page.root().len(), 3);
    let made = content.create(&tool, &new).await.unwrap();
    assert_eq!(made.page.pictures().count(), 1);
}

/// A picture that never was is refused. One that was deleted since doesn't stand in the way of anything.
pub async fn no_entry_points_at_a_picture_that_does_not_exist<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    rooms.office.site.speak(&["nb"]).await;
    let (library, content, ada) = (rooms.library(), rooms.office.content(), rooms.person("editor").await);
    let post = rooms.office.post(&ada, "Bread", &["Fresh"]).await;
    let never = rooms.world().id();
    let main = |id: Id| json!([{ "do": "set_field", "field": "main_picture", "value": { "picture": id.to_string() } }]);
    for edits in [put(never), main(never), put(post.id)] {
        let result = rooms.office.edit(&ada, &post, edits).await;
        let Err(Error::Fields(problems)) = result else {
            panic!("it should be refused: {result:?}");
        };
        assert!(problems[0].message.contains("which doesn't exist"), "{}", problems[0]);
    }
    assert_eq!(rooms.office.get(&ada, post.id).await, post);

    // One in the trash can be used: its place is empty until it's restored.
    let id = rooms.upload(&ada, "1.jpg", 1).await.picture.id;
    library.trash(&ada, id).await.unwrap();
    let entry = rooms.office.edit(&ada, &post, put(id)).await.unwrap().entry;
    let entry = rooms.office.edit(&ada, &entry, main(id)).await.unwrap().entry;
    assert_eq!(entry.to_json()["pictures"][0]["state"], "trash");
    library.delete(&ada, id).await.unwrap();
    let entry = rooms.office.get(&ada, entry.id).await;
    assert_eq!(
        entry.to_json()["pictures"],
        json!([{ "id": id.to_string(), "state": "gone" }])
    );

    // Writing goes on, also around the place where it was and in what is said about it.
    let entry = rooms
        .office
        .edit(&ada, &entry, say(&entry, 0, "Baked at night"))
        .await
        .unwrap()
        .entry;
    let entry = rooms
        .office
        .edit(&ada, &entry, set(&entry, 1, &json!({ "caption": "Our bread" })))
        .await
        .unwrap()
        .entry;
    // A translation starts without it, and so does what is published.
    let new = NewEntry {
        post_type: "post".into(),
        translation_of: Some(entry.id),
        language: Some("nb".parse().unwrap()),
        ..NewEntry::default()
    };
    let translation = content.create(&ada, &new).await.unwrap();
    assert_eq!(texts(&translation.page), ["Baked at night"]);
    assert_eq!((translation.page.root().len(), translation.fields.len()), (1, 0));
    let live = content.publish(&ada, entry.id, entry.version).await.unwrap();
    assert_eq!((live.page.root().len(), live.fields.len()), (1, 0));
    assert_eq!(index(storage, Kind::Post, entry.id).await, []);

    // An undo brings the page back as it was, and with it the empty place.
    let history = content.history(&ada, entry.id).await.unwrap();
    let entry = content.undo(&ada, entry.id, history[0].change).await.unwrap();
    assert_eq!((entry.page.root().len(), entry.fields.len()), (2, 1));
}

/// What happens to a picture right before a page with it is written, by someone else.
pub async fn a_picture_can_go_while_its_page_is_saved<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let (library, ada, ben) = (
        rooms.library(),
        rooms.person("editor").await,
        rooms.person("editor").await,
    );
    let id = rooms.upload(&ada, "1.jpg", 1).await.picture.id;
    let post = rooms.office.post(&ada, "Bread", &["Fresh"]).await;

    // Thrown away and restored: the page points at it either way.
    let between = Meanwhile::new(storage, async {
        library.trash(&ben, id).await.unwrap();
    });
    let entry = edit_on(&between, &rooms, &ada, &post, &put(id)).await.unwrap().entry;
    assert_eq!(index(storage, Kind::Draft, post.id).await.len(), 1);
    library.restore(&ben, id).await.unwrap();

    // Replaced while the page is published: visitors get the new file, and the page isn't touched.
    let between = Meanwhile::new(storage, async {
        rooms.save(&ben, &Incoming::For(id), 2).await.unwrap();
    });
    let published = Content::new(&between, rooms.world());
    published.publish(&ada, post.id, entry.version).await.unwrap();
    let key = library.get(&ada, id).await.unwrap().view.picture.file.key;
    let shown = visit(storage, &["post", "bread"]).await;
    assert_eq!(shown.pictures.file(id).unwrap().key, key);
    rooms.save(&ben, &Incoming::For(id), 3).await.unwrap();
    let again = visit(storage, &["post", "bread"]).await;
    assert_ne!(
        again.pictures.file(id).unwrap().key,
        key,
        "it's another one there at once"
    );
    assert_eq!(again.page, shown.page);

    // Thrown away while it's published: an empty place.
    let entry = rooms.office.get(&ada, post.id).await;
    let entry = rooms.office.edit(&ada, &entry, put(id)).await.unwrap().entry;
    let between = Meanwhile::new(storage, async {
        library.trash(&ben, id).await.unwrap();
    });
    Content::new(&between, rooms.world())
        .publish(&ada, post.id, entry.version)
        .await
        .unwrap();
    let shown = visit(storage, &["post", "bread"]).await;
    assert!(shown.pictures.file(id).is_none() && shown.pictures.get(id).is_some());

    // Deleted for good while a page gets it: it never points there.
    let late = rooms.office.post(&ada, "Cake", &["Sweet"]).await;
    let between = Meanwhile::new(storage, async {
        library.delete(&ben, id).await.unwrap();
    });
    let result = edit_on(&between, &rooms, &ada, &late, &put(id)).await;
    assert!(matches!(result, Err(Error::Fields(_))), "{result:?}");
    assert_eq!(rooms.office.get(&ada, late.id).await, late);
}

/// Each thing that is said about a picture is a part of its own, in the history too.
pub async fn two_people_describe_a_picture_on_a_page<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let (content, ada, ben) = (
        rooms.office.content(),
        rooms.person("editor").await,
        rooms.person("editor").await,
    );
    let id = rooms.upload(&ada, "1.jpg", 1).await.picture.id;
    let post = rooms.office.post(&ada, "Bread", &["Fresh", "Rye"]).await;
    let start = rooms.office.edit(&ben, &post, put(id)).await.unwrap().entry;

    let hers = rooms
        .office
        .edit(&ada, &start, set(&start, 2, &json!({ "description": "A loaf" })))
        .await
        .unwrap();
    let move_up = json!([{ "do": "move", "block": block(&start, 2), "at": { "start_of": null } }]);
    let his = rooms.office.edit(&ben, &start, move_up).await.unwrap();
    assert!(his.overwritten.is_empty());
    let wide = json!([{ "do": "set", "block": block(&start, 2), "settings": { "width": "wide" } }]);
    let both = rooms.office.edit(&ben, &start, wide).await.unwrap();
    assert!(both.overwritten.is_empty());
    let placed = both.entry.page.pictures().next().unwrap();
    assert_eq!((placed.description, placed.wide), ("A loaf", true));
    assert_eq!(both.entry.page.root()[0].id().as_str(), block(&start, 2));

    let same = json!([{ "do": "set", "block": block(&start, 2), "settings": { "description": "Bread" } }]);
    let over = rooms.office.edit(&ben, &start, same).await.unwrap();
    assert_eq!(
        over.overwritten[0].theirs,
        json!("A loaf"),
        "he is told what he wrote over"
    );

    // Taking hers back leaves what he did, and is refused where he wrote over it.
    let history = content.history(&ada, post.id).await.unwrap();
    let change = |version| history.iter().find(|item| item.version == version).unwrap().change;
    let refused = content.undo(&ada, post.id, change(hers.entry.version)).await;
    assert!(matches!(refused, Err(Error::Overtaken(_))), "{refused:?}");
    let back = content.undo(&ada, post.id, change(over.entry.version)).await.unwrap();
    assert_eq!(back.page.pictures().next().unwrap().description, "A loaf");
}

/// Decision 5: on posts and pages without a definition, and on every other type that gets a field for it.
pub async fn an_entry_has_a_main_picture<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let (library, content, ada) = (
        rooms.library(),
        rooms.office.content(),
        rooms.person("administrator").await,
    );
    let id = rooms.upload(&ada, "1.jpg", 1).await.picture.id;
    let recipe = json!({
        "name": "recipe", "label": "Recipes",
        "fields": [
            { "name": "main_picture", "label": "Photo", "type": "image" },
            { "name": "steps", "label": "Steps", "type": "repeater", "fields": [
                { "name": "photo", "label": "Photo", "type": "image" },
            ] },
        ],
    });
    content
        .create_type(&ada, &NewType::from_json(&recipe).unwrap())
        .await
        .unwrap();
    let main = json!({ "picture": id.to_string(), "description": "A loaf" });
    for (ty, path) in [("post", "/post/bread"), ("page", "/bread"), ("recipe", "/recipe/bread")] {
        let mut fields = json!({ "main_picture": main });
        if ty == "recipe" {
            fields["steps"] = json!([{ "photo": id.to_string() }]);
        }
        let new = NewEntry {
            post_type: ty.into(),
            title: "Bread".into(),
            fields: fields.as_object().unwrap().clone(),
            ..NewEntry::default()
        };
        let entry = content.create(&ada, &new).await.unwrap();
        let mut expected = vec![("main_picture".to_owned(), id)];
        if ty == "recipe" {
            expected.push(("steps.photo".into(), id));
        }
        assert_eq!(index(storage, Kind::Post, entry.id).await, expected);
        content.publish(&ada, entry.id, entry.version).await.unwrap();
        let parts: Vec<_> = path.split('/').skip(1).collect();
        let shown = visit(storage, &parts).await;
        let shared = shown.shared().unwrap();
        assert_eq!((shared.width, shared.height, shared.description), (640, 320, "A loaf"));
        assert!(shared.address.starts_with("/media/") && shared.address.ends_with("/640.webp"));
    }
    assert_eq!(library.get(&ada, id).await.unwrap().used_in.entries.len(), 3);

    let visitors = Visitors::new(storage, Elements::built_in()).await.unwrap().unwrap();
    let list = visitors.newest(visitors.main(), None, 10).await.unwrap().posts;
    let placed = list[0].main_picture().unwrap();
    assert!(list[0].pictures.file(placed.id).is_some(), "lists show it too");
    library.trash(&ada, id).await.unwrap();
    let shown = visit(storage, &["bread"]).await;
    assert_eq!(shown.shared(), None, "nothing is shared of one in the trash");
}

/// People who write pages and tidy the library at the same moment, for an adapter's tests to do it for real. Each thing
/// can be done through a storage of its own.
#[allow(missing_debug_implementations)] // A storage needn't have one.
pub struct PictureRaces<'a, S> {
    rooms: Rooms<'a, S>,
    ada: Caller,
    ben: Caller,
}

/// A page with a paragraph, and a picture that isn't on it yet.
#[derive(Debug)]
pub struct Pair {
    entry: EntryView,
    picture: Id,
}

impl<'a, S: Storage> PictureRaces<'a, S> {
    /// A new site on an empty database, with two editors.
    pub async fn start(storage: &'a S) -> Self {
        let rooms = Rooms::open(storage).await;
        let (ada, ben) = (rooms.person("editor").await, rooms.person("editor").await);
        Self { rooms, ada, ben }
    }

    /// A page and a picture. When it's `placed`, the picture is on the page.
    pub async fn pair(&self, content: u8, placed: bool) -> Pair {
        let picture = self.rooms.upload(&self.ada, "1.jpg", content).await.picture.id;
        let mut entry = self
            .rooms
            .office
            .post(&self.ada, &format!("Page {content}"), &["Fresh"])
            .await;
        if placed {
            entry = self
                .rooms
                .office
                .edit(&self.ada, &entry, put(picture))
                .await
                .unwrap()
                .entry;
        }
        Pair { entry, picture }
    }

    /// Put the picture on the page.
    pub async fn place(&self, storage: &S, pair: &Pair) -> Result<()> {
        let edited = edit_on(storage, &self.rooms, &self.ada, &pair.entry, &put(pair.picture)).await;
        edited.map(drop)
    }

    /// Publish the page.
    pub async fn publish(&self, storage: &S, pair: &Pair) -> Result<()> {
        let content = Content::new(storage, self.rooms.world());
        content
            .publish(&self.ada, pair.entry.id, pair.entry.version)
            .await
            .map(drop)
    }

    /// Move the picture to the trash.
    pub async fn trash(&self, storage: &S, pair: &Pair) -> Result<()> {
        let library = Library::new(storage, self.rooms.world());
        library.trash(&self.ben, pair.picture).await.map(drop)
    }

    /// Delete the picture for good.
    pub async fn delete(&self, storage: &S, pair: &Pair) -> Result<()> {
        Library::new(storage, self.rooms.world())
            .delete(&self.ben, pair.picture)
            .await
    }

    /// Give the picture another file.
    pub async fn replace(&self, storage: &S, pair: &Pair, content: u8) -> Result<()> {
        let file = self.rooms.receive(content).await;
        let library = Library::new(storage, self.rooms.world());
        library
            .save(&self.ben, &Incoming::For(pair.picture), &file, None)
            .await
            .map(drop)
    }

    /// Whether the page points at the picture, in itself and in the index, which must agree. If it does, it began to
    /// while the picture was there.
    pub async fn check(&self, pair: &Pair) -> bool {
        let storage = self.rooms.storage;
        let entry = self.rooms.office.get(&self.ada, pair.entry.id).await;
        let on_page = entry.page.pictures().any(|placed| placed.id == pair.picture);
        let mut found = index(storage, Kind::Post, entry.id).await;
        found.extend(index(storage, Kind::Draft, entry.id).await);
        assert_eq!(on_page, !found.is_empty(), "the index says what the page says");
        let when = async |id: Id, action: &str| {
            let query = ChangeQuery {
                entities: Some(vec![id]),
                named: true,
                newest_first: true,
                limit: 10,
                ..ChangeQuery::default()
            };
            let changes = storage.changes(&query).await.expect("the log loads").into_iter();
            let mut its = changes.filter(|change| change.event.action.as_deref() == Some(action));
            its.next().map(|change| change.seq)
        };
        if let (true, Some(deleted)) = (on_page, when(pair.picture, "delete").await) {
            assert!(when(entry.id, "edit").await.expect("someone placed it") < deleted);
        }
        on_page
    }

    /// The names of the copies that visitors get for the picture on the published page. `None` for an empty place.
    pub async fn visitors_see(&self, pair: &Pair) -> Option<String> {
        let entry = self.rooms.office.get(&self.ada, pair.entry.id).await;
        let shown = visit(self.rooms.storage, &["post", &entry.slug]).await;
        let file = shown.pictures.file(pair.picture)?;
        Some(file.key.as_str().to_owned())
    }
}
