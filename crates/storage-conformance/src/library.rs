//! The cases about the library of pictures (record 0009, build step 2): who may do what, the same file twice, earlier
//! files, the trash, the space, and that no file is ever lost or deleted too early.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

use componentor_core::access::users::{self, Standing};
use componentor_core::access::{Action, Caller};
use componentor_core::content::media::{CopyKind, Hidden, ORIGINAL, PictureCopy, PictureFormat};
use componentor_core::content::{PictureFile, PostStatus, Relation};
use componentor_core::files::{FileKey, FilePath};
use componentor_core::operations::library::{
    CleanedUp, Counts, Emptied, FindPictures, FoundPictures, Incoming, Neighbors, PictureEdit, PictureView, Saved,
};
use componentor_core::operations::{Library, Uses};
use componentor_core::ports::{ChangeQuery, Clock, Files, Storage, Unused};
use componentor_core::{ActorKind, Error, Id, Kind, Query, Record, Result, Scalar, Timestamp};

use crate::operations::{Meanwhile, Office};
use crate::{World, apply};

const HOUR: i64 = 60 * 60 * 1000;
const DAY: i64 = 24 * HOUR;

/// Files in memory.
#[derive(Debug, Default)]
pub(crate) struct Shelf(Mutex<BTreeMap<String, u64>>);

impl Shelf {
    fn files(&self) -> MutexGuard<'_, BTreeMap<String, u64>> {
        self.0.lock().expect("no test holds the shelf")
    }
}

impl Shelf {
    /// How many files there are under this key.
    fn count(&self, key: &FileKey) -> usize {
        let files = self.files();
        files.keys().filter(|path| path.starts_with(&key.folder())).count()
    }

    fn put(&self, file: &PictureFile) {
        let names = file.copies.iter().map(|copy| (copy.name.as_str(), copy.bytes));
        for (name, bytes) in names.chain([(ORIGINAL, file.bytes)]) {
            let path = file.key.file(name).expect("it's a name of ours");
            self.files().insert(path.to_string(), bytes);
        }
    }
}

impl Files for Shelf {
    async fn read(&self, _: &FilePath, _: u64) -> Result<Vec<u8>> {
        Err(Error::NotFound)
    }

    async fn size(&self, path: &FilePath) -> Result<u64> {
        self.files().get(path.as_str()).copied().ok_or(Error::NotFound)
    }

    async fn write(&self, path: &FilePath, contents: Vec<u8>) -> Result<()> {
        self.files().insert(path.to_string(), contents.len() as u64);
        Ok(())
    }

    async fn delete(&self, path: &FilePath) -> Result<()> {
        self.files().remove(path.as_str());
        Ok(())
    }

    async fn delete_all(&self, key: &FileKey) -> Result<()> {
        self.files().retain(|path, _| !path.starts_with(&key.folder()));
        Ok(())
    }
}

/// A photo of 100 bytes with two copies of 10 and 20. `content` says which.
fn photo(world: &World, content: u8) -> PictureFile {
    let copy = |width: u32, bytes: u64| PictureCopy {
        name: format!("{width}.webp"),
        kind: CopyKind::Still,
        width,
        height: width / 2,
        bytes,
    };
    PictureFile {
        key: FileKey::generate(world).expect("the random source never fails"),
        format: PictureFormat::Jpeg,
        bytes: 100,
        width: 1000,
        height: 500,
        hash: format!("{content:02x}").repeat(32),
        copies: vec![copy(320, 10), copy(640, 20)],
        film: None,
        hidden: vec![Hidden::Place, Hidden::Camera],
    }
}

/// A site with a library.
#[allow(missing_debug_implementations)] // A storage needn't have one.
pub(crate) struct Rooms<'a, S> {
    pub(crate) office: Office<'a, S>,
    pub(crate) storage: &'a S,
    shelf: Shelf,
}

impl<'a, S: Storage> Rooms<'a, S> {
    pub(crate) async fn open(storage: &'a S) -> Self {
        Self {
            office: Office::open(storage).await,
            storage,
            shelf: Shelf::default(),
        }
    }

    pub(crate) const fn world(&self) -> &World {
        self.office.world()
    }

