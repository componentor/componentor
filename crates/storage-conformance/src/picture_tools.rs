//! The cases about AI tools and the library of pictures (record 0009, build step 4): what a tool may do with pictures,
//! what it can take back, and that nothing that visitors see goes away because of a tool that may not publish.

use componentor_core::access::{Action, Caller, Permissions};
use componentor_core::operations::library::{FindPictures, Incoming, PictureEdit, PictureView};
use componentor_core::operations::{EntryView, Library};
use componentor_core::ports::Storage;
use componentor_core::{ActorKind, Error, Id, Result};
use serde_json::json;

use crate::library::{Rooms, is_refused};
use crate::operations::{EVERYTHING, Meanwhile, ai};

const NO_PUBLISHING: Permissions = Permissions {
    publish: false,
    ..EVERYTHING
};

fn described(description: &str) -> PictureEdit {
    PictureEdit {
        description: Some(description.into()),
        ..PictureEdit::default()
    }
}

/// A page of `by` with the picture on it.
async fn page_with<S: Storage>(rooms: &Rooms<'_, S>, by: &Caller, picture: Id) -> EntryView {
    let block = json!({ "type": "core/picture", "props": { "picture": picture.to_string() } });
    let edits = json!([{ "do": "insert", "block": block, "at": { "end_of": null } }]);
    let page = rooms.office.post(by, "Bread", &["Fresh"]).await;
    rooms.office.edit(by, &page, edits).await.expect("it's put in").entry
}

/// The newest change of a picture.
async fn last<S: Storage>(rooms: &Rooms<'_, S>, by: &Caller, id: Id) -> Id {
    rooms.library().history(by, id).await.expect("it has a history")[0].change
}

/// Decisions 21 and 22: what each permission opens, and what no tool gets.
pub async fn an_ai_tool_does_with_pictures_what_it_was_given<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let library = rooms.library();
    let (ada, ben) = (rooms.person("author").await, rooms.person("author").await);
    let new = Incoming::New("x.jpg".into());

    let usual = ai(&ada, "connection-1", Permissions::default());
    is_refused(rooms.save(&usual, &new, 1).await, Action::UploadPicture);
    is_refused(library.may_upload(&usual, &new).await, Action::UploadPicture);
    let known = library.save_known(&usual, &new, &"01".repeat(32)).await;
    is_refused(known, Action::UploadPicture);

    let tool = ai(&ada, "connection-1", NO_PUBLISHING);
    let uploaded = rooms.upload(&tool, "bread.jpg", 1).await;
    let id = uploaded.picture.id;
    assert_eq!(
        uploaded.picture.uploader,
        Some(ada.user),
        "it's hers, with all that follows"
    );
    let expected = [
        Action::UsePicture,
        Action::UploadPicture,
        Action::ChangePicture,
        Action::TrashPicture,
        Action::RestorePicture,
    ];
    assert_eq!(uploaded.allowed, expected);
    let details = library.get(&ada, id).await.unwrap();
    let by = details.uploaded_by().unwrap();
    assert_eq!(
        (by.kind, by.tool.as_deref(), by.acts_for),
        (ActorKind::McpClient, Some("Claude"), Some(ada.user))
    );

    library.copy(&usual, id, None, "320.webp").await.unwrap();
    let find = FindPictures::default();
    assert_eq!(library.list(&usual, &find).await.unwrap().pictures.len(), 1);
    let view = library.change(&usual, id, 1, &described("A loaf")).await.unwrap();
    assert_eq!(view.picture.description, "A loaf");
    is_refused(library.trash(&usual, id).await, Action::TrashPicture);

    // For people only, whatever the connection was given.
    let all = ai(&ada, "connection-1", EVERYTHING);
    is_refused(library.original(&all, id, None).await, Action::ChangePicture);
    is_refused(library.bring_back(&all, id, id).await, Action::ReplacePicture);
    is_refused(rooms.save(&all, &Incoming::For(id), 2).await, Action::ReplacePicture);
    library.trash(&all, id).await.unwrap();
    is_refused(library.delete(&all, id).await, Action::DeletePicture);
    assert_eq!(library.empty_trash(&all).await.unwrap().deleted, 0);

    // What the person may not, the tool may not.
    let his = ai(&ben, "connection-2", EVERYTHING);
    is_refused(library.restore(&his, id).await, Action::RestorePicture);
    let cleo = ai(&rooms.person("contributor").await, "connection-3", EVERYTHING);
    is_refused(rooms.save(&cleo, &new, 3).await, Action::UploadPicture);
    let blind = Permissions {
        read: false,
        ..EVERYTHING
    };
    let blind = ai(&ada, "connection-4", blind);
    is_refused(library.get(&blind, id).await, Action::UsePicture);
    is_refused(rooms.save(&blind, &new, 3).await, Action::UploadPicture);
}