    pub(crate) const fn library(&self) -> Library<'_, S, World> {
        Library::new(self.storage, self.office.world())
    }

    pub(crate) async fn person(&self, role: &str) -> Caller {
        self.office.person(role).await
    }

    /// Write the files of a photo, as the server does before it saves anything.
    pub(crate) async fn receive(&self, content: u8) -> PictureFile {
        self.world().pass(1);
        let file = photo(self.world(), content);
        let until = Timestamp::from_unix_millis(self.world().now().unix_millis() + DAY);
        self.storage.set_aside(&file.key, until).await.expect("the key is new");
        self.shelf.put(&file);
        file
    }

    pub(crate) async fn save(&self, by: &Caller, incoming: &Incoming, content: u8) -> Result<Saved> {
        let file = self.receive(content).await;
        self.library().save(by, incoming, &file, None).await
    }

    pub(crate) async fn upload(&self, by: &Caller, name: &str, content: u8) -> PictureView {
        let saved = self.save(by, &Incoming::New(name.into()), content).await;
        let saved = saved.expect("it's uploaded");
        assert!(!saved.already, "{name}");
        saved.view
    }

    /// Keep the file of a font under a new key, as the server does.
    pub(crate) async fn keep_font(&self, name: &str) -> FileKey {
        self.world().pass(1);
        let key = FileKey::generate(self.world()).expect("the random source never fails");
        let until = Timestamp::from_unix_millis(self.world().now().unix_millis() + DAY);
        self.storage.set_aside(&key, until).await.expect("the key is new");
        let path = key.file(name).expect("it's a name of ours");
        self.shelf.write(&path, vec![0]).await.expect("it's written");
        key
    }

    /// Whether files that a clean-up a day later leaves are there.
    pub(crate) async fn is_kept(&self, key: &FileKey) -> bool {
        self.world().pass(DAY + 1);
        self.clean_up().await;
        self.shelf.count(key) > 0
    }

    async fn clean_up(&self) -> CleanedUp {
        self.library().clean_up(&self.shelf).await.expect("it's cleaned up")
    }

    async fn list(&self, by: &Caller, find: FindPictures) -> Vec<String> {
        let found = self.library().list(by, &find).await.expect("it's listed");
        names(&found)
    }
}

fn names(found: &FoundPictures) -> Vec<String> {
    found.pictures.iter().map(|view| view.picture.name.clone()).collect()
}

fn named(name: &str) -> PictureEdit {
    PictureEdit {
        name: Some(name.into()),
        ..PictureEdit::default()
    }
}

fn described(description: &str) -> PictureEdit {
    PictureEdit {
        description: Some(description.into()),
        ..PictureEdit::default()
    }
}

pub(crate) fn is_refused<T: std::fmt::Debug>(result: Result<T>, action: Action) {
    match result {
        Err(Error::Refused(refusal)) => assert_eq!(refusal.action, action),
        other => panic!("it should be refused: {other:?}"),
    }
}

/// From the upload to the description, with who did what in the history.
pub async fn a_picture_is_uploaded_and_described<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let (library, author) = (rooms.library(), rooms.person("author").await);
    let view = rooms.upload(&author, "C:\\fakepath\\Brød.jpg", 1).await;
    let id = view.picture.id;
    assert_eq!(view.picture.name, "Brød.jpg");
    assert_eq!(view.picture.uploader, Some(author.user));
    assert_eq!((view.version, view.allowed.len()), (1, Action::PICTURES.len()));

    let details = library.get(&author, id).await.unwrap();
    assert_eq!(details.view, view);
    assert_eq!((details.used_in.entries.len(), details.used_in.others), (0, 0));
    assert!(details.earlier.is_empty());

    let edit = PictureEdit {
        caption: Some("Our bread".into()),
        ..described(" A loaf ")
    };
    let view = library.change(&author, id, 1, &edit).await.unwrap();
    assert_eq!(view.picture.description, "A loaf");
    assert_eq!((view.picture.caption.as_str(), view.version), ("Our bread", 2));
    let decorative = PictureEdit {
        decorative: Some(true),
        ..PictureEdit::default()
    };
    let view = library.change(&author, id, 2, &decorative).await.unwrap();
    assert!(view.picture.decorative && view.picture.description.is_empty());
    let view = library.change(&author, id, 3, &described("A loaf")).await.unwrap();
    assert!(
        !view.picture.decorative,
        "it says something, so it isn't only decoration"
    );
    let both = PictureEdit {
        decorative: Some(true),
        ..described("A loaf")
    };
    for wrong in [both, named("  "), named(&"å".repeat(256)), described(&"å".repeat(2001))] {
        let result = library.change(&author, id, 4, &wrong).await;
        assert!(matches!(result, Err(Error::Invalid(_))), "{result:?}");
    }
    assert_eq!(library.get(&author, id).await.unwrap().view, view);
    let nothing = library.get(&author, rooms.world().id()).await;
    assert_eq!(nothing, Err(Error::NotFound));

    let actions = storage.history(Kind::Media, id).await.unwrap();
    let actions: Vec<_> = actions.iter().map(|one| one.action.as_deref().unwrap_or("")).collect();
    assert_eq!(actions, ["upload", "change", "change", "change"]);
}

/// Decision 9, through the operations: each asks before it does anything.
pub async fn people_do_with_pictures_what_their_role_may<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let library = rooms.library();
    let (ada, ben) = (rooms.person("author").await, rooms.person("author").await);
    let id = rooms.upload(&ada, "bread.jpg", 1).await.picture.id;
    let new = Incoming::New("x.jpg".into());

    let (contributor, reader) = (rooms.person("contributor").await, rooms.person("subscriber").await);
    for (who, sees) in [(&ben, true), (&contributor, true), (&reader, false)] {
        let see = [
            library.get(who, id).await.map(|_| ()),
            library.list(who, &FindPictures::default()).await.map(|_| ()),
            library.space_used(who).await.map(|_| ()),
            library.copy(who, id, None, "320.webp").await.map(|_| ()),
        ];
        for result in see {
            if sees {
                result.unwrap();
            } else {
                is_refused(result, Action::UsePicture);
            }
        }
        let first = |action| if sees { action } else { Action::UsePicture };
        is_refused(
            library.change(who, id, 1, &named("x")).await,
            first(Action::ChangePicture),
        );
        is_refused(library.original(who, id, None).await, first(Action::ChangePicture));
        is_refused(library.trash(who, id).await, first(Action::TrashPicture));
        is_refused(library.restore(who, id).await, first(Action::RestorePicture));
        is_refused(library.delete(who, id).await, first(Action::DeletePicture));
        is_refused(library.bring_back(who, id, id).await, first(Action::ReplacePicture));
        is_refused(
            rooms.save(who, &Incoming::For(id), 2).await,
            first(Action::ReplacePicture),
        );
        is_refused(
            library.may_upload(who, &Incoming::For(id)).await,
            first(Action::ReplacePicture),
        );
        is_refused(
            library.save_known(who, &Incoming::For(id), &"02".repeat(32)).await,
            first(Action::ReplacePicture),
        );
        if who != &ben {
            is_refused(library.may_upload(who, &new).await, Action::UploadPicture);
            is_refused(rooms.save(who, &new, 1).await, Action::UploadPicture);
            is_refused(
                library.save_known(who, &new, &"01".repeat(32)).await,
                Action::UploadPicture,
            );
        }
    }
    let details = library.get(&ben, id).await.unwrap();
    assert_eq!(details.view.allowed, [Action::UsePicture, Action::UploadPicture]);

    let editor = rooms.person("editor").await;
    let view = library.change(&editor, id, 1, &described("A loaf")).await.unwrap();
    assert_eq!(view.picture.uploader, Some(ada.user), "it stays hers");
    library.original(&editor, id, None).await.unwrap();
    rooms.save(&editor, &Incoming::For(id), 2).await.unwrap();
    library.trash(&editor, id).await.unwrap();
    library.delete(&editor, id).await.unwrap();
}

/// Decision 16. The second one gets the picture that is there, and its own files can go.
pub async fn the_same_file_is_stored_once<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let library = rooms.library();
    let (ada, ben) = (rooms.person("author").await, rooms.person("author").await);
    let first = rooms.upload(&ada, "bread.jpg", 1).await;
    let new = Incoming::New("loaf.jpg".into());

    let known = library.save_known(&ben, &new, &"01".repeat(32)).await;
    let known = known.unwrap().unwrap();
    assert!(known.already);
    assert_eq!(known.view.picture, first.picture);
    assert_eq!(library.save_known(&ben, &new, &"02".repeat(32)).await, Ok(None));

    let file = rooms.receive(1).await;
    let saved = library.save(&ben, &new, &file, None).await.unwrap();
    assert!(saved.already);
    assert_eq!(saved.view.picture, first.picture);
    library.give_up(&rooms.shelf, &file.key).await.unwrap();
    assert_eq!(rooms.shelf.count(&file.key), 0);
    assert_eq!(rooms.shelf.count(&first.picture.file.key), 3);

    // Two at the same moment. The one that comes last finds the other's.
    let file = rooms.receive(3).await;
    let theirs = RefCell::new(None);
    let between = Meanwhile::new(storage, async {
        let view = rooms.upload(&ada, "cake.jpg", 3).await;
        theirs.replace(Some(view.picture));
    });
    let saved = Library::new(&between, rooms.world());
    let saved = saved.save(&ben, &new, &file, None).await.unwrap();
    assert!(saved.already);
    assert_eq!(Some(saved.view.picture), theirs.take());

    // What is in the trash isn't in the library. So this is a new picture, and the old one can still come back.
    library.trash(&ada, first.picture.id).await.unwrap();
    let again = rooms.upload(&ben, "loaf.jpg", 1).await;
    assert_ne!(again.picture.id, first.picture.id);
    library.restore(&ada, first.picture.id).await.unwrap();
    assert!(rooms.save(&ben, &new, 1).await.unwrap().already);
}