/// Everything a tool did to a picture can be taken back, by the tool itself and by people. Nobody loses what someone else
/// did since.
pub async fn what_was_done_to_a_picture_can_be_undone<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let (library, ada) = (rooms.library(), rooms.person("editor").await);
    let tool = ai(&ada, "connection-1", NO_PUBLISHING);
    let other = ai(&ada, "connection-2", NO_PUBLISHING);
    let id = rooms.upload(&ada, "bread.jpg", 1).await.picture.id;
    library.change(&ada, id, 1, &described("Hers")).await.unwrap();

    // Of two texts, only what the tool wrote goes back.
    let edit = PictureEdit {
        caption: Some("Fresh today".into()),
        ..described("The tool's")
    };
    library.change(&tool, id, 2, &edit).await.unwrap();
    let change = last(&rooms, &ada, id).await;
    let name = PictureEdit {
        name: Some("loaf.jpg".into()),
        ..PictureEdit::default()
    };
    library.change(&ada, id, 3, &name).await.unwrap();
    is_refused(library.undo(&other, id, change).await, Action::ChangePicture);
    let undone = library.undo(&tool, id, change).await.unwrap().picture;
    assert_eq!(
        (
            undone.name.as_str(),
            undone.description.as_str(),
            undone.caption.as_str()
        ),
        ("loaf.jpg", "Hers", "")
    );
    // The undo is a change too.
    let again = last(&rooms, &ada, id).await;
    let back = library.undo(&ada, id, again).await.unwrap().picture;
    assert_eq!(
        (back.description.as_str(), back.caption.as_str()),
        ("The tool's", "Fresh today")
    );
    let result = library.undo(&tool, id, change).await.unwrap();
    assert_eq!(result.picture.description, "Hers", "it stands as the tool left it");
    let version = library.get(&ada, id).await.unwrap().view.version;
    library
        .change(&ada, id, version, &described("Hers again"))
        .await
        .unwrap();
    let late = library.undo(&tool, id, change).await;
    assert!(matches!(late, Err(Error::ReadAgain(_))), "{late:?}");

    // The trash, and back: a tool only takes out what it put there.
    library.trash(&tool, id).await.unwrap();
    let change = last(&rooms, &ada, id).await;
    is_refused(library.restore(&other, id).await, Action::RestorePicture);
    is_refused(library.undo(&other, id, change).await, Action::RestorePicture);
    library.restore(&tool, id).await.unwrap();
    let late = library.undo(&tool, id, change).await;
    assert!(matches!(late, Err(Error::ReadAgain(_))), "{late:?}");
    library.trash(&ada, id).await.unwrap();
    is_refused(library.restore(&tool, id).await, Action::RestorePicture);
    let change = last(&rooms, &ada, id).await;
    let back = library.undo(&ada, id, change).await.unwrap();
    assert_eq!(back.picture.trashed_at, None);

    // An upload that is undone is in the trash, unless someone has worked on it.
    let first = rooms.upload(&tool, "1.jpg", 2).await.picture.id;
    let second = rooms.upload(&tool, "2.jpg", 3).await.picture.id;
    library.change(&tool, first, 1, &described("Cake")).await.unwrap();
    library.change(&ada, second, 1, &described("Cake")).await.unwrap();
    let uploaded = library.history(&ada, first).await.unwrap()[1].change;
    let undone = library.undo(&tool, first, uploaded).await.unwrap();
    assert!(undone.picture.trashed_at.is_some());
    let uploaded = library.history(&ada, second).await.unwrap()[1].change;
    let kept = library.undo(&tool, second, uploaded).await;
    assert!(matches!(kept, Err(Error::ReadAgain(_))), "{kept:?}");
    let never = library.undo(&ada, second, id).await;
    assert!(matches!(never, Err(Error::Invalid(_))), "{never:?}");

    // Another file comes back in the library, and not this way.
    rooms.save(&ada, &Incoming::For(second), 4).await.unwrap();
    let replaced = last(&rooms, &ada, second).await;
    let result = library.undo(&ada, second, replaced).await;
    assert!(matches!(result, Err(Error::Invalid(_))), "{result:?}");
}