/// Decision 8. Everything that uses the picture follows, because its id stays.
pub async fn a_replaced_file_can_be_brought_back_for_30_days<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let (library, ada) = (rooms.library(), rooms.person("author").await);
    let first = rooms.upload(&ada, "bread.jpg", 1).await.picture;
    let id = first.id;
    let replace = Incoming::For(id);
    let second_hash = "02".repeat(32);

    let saved = rooms.save(&ada, &replace, 2).await.unwrap();
    assert!(!saved.already);
    let second = saved.view.picture;
    assert_eq!((second.id, &second.name), (id, &first.name));
    assert_ne!(second.file.key, first.file.key, "an address never changes its content");
    let same = library.save_known(&ada, &replace, &second_hash).await;
    let same = same.unwrap().unwrap();
    assert!(same.already);
    assert_eq!(same.view.version, 2, "nothing was done");

    let earlier = library.get(&ada, id).await.unwrap().earlier;
    assert_eq!(earlier.len(), 1);
    assert_eq!(earlier[0].file, first.file);
    assert_eq!(
        earlier[0].gone_at.unix_millis(),
        earlier[0].replaced_at.unix_millis() + 30 * DAY
    );
    let (_, original) = library.original(&ada, id, Some(earlier[0].id)).await.unwrap();
    assert_eq!(original, first.file.key.file(ORIGINAL).unwrap());
    library.copy(&ada, id, Some(earlier[0].id), "320.webp").await.unwrap();
    let nothing = library.copy(&ada, id, Some(id), "320.webp").await;
    assert_eq!(nothing, Err(Error::NotFound));

    let view = library.bring_back(&ada, id, earlier[0].id).await.unwrap();
    assert_eq!(view.picture.file, first.file);
    let twice = library.bring_back(&ada, id, earlier[0].id).await;
    assert_eq!(twice, Err(Error::NotFound));
    let swapped = library.get(&ada, id).await.unwrap().earlier;
    assert_eq!(swapped.len(), 1);
    assert_eq!(swapped[0].file, second.file);

    // The same file as an earlier one brings that one back, so it isn't stored twice.
    rooms.world().pass(HOUR);
    let known = library.save_known(&ada, &replace, &second_hash).await;
    assert_eq!(known.unwrap().unwrap().view.picture.file, second.file);
    assert_eq!(library.space_used(&ada).await, Ok(2 * 130));

    rooms.world().pass(30 * DAY - 1);
    assert_eq!(rooms.clean_up().await, CleanedUp::default());
    rooms.world().pass(1);
    let gone = CleanedUp {
        earlier: 1,
        files: 1,
        ..CleanedUp::default()
    };
    assert_eq!(rooms.clean_up().await, gone);
    let details = library.get(&ada, id).await.unwrap();
    assert!(details.earlier.is_empty());
    assert_eq!(details.view.picture.file, second.file);
    let left = [&first, &second].map(|picture| rooms.shelf.count(&picture.file.key));
    assert_eq!(left, [0, 3]);
    assert_eq!(library.space_used(&ada).await, Ok(130));
}

/// Decisions 7 and 19: 30 days in the trash, and then nothing is left of it.
pub async fn the_trash_keeps_a_picture_for_30_days<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let (library, ada) = (rooms.library(), rooms.person("author").await);
    let first = rooms.upload(&ada, "bread.jpg", 1).await.picture;
    let id = first.id;
    let second = rooms.save(&ada, &Incoming::For(id), 2).await.unwrap();
    let second = second.view.picture;
    let early = library.delete(&ada, id).await;
    assert!(matches!(early, Err(Error::Invalid(_))), "{early:?}");

    let trashed = library.trash(&ada, id).await.unwrap();
    let at = trashed.picture.trashed_at.unwrap().unix_millis();
    assert_eq!(trashed.gone_at().unwrap().unix_millis(), at + 30 * DAY);
    rooms.world().pass(DAY);
    let again = library.trash(&ada, id).await.unwrap();
    assert_eq!(again, trashed, "its days don't start over");
    library.copy(&ada, id, None, "320.webp").await.unwrap();
    let earlier = library.get(&ada, id).await.unwrap().earlier[0].id;
    let replaced = rooms.save(&ada, &Incoming::For(id), 3).await;
    for result in [
        library.change(&ada, id, trashed.version, &named("x")).await,
        library.bring_back(&ada, id, earlier).await,
        replaced.map(|saved| saved.view),
    ] {
        let is_invalid = matches!(result, Err(Error::Invalid(_)));
        assert!(is_invalid, "it's in the trash: {result:?}");
    }
    assert!(rooms.list(&ada, FindPictures::default()).await.is_empty());
    let trash = FindPictures {
        trash: true,
        ..FindPictures::default()
    };
    assert_eq!(rooms.list(&ada, trash).await, ["bread.jpg"]);
    let back = library.restore(&ada, id).await.unwrap();
    assert_eq!((back.picture.trashed_at, back.gone_at()), (None, None));

    library.trash(&ada, id).await.unwrap();
    rooms.world().pass(30 * DAY - 1);
    let cleaned = rooms.clean_up().await;
    assert_eq!(cleaned.pictures, 0, "it has a moment left");
    // Someone restores it just when the clean-up is about to delete it.
    rooms.world().pass(1);
    let between = Meanwhile::new(storage, async {
        library.restore(&ada, id).await.unwrap();
    });
    let cleaned = Library::new(&between, rooms.world()).clean_up(&rooms.shelf).await;
    assert_eq!(cleaned.unwrap().pictures, 0);
    assert_eq!(rooms.shelf.count(&second.file.key), 3);

    library.trash(&ada, id).await.unwrap();
    rooms.world().pass(30 * DAY);
    assert_eq!(rooms.clean_up().await.pictures, 1);
    assert_eq!(library.get(&ada, id).await, Err(Error::NotFound));
    for file in [&first.file, &second.file] {
        assert_eq!(rooms.shelf.count(&file.key), 0);
    }
    assert_eq!(library.space_used(&ada).await, Ok(0));
    assert_eq!(rooms.clean_up().await, CleanedUp::default());
    let last = ChangeQuery {
        entities: Some(vec![id]),
        newest_first: true,
        limit: 1,
        ..ChangeQuery::default()
    };
    let last = storage.changes(&last).await.unwrap().remove(0).event;
    assert_eq!(
        (last.actor.kind, last.action.as_deref()),
        (ActorKind::System, Some("delete"))
    );
}

async fn point_at<S: Storage>(rooms: &Rooms<'_, S>, kind: Kind, from: Id, picture: Id) {
    let relation = Relation {
        id: rooms.world().id(),
        from_kind: kind,
        from_id: from,
        field: "content".into(),
        to_kind: Kind::Media,
        to_id: picture,
        position: 0,
    };
    rooms.world().insert(rooms.storage, relation.to_record()).await;
}

/// A picture that is deleted takes everything of its own along, and leaves what points at it.
pub async fn a_deleted_picture_leaves_nothing_of_its_own<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let (library, ada) = (rooms.library(), rooms.person("editor").await);
    let picture = rooms.upload(&ada, "bread.jpg", 1).await.picture;
    rooms.save(&ada, &Incoming::For(picture.id), 2).await.unwrap();
    let text = Record::new(Kind::TextTranslation, rooms.world().id())
        .with("entity_kind", Scalar::Text("media".into()))
        .with("entity_id", Scalar::Id(picture.id))
        .with("field", Scalar::Text("description".into()))
        .with("language", Scalar::Text("nb".into()))
        .with("text", Scalar::Text("Et brød".into()));
    rooms.world().insert(storage, text).await;
    let page = rooms.office.post(&ada, "Our bread", &[]).await;
    point_at(&rooms, Kind::Post, page.id, picture.id).await;

    library.trash(&ada, picture.id).await.unwrap();
    library.delete(&ada, picture.id).await.unwrap();
    assert_eq!(library.delete(&ada, picture.id).await, Err(Error::NotFound));
    for (kind, left) in [
        (Kind::Media, 0),
        (Kind::MediaFile, 0),
        (Kind::TextTranslation, 0),
        (Kind::Relation, 1),
    ] {
        let found = storage.query(&Query::new(kind)).await.unwrap().records;
        assert_eq!(found.len(), left, "{kind}");
    }
    assert_eq!(library.delete_unused_files(&rooms.shelf).await, Ok(2));
    assert!(rooms.shelf.files().is_empty());
}

/// Decision 7: the pages by name, but only to those who may read them.
pub async fn a_picture_says_which_entries_use_it<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let library = rooms.library();
    let (ada, ben) = (rooms.person("author").await, rooms.person("author").await);
    let id = rooms.upload(&ada, "bread.jpg", 1).await.picture.id;
    let hers = rooms.office.post(&ada, "Bread", &[]).await;
    let his = rooms.office.post(&ben, "Secret", &[]).await;
    let live = rooms.office.post(&ben, "Cakes", &[]).await;
    let content = rooms.office.content();
    content.publish(&ben, live.id, live.version).await.unwrap();
    // An entry and its working copy count once, and what is no entry is only counted.
    for (kind, from) in [
        (Kind::Post, hers.id),
        (Kind::Draft, hers.id),
        (Kind::Post, his.id),
        (Kind::Post, live.id),
        (Kind::User, ben.user),
    ] {
        point_at(&rooms, kind, from, id).await;
    }
    let used = library.get(&ada, id).await.unwrap().used_in;
    let mut titles: Vec<_> = used.entries.iter().map(|entry| entry.title.as_str()).collect();
    titles.sort_unstable();
    assert_eq!((titles, used.others), (vec!["Bread", "Cakes"], 2));
    assert_eq!(used.entries[0].post_type, "post");
    let stands = |title: &str| {
        let found = used.entries.iter().find(|entry| entry.title == title).unwrap();
        (found.status, found.is_changed)
    };
    assert_eq!(stands("Cakes"), (PostStatus::Publish, false));
    assert_eq!(stands("Bread").0, PostStatus::Draft);
    let other = rooms.upload(&ada, "cake.jpg", 2).await.picture.id;
    point_at(&rooms, Kind::Post, hers.id, other).await;
    let together = library.used_in(&ada, &[id, other]).await.unwrap();
    assert_eq!((together.entries.len(), together.others), (2, 2), "each counts once");
    assert_eq!(library.used_in(&ada, &[]).await, Ok(Uses::default()));

    for number in 0..25 {
        let entry = rooms.office.post(&ada, &format!("Entry {number}"), &[]).await;
        point_at(&rooms, Kind::Post, entry.id, id).await;
    }
    let used = library.get(&ada, id).await.unwrap().used_in;
    assert_eq!(used.entries.len() + used.others, 29);
    assert!(used.entries.len() <= 20);
}