/// Decision 22: a tool that may upload can take its own upload back, also when it may not throw anything away, but only
/// as long as nobody else has had anything to do with the picture.
pub async fn a_tool_undoes_its_own_upload_without_the_right_to_throw_away<S: Storage>(storage: &S) {
    const NO_TRASH: Permissions = Permissions {
        trash: false,
        ..EVERYTHING
    };
    let rooms = Rooms::open(storage).await;
    let (library, content, ada) = (rooms.library(), rooms.office.content(), rooms.person("editor").await);
    let tool = ai(&ada, "connection-1", NO_TRASH);
    let refused = |result: Result<PictureView>, because: &str| {
        let Err(Error::Refused(refusal)) = result else {
            panic!("it should be refused: {result:?}");
        };
        assert_eq!(refusal.action, Action::TrashPicture);
        assert!(refusal.reason.contains(because), "{refusal}");
    };

    // It described the picture and put it in a draft of its own, and all of that is its own work.
    let id = rooms.upload(&tool, "1.jpg", 1).await.picture.id;
    let uploaded = last(&rooms, &ada, id).await;
    library.change(&tool, id, 1, &described("Bread")).await.unwrap();
    page_with(&rooms, &tool, id).await;
    refused(library.trash(&tool, id).await, "wasn't given permission");
    let other = ai(&ada, "connection-2", NO_TRASH);
    refused(library.undo(&other, id, uploaded).await, "did itself");
    let undone = library.undo(&tool, id, uploaded).await.unwrap();
    assert!(undone.picture.trashed_at.is_some());
    // Nothing more comes with it: what is in the trash stays there.
    is_refused(library.restore(&tool, id).await, Action::RestorePicture);
    let thrown = last(&rooms, &ada, id).await;
    is_refused(library.undo(&tool, id, thrown).await, Action::RestorePicture);
    library.restore(&ada, id).await.unwrap();
    let restored = library.undo(&tool, id, uploaded).await;
    assert!(matches!(restored, Err(Error::ReadAgain(_))), "{restored:?}");

    // Someone else uses it: a person, another tool, or a person who went on with the tool's own draft.
    for (content, by) in [(2, &ada), (3, &other)] {
        let id = rooms.upload(&tool, "2.jpg", content).await.picture.id;
        let uploaded = last(&rooms, &ada, id).await;
        page_with(&rooms, by, id).await;
        refused(library.undo(&tool, id, uploaded).await, "someone else uses it");
    }
    let id = rooms.upload(&tool, "4.jpg", 4).await.picture.id;
    let uploaded = last(&rooms, &ada, id).await;
    let page = page_with(&rooms, &tool, id).await;
    let title = json!([{ "do": "set_title", "title": "Cake" }]);
    rooms.office.edit(&ada, &page, title).await.unwrap();
    refused(library.undo(&tool, id, uploaded).await, "someone else uses it");

    // Someone described it, and that isn't thrown away with it.
    let id = rooms.upload(&tool, "5.jpg", 5).await.picture.id;
    let uploaded = last(&rooms, &ada, id).await;
    library.change(&ada, id, 1, &described("Hers")).await.unwrap();
    let changed = library.undo(&tool, id, uploaded).await;
    assert!(matches!(changed, Err(Error::ReadAgain(_))), "{changed:?}");

    // Only what the connection may do now.
    let id = rooms.upload(&tool, "6.jpg", 6).await.picture.id;
    let uploaded = last(&rooms, &ada, id).await;
    let no_more = Permissions {
        upload: false,
        ..NO_TRASH
    };
    let no_more = ai(&ada, "connection-1", no_more);
    refused(library.undo(&no_more, id, uploaded).await, "wasn't given permission");

    // What visitors see takes the permission to publish, also when the tool put it there.
    let page = page_with(&rooms, &tool, id).await;
    rooms.office.let_ai_publish().await;
    content.publish(&tool, page.id, page.version).await.unwrap();
    let quiet = Permissions {
        publish: false,
        ..NO_TRASH
    };
    let quiet = ai(&ada, "connection-1", quiet);
    refused(library.undo(&quiet, id, uploaded).await, "visitors see");
    library.undo(&tool, id, uploaded).await.unwrap();

    // Someone starts to use it right before the undo is written.
    let id = rooms.upload(&tool, "7.jpg", 7).await.picture.id;
    let uploaded = last(&rooms, &ada, id).await;
    let between = Meanwhile::new(storage, async {
        page_with(&rooms, &ada, id).await;
    });
    let result = Library::new(&between, rooms.world()).undo(&tool, id, uploaded).await;
    refused(result, "someone else uses it");
    assert_eq!(library.get(&ada, id).await.unwrap().view.picture.trashed_at, None);
}