/// Decision 6: newest first, in pages, and with search in any case of the letters.
pub async fn pictures_are_listed_and_searched<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let library = rooms.library();
    let (ada, ben) = (rooms.person("author").await, rooms.person("author").await);
    for number in 1..=5 {
        rooms.upload(&ada, &format!("{number}.jpg"), number).await;
    }
    let bread = rooms.upload(&ben, "ÅRETS brød.jpg", 6).await.picture;
    let find = FindPictures::default;
    let cake = PictureEdit {
        name: Some("cake.jpg".into()),
        ..described("50% sugar & en LØK")
    };
    let oldest = library.list(&ada, &find()).await.unwrap().pictures.pop().unwrap();
    library.change(&ada, oldest.picture.id, 1, &cake).await.unwrap();

    let all = ["ÅRETS brød.jpg", "5.jpg", "4.jpg", "3.jpg", "2.jpg", "cake.jpg"];
    assert_eq!(rooms.list(&ada, find()).await, all, "a change moves nothing");
    let page = async |after: &Option<String>, before: &Option<String>| {
        let find = FindPictures {
            limit: Some(2),
            after: after.clone(),
            before: before.clone(),
            ..find()
        };
        library.list(&ada, &find).await
    };
    let first = page(&None, &None).await.unwrap();
    assert_eq!(names(&first), all[..2]);
    assert_eq!(first.previous, None);
    let second = page(&first.next, &None).await.unwrap();
    assert_eq!(names(&second), all[2..4]);
    let third = page(&second.next, &None).await.unwrap();
    assert_eq!(names(&third), all[4..]);
    assert_eq!(third.next, None);
    let back = page(&None, &third.previous).await.unwrap();
    assert_eq!(names(&back), all[2..4]);
    let back = page(&None, &back.previous).await.unwrap();
    assert_eq!(names(&back), all[..2]);
    assert_eq!(back.previous, None);
    for (after, before) in [(&first.next, &first.next), (&Some("x".into()), &None)] {
        let result = page(after, before).await;
        assert!(matches!(result, Err(Error::Invalid(_))), "{result:?}");
    }

    for (search, found) in [
        ("årets", &all[..1]),
        ("BRØD", &all[..1]),
        ("løk", &all[5..]),
        ("50%", &all[5..]),
        ("%", &all[5..]),
        ("_", &[]),
        (" Cake ", &all[5..]),
        ("", &all[..]),
    ] {
        let search = FindPictures {
            search: Some(search.into()),
            ..find()
        };
        assert_eq!(rooms.list(&ada, search.clone()).await, found, "{search:?}");
    }
    let undescribed = FindPictures {
        without_description: true,
        ..find()
    };
    assert_eq!(rooms.list(&ada, undescribed.clone()).await, all[..5]);
    let decorative = PictureEdit {
        decorative: Some(true),
        ..PictureEdit::default()
    };
    library.change(&ben, bread.id, 1, &decorative).await.unwrap();
    assert_eq!(rooms.list(&ada, undescribed).await, all[1..5]);
    let his = FindPictures {
        uploader: Some(ben.user),
        ..find()
    };
    assert_eq!(rooms.list(&ada, his).await, all[..1]);
}

/// The numbers on the screens, and the way from one picture to the next.
pub async fn the_library_knows_how_many_and_what_is_next<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let library = rooms.library();
    let ada = rooms.person("author").await;
    assert_eq!(library.counts(&ada).await, Ok(Counts::default()));
    let mut views = Vec::new();
    for number in 1..=4 {
        views.push(rooms.upload(&ada, &format!("{number}.jpg"), number).await);
    }
    let ids: Vec<Id> = views.iter().map(|view| view.picture.id).collect();
    library.change(&ada, ids[0], 1, &described("A loaf")).await.unwrap();
    library.trash(&ada, ids[2]).await.unwrap();
    let counts = Counts {
        all: 3,
        without_description: 2,
        trash: 1,
    };
    assert_eq!(library.counts(&ada).await, Ok(counts));
    for (view, newer, older) in [
        (&views[3], None, Some(ids[1])),
        (&views[1], Some(ids[3]), Some(ids[0])),
        (&views[0], Some(ids[1]), None),
    ] {
        assert_eq!(library.neighbors(&ada, view).await, Ok(Neighbors { newer, older }));
    }
}

/// Who put it there, what misses it, and everything gone at once: but only what the person may delete.
pub async fn the_trash_says_who_and_can_be_emptied<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let library = rooms.library();
    let (ada, ben) = (rooms.person("author").await, rooms.person("author").await);
    let editor = rooms.person("editor").await;
    let mut hers = Vec::new();
    for number in 1..=3 {
        hers.push(rooms.upload(&ada, &format!("{number}.jpg"), number).await.picture.id);
    }
    let his = rooms.upload(&ben, "his.jpg", 9).await.picture.id;
    let page = rooms.office.post(&ada, "Bread", &[]).await;
    point_at(&rooms, Kind::Post, page.id, hers[0]).await;
    point_at(&rooms, Kind::Draft, page.id, hers[0]).await;
    library.trash(&ada, hers[0]).await.unwrap();
    library.trash(&editor, hers[1]).await.unwrap();
    library.trash(&ben, his).await.unwrap();

    let known = library.thrown_away(&ada, &[hers[0], hers[1], his]).await.unwrap();
    let who = |id: Id| known[&id].by.as_ref().and_then(|by| by.id.clone());
    assert_eq!(who(hers[0]), Some(ada.user.to_string()));
    assert_eq!(who(hers[1]), Some(editor.user.to_string()));
    assert_eq!((known[&hers[0]].used_in, known[&hers[1]].used_in), (1, 0));

    let done = |deleted, more| Ok(Emptied { deleted, more });
    assert_eq!(library.empty_trash(&ada).await, done(2, false));
    let counts = library.counts(&ada).await.unwrap();
    assert_eq!(
        (counts.all, counts.trash),
        (1, 1),
        "his stays, and so does what isn't there"
    );
    is_refused(
        library.empty_trash(&rooms.person("subscriber").await).await,
        Action::UsePicture,
    );
    for number in 20..125 {
        let id = rooms.upload(&ben, "x.jpg", number).await.picture.id;
        library.trash(&ben, id).await.unwrap();
    }
    assert_eq!(library.empty_trash(&editor).await, done(100, true));
    assert_eq!(library.empty_trash(&editor).await, done(6, false));
}

/// Two people change one picture. Only the same part is a problem.
pub async fn changes_of_other_parts_of_a_picture_both_stay<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let library = rooms.library();
    let (ada, ben) = (rooms.person("editor").await, rooms.person("editor").await);
    let id = rooms.upload(&ada, "bread.jpg", 1).await.picture.id;
    let says = |view: PictureView| (view.picture.name, view.picture.description);
    library.change(&ada, id, 1, &described("A loaf")).await.unwrap();
    let view = library.change(&ben, id, 1, &named("Loaf")).await.unwrap();
    assert_eq!(says(view), ("Loaf".into(), "A loaf".into()));

    let late = library.change(&ben, id, 1, &described("Bread")).await;
    assert!(matches!(late, Err(Error::ReadAgain(_))), "{late:?}");
    let agrees = library.change(&ben, id, 1, &described("A loaf")).await;
    agrees.expect("both want the same");
    library.change(&ben, id, 3, &described("Bread")).await.unwrap();
    let never = library.change(&ben, id, 99, &named("x")).await;
    assert!(matches!(never, Err(Error::ReadAgain(_))), "{never:?}");

    // Someone is a moment earlier, whatever they change.
    let between = Meanwhile::new(storage, async {
        library.change(&ada, id, 4, &described("Rye")).await.unwrap();
    });
    let late = Library::new(&between, rooms.world());
    let late = late.change(&ben, id, 4, &described("Wheat")).await;
    assert!(matches!(late, Err(Error::ReadAgain(_))), "{late:?}");
    let between = Meanwhile::new(storage, async {
        library.change(&ada, id, 5, &described("Oats")).await.unwrap();
    });
    let view = Library::new(&between, rooms.world());
    let view = view.change(&ben, id, 5, &named("Oats.jpg")).await.unwrap();
    assert_eq!(says(view), ("Oats.jpg".into(), "Oats".into()));
}

/// Decision 20. What is in the trash and earlier files count, because they take space too.
pub async fn the_library_has_a_total_that_can_be_limited<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let (library, ada) = (rooms.library(), rooms.person("author").await);
    let new = Incoming::New("x.jpg".into());
    let full = |needed, most| Err(Error::NoRoom { needed, most });
    assert_eq!(library.space_used(&ada).await, Ok(0));
    let first = rooms.receive(1).await;
    assert_eq!(library.save(&ada, &new, &first, Some(129)).await, full(130, 129));
    let first = library.save(&ada, &new, &first, Some(130)).await;
    let first = first.expect("it can be tried again").view;
    let id = first.picture.id;

    let second = rooms.receive(2).await;
    let replace = Incoming::For(id);
    assert_eq!(library.save(&ada, &replace, &second, Some(259)).await, full(260, 259));
    assert_eq!(library.get(&ada, id).await.unwrap().view, first, "nothing was done");
    let second = library
        .save(&ada, &replace, &second, Some(260))
        .await
        .unwrap()
        .view
        .picture;

    // A video counts too, belongs to one file of the picture, and goes away alone.
    let film = PictureCopy {
        name: "film-ab.mp4".into(),
        kind: CopyKind::Film,
        width: 640,
        height: 360,
        bytes: 40,
    };
    let key = &second.file.key;
    let give = |room| library.save_film(&ada, id, Some((key, &film)), room);
    assert_eq!(give(Some(299)).await, Err(Error::NoRoom { needed: 300, most: 299 }));
    assert_eq!(give(Some(300)).await.unwrap().picture.file.film, Some(film.clone()));
    assert_eq!(library.space_used(&ada).await, Ok(300));
    let other = Some((&first.picture.file.key, &film));
    let other = library.save_film(&ada, id, other, None).await;
    assert!(
        matches!(other, Err(Error::ReadAgain(_))),
        "the file isn't the picture's any more"
    );
    let without = library.save_film(&ada, id, None, None).await.unwrap();
    assert_eq!(without.picture.file, second.file);
    assert_eq!(library.space_used(&ada).await, Ok(260));
    library.trash(&ada, id).await.unwrap();
    assert_eq!(library.space_used(&ada).await, Ok(260));
    library.delete(&ada, id).await.unwrap();
    assert_eq!(library.space_used(&ada).await, Ok(0));
}