/// Decision 22: what visitors see is only taken away by a tool that may publish, also when a page is published at the
/// same moment.
pub async fn an_ai_tool_takes_no_picture_from_visitors_without_the_right_to_publish<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let (library, content, ada) = (rooms.library(), rooms.office.content(), rooms.person("editor").await);
    let careful = ai(&ada, "connection-1", NO_PUBLISHING);
    let free = ai(&ada, "connection-2", EVERYTHING);
    let is_seen = |result: Result<PictureView>, action| {
        let Err(Error::Refused(refusal)) = result else {
            panic!("it should be refused: {result:?}");
        };
        assert_eq!(refusal.action, action);
        assert!(refusal.reason.contains("visitors see"), "{refusal}");
    };

    let id = rooms.upload(&ada, "1.jpg", 1).await.picture.id;
    let page = page_with(&rooms, &ada, id).await;
    // Only on a draft, so nobody misses it.
    library.trash(&careful, id).await.unwrap();
    library.restore(&careful, id).await.unwrap();
    let page = content.publish(&ada, page.id, page.version).await.unwrap();
    is_seen(library.trash(&careful, id).await, Action::TrashPicture);
    is_seen(library.trash(&free, id).await, Action::TrashPicture);
    rooms.office.let_ai_publish().await;
    is_seen(library.trash(&careful, id).await, Action::TrashPicture);
    library.trash(&free, id).await.unwrap();
    library.restore(&free, id).await.unwrap();

    // Off the working copy, visitors still see it.
    let removed = json!([{ "do": "remove", "block": page.page.root()[1].id().as_str() }]);
    let page = rooms.office.edit(&ada, &page, removed).await.unwrap().entry;
    is_seen(library.trash(&careful, id).await, Action::TrashPicture);
    content.publish(&ada, page.id, page.version).await.unwrap();
    library.trash(&careful, id).await.unwrap();

    // Someone publishes a page with it right before the tool's change is written.
    for on_a_page in [true, false] {
        let id = rooms.upload(&ada, "2.jpg", 2 + u8::from(on_a_page)).await.picture.id;
        let page = if on_a_page {
            Some(page_with(&rooms, &ada, id).await)
        } else {
            None
        };
        let between = Meanwhile::new(storage, async {
            let page = match page {
                Some(page) => page,
                None => page_with(&rooms, &ada, id).await,
            };
            content.publish(&ada, page.id, page.version).await.unwrap();
        });
        let result = Library::new(&between, rooms.world()).trash(&careful, id).await;
        is_seen(result, Action::TrashPicture);
        assert_eq!(library.get(&ada, id).await.unwrap().view.picture.trashed_at, None);
    }
}