/// Wherever an upload stops, its files are found and deleted, and never those that a picture has.
pub async fn files_that_nobody_uses_are_found<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let (library, ada) = (rooms.library(), rooms.person("author").await);
    let new = Incoming::New("x.jpg".into());
    let cleaned = |files| CleanedUp {
        files,
        ..CleanedUp::default()
    };

    // One stops, and one is under way. A clean-up now touches neither.
    let stopped = rooms.receive(1).await;
    rooms.world().pass(HOUR);
    let under_way = rooms.receive(2).await;
    assert_eq!(rooms.clean_up().await, cleaned(0));
    rooms.world().pass(DAY - HOUR);
    assert_eq!(rooms.clean_up().await, cleaned(1));
    let left = [&stopped, &under_way].map(|file| rooms.shelf.count(&file.key));
    assert_eq!(left, [0, 3]);
    let saved = library.save(&ada, &new, &under_way, None).await.unwrap();
    rooms.world().pass(100 * DAY);
    assert_eq!(rooms.clean_up().await, cleaned(0));
    assert_eq!(rooms.shelf.count(&under_way.key), 3);

    // The answer of the database was lost, so the server thinks that it wasn't saved. It was.
    library.give_up(&rooms.shelf, &under_way.key).await.unwrap();
    let copy = library.copy(&ada, saved.view.picture.id, None, "320.webp").await;
    assert_eq!(rooms.shelf.size(&copy.unwrap().1).await, Ok(10));

    // One that took more than a day comes too late, and nothing is saved without its files.
    let late = rooms.receive(3).await;
    rooms.world().pass(2 * DAY);
    let now = Unused::Before(rooms.world().now());
    assert_eq!(storage.unused_files(now, 10).await, Ok(vec![late.key.clone()]));
    assert_eq!(library.save(&ada, &new, &late, None).await, Err(Error::NotFound));
    assert_eq!(rooms.list(&ada, FindPictures::default()).await, ["x.jpg"]);
    // Whoever got it stopped before the files were gone. So the next one gets it again, until they are.
    assert_eq!(storage.unused_files(now, 10).await, Ok(vec![late.key.clone()]));
    storage.forget_files(&late.key).await.unwrap();
    assert_eq!(storage.unused_files(now, 10).await, Ok(vec![]));

    // A key that isn't given out is never forgotten.
    let kept = rooms.receive(4).await;
    storage.forget_files(&kept.key).await.unwrap();
    library.save(&ada, &new, &kept, None).await.unwrap();

    // One that differs only in the case of its letters is another one.
    let letters = |letter: &str| FileKey::parse(&letter.repeat(43)).unwrap();
    let until = rooms.world().now();
    storage.set_aside(&letters("a"), until).await.unwrap();
    storage.set_aside(&letters("A"), until).await.unwrap();
    let one = storage.unused_files(Unused::Key(&letters("A")), 1).await;
    assert_eq!(one, Ok(vec![letters("A")]));
    storage.forget_files(&letters("a")).await.unwrap();
    assert_eq!(library.delete_unused_files(&rooms.shelf).await, Ok(2));
}

/// More than fit in one go.
pub async fn a_large_clean_up_ends<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    for number in 0..205 {
        rooms.receive(number).await;
    }
    rooms.world().pass(2 * DAY);
    assert_eq!(rooms.clean_up().await.files, 205);
    assert!(rooms.shelf.files().is_empty());
}

/// Whoever uploaded something leaves their name with it, as with what they wrote.
pub async fn the_uploader_of_a_picture_keeps_a_name<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let boss = rooms.person("administrator").await;
    let (ada, ben) = (rooms.person("author").await, rooms.person("author").await);
    let id = rooms.upload(&ada, "bread.jpg", 1).await.picture.id;
    let removing = async |user| {
        let standing = Standing::of(storage, boss.user).await.unwrap();
        let mut builder = rooms.world().builder();
        let removed = users::remove(storage, &mut builder, &standing, user).await;
        removed.unwrap();
        builder.build()
    };
    apply(storage, &removing(ada.user).await).await;
    assert!(storage.load(Kind::User, ada.user).await.unwrap().is_some());
    let view = rooms.library().get(&boss, id).await.unwrap().view;
    assert_eq!(view.picture.uploader, Some(ada.user));
    let gone = rooms.save(&ada, &Incoming::New("x.jpg".into()), 2).await;
    is_refused(gone, Action::UploadPicture);

    // He uploads his first one just when he is removed.
    let removal = removing(ben.user).await;
    rooms.upload(&ben, "cake.jpg", 3).await;
    let late = storage.apply(&removal).await;
    assert!(matches!(late, Err(Error::Conflict { .. })), "{late:?}");
}
