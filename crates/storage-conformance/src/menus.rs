//! The cases about menus (record 0013): the draft and what visitors get, who may do what, several people at once, the
//! trash, and taking things back.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use componentor_core::access::{Action, Caller, Permissions, roles};
use componentor_core::content::Menu;
use componentor_core::content::menu::{Goes, LOCATIONS, MenuItem, Opens, Shows, Step, Viewer, Where, places};
use componentor_core::operations::menus::{ItemEdit, LeftOut, MenuDetails, MenuEdit, NewMenu, Summary};
use componentor_core::operations::{EntryView, Library, Menus, NewEntry};
use componentor_core::page::Elements;
use componentor_core::ports::{ChangeQuery, Storage};
use componentor_core::visitors::{Link, Visitors};
use componentor_core::{Error, Id, Kind, Query, Record, Result, Scalar};
use serde_json::{Value as Json, json};

use crate::languages::tag;
use crate::library::{Rooms, is_refused};
use crate::operations::{EVERYTHING, Meanwhile, Office, ai};
use crate::{World, apply, stored};

const NO_PUBLISHING: Permissions = Permissions {
    publish: false,
    ..EVERYTHING
};

/// An office with menus.
struct Kitchen<'a, S> {
    office: Office<'a, S>,
    storage: &'a S,
}

impl<'a, S: Storage> Kitchen<'a, S> {
    async fn open(storage: &'a S) -> Self {
        Self {
            office: Office::open(storage).await,
            storage,
        }
    }

    fn menus(&self) -> Menus<'_, S, World> {
        Menus::new(self.storage, self.office.world())
    }

    /// A published page.
    async fn page(&self, by: &Caller, title: &str, language: Option<(&str, Id)>) -> EntryView {
        let new = NewEntry {
            post_type: "page".into(),
            title: title.into(),
            language: language.map(|(name, _)| tag(name)),
            translation_of: language.map(|(_, original)| original),
            ..NewEntry::default()
        };
        let content = self.office.content();
        let page = content.create(by, &new).await.expect("the page is valid");
        content
            .publish(by, page.id, page.version)
            .await
            .expect("it's published")
    }

    async fn make(&self, by: &Caller, name: &str, items: Json) -> Result<MenuDetails> {
        let new = NewMenu::from_json(&json!({ "name": name, "items": items }))?;
        self.menus().create(by, &new).await
    }

    async fn save(&self, by: &Caller, seen: &MenuDetails, items: Json) -> Result<MenuDetails> {
        let edit = json!({ "version": seen.view.version, "items": items });
        let (version, edit) = MenuEdit::from_json(&edit)?;
        self.menus().change(by, seen.view.menu.id, version, &edit).await
    }

    async fn publish(&self, by: &Caller, seen: &MenuDetails) -> MenuDetails {
        let published = self.menus().publish(by, seen.view.menu.id, seen.view.version).await;
        published.expect("it's published")
    }

    /// What visitors get in the header, such as `About(History) Contact`.
    async fn header(&self, language: &str) -> String {
        self.at("header", language).await
    }

    async fn at(&self, location: &str, language: &str) -> String {
        let visitors = Visitors::new(self.storage, Elements::built_in())
            .await
            .unwrap()
            .expect("there's a language");
        let links = seen(&visitors, language, None, &Viewer::Visitor).await.remove(location);
        links.map(|links| shown(&links)).unwrap_or_default()
    }

    /// The header for somebody who is signed in with a role.
    async fn header_for(&self, role: &str) -> String {
        let visitors = Visitors::new(self.storage, Elements::built_in())
            .await
            .unwrap()
            .expect("there's a language");
        let viewer = Viewer::User([role.to_owned()].into());
        let links = seen(&visitors, "en", None, &viewer).await.remove("header");
        links.map(|links| shown(&links)).unwrap_or_default()
    }

    async fn last(&self, by: &Caller, id: Id) -> Id {
        self.menus().history(by, id).await.expect("it has a history")[0].change
    }
}

/// The names of the locations.
pub(crate) fn locations() -> BTreeSet<&'static str> {
    LOCATIONS.iter().map(|location| location.name).collect()
}

/// What each location shows.
pub(crate) async fn seen<S: Storage>(
    visitors: &Visitors<'_, S>,
    language: &str,
    instead: Option<(&str, &[MenuItem])>,
    viewer: &Viewer,
) -> BTreeMap<String, Vec<Link>> {
    // The draft of a menu that nothing shows by its id.
    let instead = instead.map(|(location, items)| (Id::from_bytes([0; 16]), items, location));
    let trees = visitors.trees(&tag(language), &locations(), instead).await.unwrap();
    visitors.menus(&tag(language), trees, viewer).await.unwrap().0
}

fn shown(links: &[Link]) -> String {
    let mut text = String::new();
    for link in links {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(link.name.as_deref().unwrap_or("~"));
        if !link.links.is_empty() {
            write!(text, "({})", shown(&link.links)).expect("text takes all");
        }
    }
    text
}

fn address(link: &Link) -> &str {
    link.to.as_ref().map(|to| to.address.as_str()).unwrap_or_default()
}

/// A plain item that leads somewhere else.
fn there(name: &str) -> Json {
    json!({ "address": format!("https://example.com/{name}"), "names": { "en": name } })
}

fn keep(item: &MenuItem) -> Json {
    json!({ "id": item.id.to_string() })
}

/// The names of the draft, such as `A(B) C`.
fn draft(menu: &MenuDetails) -> String {
    fn names(items: &[MenuItem]) -> String {
        let name = |item: &MenuItem| {
            let own = item.names.values().next().cloned().unwrap_or_default();
            if item.items.is_empty() {
                own
            } else {
                format!("{own}({})", names(&item.items))
            }
        };
        items.iter().map(name).collect::<Vec<_>>().join(" ")
    }
    names(&menu.view.menu.items)
}

fn read_again<T: std::fmt::Debug>(result: Result<T>) {
    assert!(matches!(result, Err(Error::ReadAgain(_))), "{result:?}");
}

fn invalid<T: std::fmt::Debug>(result: Result<T>) {
    assert!(matches!(result, Err(Error::Invalid(_))), "{result:?}");
}

/// The header shows the pages until someone chooses, and a menu shows once it's published and placed.
pub async fn a_menu_is_seen_when_it_is_published_and_placed<S: Storage>(storage: &S) {
    let kitchen = Kitchen::open(storage).await;
    let (menus, ada) = (kitchen.menus(), kitchen.office.person("editor").await);
    let about = kitchen.page(&ada, "About", None).await;
    let contact = kitchen.page(&ada, "Contact", None).await;
    assert_eq!(kitchen.header("en").await, "About Contact");
    assert_eq!(kitchen.at("footer", "en").await, "");

    let items = json!([
        { "front": true },
        { "entry": contact.id.to_string(), "names": { "en": " Write  to us " }, "items": [there("Map")] },
    ]);
    let menu = kitchen.make(&ada, "Main", items).await.unwrap();
    let id = menu.view.menu.id;
    assert_eq!((menu.view.state(), menu.view.version), ("draft", 1));
    let placed = menus.place(&ada, "header", None, Shows::Menu(id)).await.unwrap();
    assert_eq!(placed[0].everywhere.shows, Shows::Menu(id));
    assert!(!placed[0].everywhere.counts, "it was never published");
    assert_eq!(kitchen.header("en").await, "About Contact");

    let menu = kitchen.publish(&ada, &menu).await;
    assert_eq!(menu.view.state(), "published");
    assert_eq!(menu.view.shown_in[0].location, "header");
    assert_eq!(kitchen.header("en").await, "~ Write to us(Map)");

    // The draft is nobody else's business.
    let items = json!([{ "entry": about.id.to_string() }]);
    let changed = kitchen.save(&ada, &menu, items).await.unwrap();
    assert_eq!(changed.view.state(), "changed");
    assert_eq!(kitchen.header("en").await, "~ Write to us(Map)");
    let visitors = Visitors::new(storage, Elements::built_in()).await.unwrap().unwrap();
    let draft = Some(("header", &changed.view.menu.items[..]));
    let preview = seen(&visitors, "en", draft, &Viewer::Visitor).await;
    assert_eq!(shown(&preview["header"]), "About");

    let back = menus.discard(&ada, id, changed.view.version).await.unwrap();
    assert_eq!(back.view.state(), "published");
    let empty = kitchen.save(&ada, &back, json!([])).await.unwrap();
    kitchen.publish(&ada, &empty).await;
    assert_eq!(kitchen.header("en").await, "", "an empty menu shows nothing");
    menus.place(&ada, "header", None, Shows::Usual).await.unwrap();
    assert_eq!(kitchen.header("en").await, "About Contact");
    menus.place(&ada, "header", None, Shows::Nothing).await.unwrap();
    assert_eq!(kitchen.header("en").await, "");
    menus.place(&ada, "footer", None, Shows::Menu(id)).await.unwrap();
    invalid(menus.place(&ada, "sidebar", None, Shows::Nothing).await);
    invalid(menus.place(&ada, "header", None, Shows::Menu(about.id)).await);
    invalid(menus.place(&ada, "header", Some(&tag("fr")), Shows::Nothing).await);
    // The database holds one row for each place.
    let rows = storage.count(&Query::new(Kind::MenuLocation)).await.unwrap();
    assert_eq!(rows, 2);

    let new = NewMenu {
        name: "From the pages".into(),
        from_pages: true,
        ..NewMenu::default()
    };
    let made = menus.create(&ada, &new).await.unwrap();
    let groups: Vec<_> = made.view.menu.items.iter().map(|item| item.to.clone()).collect();
    let expected = [&about, &contact].map(|page| Goes::Entry(page.post.translation_group));
    assert_eq!(groups, expected);
    let names: Vec<_> = menus.list(&ada, false).await.unwrap();
    let names: Vec<_> = names.iter().map(|view| view.menu.name.as_str()).collect();
    assert_eq!(names, ["From the pages", "Main"]);
}

/// A link follows its page, and there's never one to a page that visitors can't open.
pub async fn a_menu_follows_its_pages<S: Storage>(storage: &S) {
    let kitchen = Kitchen::open(storage).await;
    let (menus, content) = (kitchen.menus(), kitchen.office.content());
    let ada = kitchen.office.person("administrator").await;
    let about = kitchen.page(&ada, "About", None).await;
    let history = kitchen.page(&ada, "History", None).await;
    let items = json!([
        { "entry": about.id.to_string(), "items": [{ "entry": history.id.to_string() }, there("Shop")] },
    ]);
    let menu = kitchen.make(&ada, "Main", items).await.unwrap();
    let menu = kitchen.publish(&ada, &menu).await;
    let id = menu.view.menu.id;
    menus.place(&ada, "header", None, Shows::Menu(id)).await.unwrap();
    assert_eq!(kitchen.header("en").await, "About(History Shop)");

    let edits = json!([{ "do": "set_title", "title": "About us" }, { "do": "set_slug", "slug": "about-us" }]);
    let edited = kitchen.office.edit(&ada, &about, edits).await.unwrap().entry;
    let about = content.publish(&ada, about.id, edited.version).await.unwrap();
    let visitors = Visitors::new(storage, Elements::built_in()).await.unwrap().unwrap();
    let links = seen(&visitors, "en", None, &Viewer::Visitor).await;
    assert_eq!(links["header"][0].name.as_deref(), Some("About us"));
    assert_eq!(address(&links["header"][0]), "/about-us");

    let left_out = async || {
        let details = menus.get(&ada, id).await.unwrap();
        details.entries[&about.post.translation_group].left_out
    };
    assert_eq!(left_out().await, None);
    content.unpublish(&ada, about.id).await.unwrap();
    assert_eq!(kitchen.header("en").await, "History Shop", "what is under it stays");
    assert_eq!(left_out().await, Some(LeftOut::NotPublished));
    content.trash(&ada, about.id).await.unwrap();
    assert_eq!(left_out().await, Some(LeftOut::InTrash));
    let restored = content.restore(&ada, about.id).await.unwrap();
    content.publish(&ada, about.id, restored.version).await.unwrap();
    assert_eq!(kitchen.header("en").await, "About us(History Shop)");

    content.trash(&ada, about.id).await.unwrap();
    content.delete(&ada, about.id).await.unwrap();
    assert_eq!(kitchen.header("en").await, "History Shop");
    assert_eq!(left_out().await, Some(LeftOut::Deleted));
    // It can stay where it is while others change, as people read it and send it back.
    let now = menus.get(&ada, id).await.unwrap();
    let mut whole = now.to_json()["items"].clone();
    for name in ["type", "title", "left_out", "missing_in"] {
        whole[0].as_object_mut().unwrap().remove(name);
        whole[0]["items"][0].as_object_mut().unwrap().remove(name);
    }
    whole[0]["names"] = json!({ "en": "Gone" });
    let saved = kitchen.save(&ada, &now, whole).await.unwrap();
    assert_eq!(draft(&saved), "Gone( Shop)");
    invalid(
        kitchen
            .make(&ada, "New", json!([{ "entry": about.id.to_string() }]))
            .await,
    );
}

/// Each language has its names, its version of each page, and a menu of its own if someone wants that.
pub async fn a_menu_speaks_the_language_of_the_page<S: Storage>(storage: &S) {
    let kitchen = Kitchen::open(storage).await;
    let (menus, ada) = (kitchen.menus(), kitchen.office.person("editor").await);
    kitchen.office.site.speak(&["nb"]).await;
    let about = kitchen.page(&ada, "About", None).await;
    let om = kitchen.page(&ada, "Om oss", Some(("nb", about.id))).await;
    let contact = kitchen.page(&ada, "Contact", None).await;
    let items = json!([
        // Any version of a page stands for all of them.
        { "entry": om.id.to_string() },
        { "entry": contact.id.to_string(), "items": [there("Shop")] },
        { "address": "/news", "names": { "en": "News", "nb": "Nytt" } },
        { "front": true, "names": { "nb": "Hjem" } },
    ]);
    let menu = kitchen.make(&ada, "Main", items).await.unwrap();
    let id = menu.view.menu.id;
    let missing = &menu.entries[&contact.post.translation_group].missing_in;
    assert_eq!(*missing, [tag("nb")]);
    let leads = &menu.entries[&about.post.translation_group];
    assert_eq!((leads.entry, leads.title.as_str()), (about.id, "About"));
    kitchen.publish(&ada, &menu).await;
    menus.place(&ada, "header", None, Shows::Menu(id)).await.unwrap();
    assert_eq!(kitchen.header("en").await, "About Contact(Shop) News ~");
    assert_eq!(kitchen.header("nb").await, "Om oss Shop Nytt Hjem");

    let norwegian = kitchen
        .make(
            &ada,
            "Norsk",
            json!([{ "address": "/x", "names": { "nb": "Bare her" } }]),
        )
        .await
        .unwrap();
    let nb = tag("nb");
    let own = Shows::Menu(norwegian.view.menu.id);
    menus.place(&ada, "header", Some(&nb), own).await.unwrap();
    assert_eq!(
        kitchen.header("nb").await,
        "Om oss Shop Nytt Hjem",
        "it isn't published"
    );
    kitchen.publish(&ada, &norwegian).await;
    assert_eq!(kitchen.header("nb").await, "Bare her");
    assert_eq!(kitchen.header("en").await, "About Contact(Shop) News ~");
    menus.place(&ada, "header", Some(&nb), Shows::Nothing).await.unwrap();
    assert_eq!(kitchen.header("nb").await, "");
    let places = menus.place(&ada, "header", Some(&nb), Shows::Usual).await.unwrap();
    assert!(places[0].languages.is_empty());
    assert_eq!(kitchen.header("nb").await, "Om oss Shop Nytt Hjem");
    let unknown = json!([{ "address": "/x", "names": { "fr": "Pain" } }]);
    invalid(kitchen.make(&ada, "French", unknown).await);
}

/// What people do to different items goes together, and what doesn't is said.
pub async fn several_people_change_a_menu<S: Storage>(storage: &S) {
    let kitchen = Kitchen::open(storage).await;
    let menus = kitchen.menus();
    let (ada, ben) = (
        kitchen.office.person("editor").await,
        kitchen.office.person("editor").await,
    );
    let first = json!([there("A"), there("B"), there("C")]);
    let menu = kitchen.make(&ada, "Main", first).await.unwrap();
    let id = menu.view.menu.id;
    let [a, b, c] = [0, 1, 2].map(|place| menu.view.menu.items[place].clone());

    // Both looked at the same version. One adds at the end, the other moves and renames.
    let added = json!([keep(&a), keep(&b), keep(&c), there("D")]);
    kitchen.save(&ada, &menu, added).await.unwrap();
    let mut renamed = keep(&c);
    renamed["names"] = json!({ "en": "Sea" });
    let both = kitchen
        .save(&ben, &menu, json!([renamed, keep(&a), keep(&b)]))
        .await
        .unwrap();
    assert_eq!(draft(&both), "Sea A B D");
    // The same item, in another way.
    let mut other = keep(&c);
    other["names"] = json!({ "en": "See" });
    read_again(kitchen.save(&ada, &menu, json!([keep(&a), keep(&b), other])).await);

    // Someone steps in right before the write.
    let step = async |by: &Caller, item: &MenuItem, to: Step| menus.step(by, id, item.id, to).await.unwrap();
    let meanwhile = Meanwhile::new(storage, async {
        step(&ben, &b, Step::In).await;
    });
    let racing = Menus::new(&meanwhile, kitchen.office.world());
    let raced = racing.step(&ada, id, c.id, Step::Down).await.unwrap();
    assert_eq!(draft(&raced), "A(B) Sea D");
    let nothing = step(&ada, &a, Step::Up).await;
    assert_eq!(nothing.view.version, raced.view.version, "it's the first one");

    // Nobody publishes or throws away what they haven't seen.
    read_again(menus.publish(&ada, id, both.view.version).await);
    let name = MenuEdit {
        name: Some("Top".into()),
        ..MenuEdit::default()
    };
    let named = menus.change(&ada, id, both.view.version, &name).await.unwrap();
    assert_eq!(
        (named.view.menu.name.as_str(), draft(&named).as_str()),
        ("Top", "A(B) Sea D")
    );
    let published = menus.publish(&ada, id, raced.view.version).await.unwrap();
    step(&ben, &a, Step::Down).await;
    read_again(menus.discard(&ada, id, published.view.version).await);

    // Too much of it is refused, and says why.
    let many: Vec<_> = (0..201).map(|_| there("X")).collect();
    let now = menus.get(&ada, id).await.unwrap();
    invalid(kitchen.save(&ada, &now, json!(many)).await);
    let deep = json!([{ "front": true, "items": [{ "front": true, "items": [
        { "front": true, "items": [{ "front": true }] }] }] }]);
    invalid(kitchen.save(&ada, &now, deep).await);
    invalid(
        kitchen
            .save(
                &ada,
                &now,
                json!([{ "address": "javascript:alert(1)", "names": { "en": "x" } }]),
            )
            .await,
    );
    invalid(menus.create(&ada, &NewMenu::default()).await);
}

/// Something new and a copy come where they should, whatever somebody else does right before the write.
pub async fn something_is_put_in_its_place<S: Storage>(storage: &S) {
    let kitchen = Kitchen::open(storage).await;
    let menus = kitchen.menus();
    let ada = kitchen.office.person("editor").await;
    let mut a = there("A");
    a["items"] = json!([there("B")]);
    let menu = kitchen.make(&ada, "Main", json!([a, there("C")])).await.unwrap();
    kitchen.publish(&ada, &menu).await;
    let id = menu.view.menu.id;
    let [a, c] = [0, 1].map(|place| menu.view.menu.items[place].id);
    let new = |name: &str| ItemEdit {
        to: Some(Goes::Address("/new".into())),
        names: [(tag("en"), name.to_owned())].into(),
        ..ItemEdit::default()
    };
    let meanwhile = Meanwhile::new(storage, async {
        menus.step(&ada, id, c, Step::Up).await.unwrap();
    });
    let racing = Menus::new(&meanwhile, kitchen.office.world());
    let (now, _) = racing.add(&ada, id, Where::Below(c), &new("N")).await.unwrap();
    assert_eq!(draft(&now), "C N A(B)");

    let (now, copy) = menus.copy_item(&ada, id, a).await.unwrap();
    assert_eq!(draft(&now), "C N A(B) A(B)");
    assert_ne!(copy, a);
    // Taking it back is about that change, and not about what came after it.
    let change = menus.change_to(&ada, id, now.view.version).await.unwrap();
    menus.add(&ada, id, Where::First, &new("M")).await.unwrap();
    let undone = menus.undo(&ada, id, change).await.unwrap();
    assert_eq!(draft(&undone), "M C N A(B)");
    read_again(menus.add(&ada, id, Where::Under(copy), &new("O")).await);
    read_again(menus.copy_item(&ada, id, copy).await);

    let copied = menus.copy(&ada, id, "Another").await.unwrap();
    assert_eq!((draft(&copied).as_str(), copied.view.state()), ("M C N A(B)", "draft"));
    assert!(copied.view.shown_in.is_empty());
    let ids = |menu: &MenuDetails| -> BTreeSet<Id> {
        places(&menu.view.menu.items)
            .iter()
            .map(|place| place.item.id)
            .collect()
    };
    assert!(ids(&copied).is_disjoint(&ids(&undone)));
    let author = kitchen.office.person("author").await;
    is_refused(menus.copy(&author, id, "Mine").await, Action::UseMenu);
}

/// A heading leads nowhere, a panel has pictures and descriptions, and all of it is there again after an undo.
pub async fn an_item_is_more_than_a_link<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let ada = rooms.person("editor").await;
    let picture = rooms.upload(&ada, "loaf.jpg", 7).await.picture.id;
    let kitchen = Kitchen {
        office: rooms.office,
        storage,
    };
    let (menus, library) = (kitchen.menus(), Library::new(storage, kitchen.office.world()));
    let items = json!([
        { "heading": true, "names": { "en": "Bread" }, "opens": "panel", "icon": "bread", "items": [
            { "address": "/rye", "names": { "en": "Rye" }, "about": { "en": "Dark" }, "picture": picture.to_string() },
            { "heading": true, "names": { "en": "Nothing under it" } },
        ] },
        { "address": "https://example.com", "names": { "en": "There" }, "new_tab": true, "icon": "globe", "icon_only": true },
        { "front": true, "opens": "panel", "picture": picture.to_string() },
    ]);
    let menu = kitchen.make(&ada, "Main", items).await.unwrap();
    let id = menu.view.menu.id;
    assert!(menu.pictures.get(picture).is_some());
    let uses = library.used_in(&ada, &[picture]).await.unwrap();
    assert_eq!((uses.menus, uses.others), (vec![(id, "Main".to_owned())], 0));
    let menu = kitchen.publish(&ada, &menu).await;
    menus.place(&ada, "header", None, Shows::Menu(id)).await.unwrap();

    let visitors = Visitors::new(storage, Elements::built_in()).await.unwrap().unwrap();
    let trees = visitors.trees(&tag("en"), &locations(), None).await.unwrap();
    assert!(!trees.differ());
    let (found, pictures) = visitors.menus(&tag("en"), trees, &Viewer::Visitor).await.unwrap();
    let links = &found["header"];
    assert_eq!(shown(links), "Bread(Rye) There ~");
    assert!(links[0].to.is_none() && links[0].is_panel && links[0].icon.is_some());
    let rye = &links[0].links[0];
    assert_eq!((rye.about.as_deref(), rye.picture), (Some("Dark"), Some(picture)));
    assert!(pictures.get(picture).is_some());
    assert!(links[1].icon_only && links[1].to.as_ref().unwrap().new_tab);
    assert!(!links[2].is_panel, "nothing is under it");

    // A tool that may not publish can't take away what visitors see.
    let tool = ai(&ada, "connection-1", NO_PUBLISHING);
    is_refused(library.trash(&tool, picture).await, Action::TrashPicture);

    // An item stays as it was where nothing is said, and one thing is changed at a time.
    let heading = menu.view.menu.items[0].id;
    let edit = json!([
        { "id": heading.to_string(), "opens": "list", "icon": null },
        keep(&menu.view.menu.items[1]),
        keep(&menu.view.menu.items[2]),
    ]);
    let changed = kitchen.save(&ada, &menu, edit).await.unwrap();
    let extras = &changed.view.menu.items[0].extras;
    assert_eq!((extras.opens, extras.icon.as_deref()), (Opens::List, None));
    let undone = menus.undo(&ada, id, kitchen.last(&ada, id).await).await.unwrap();
    assert_eq!(undone.view.menu.items, menu.view.menu.items);
    // What is read can be sent back.
    let same = kitchen
        .save(&ada, &undone, undone.to_json()["items"].clone())
        .await
        .unwrap();
    assert_eq!(same.view.version, undone.view.version);

    let none = json!([{ "front": true, "picture": id.to_string() }]);
    invalid(kitchen.make(&ada, "No picture", none).await);
    invalid(kitchen.make(&ada, "No name", json!([{ "heading": true }])).await);
}

/// Who may see an item is decided before anything of it is looked up, and what is under it goes with it.
pub async fn an_item_is_for_who_was_chosen<S: Storage>(storage: &S) {
    let kitchen = Kitchen::open(storage).await;
    let (menus, ada, world) = (
        kitchen.menus(),
        kitchen.office.person("administrator").await,
        kitchen.office.world(),
    );
    let role = world.id();
    let member = Record::new(Kind::Role, role)
        .with("name", Scalar::Text("member".into()))
        .with("label", Scalar::Text("Member".into()));
    apply(
        storage,
        &world.changes(|builder| builder.insert(member.clone()).map(|_| ())),
    )
    .await;
    let only = |name: &str, seen_by: Json, items: Json| json!({ "address": format!("/{name}"), "names": { "en": name }, "seen_by": seen_by, "items": items });
    let items = json!([
        there("All"),
        only("In", json!("signed_in"), json!([there("Inside")])),
        only("Out", json!("signed_out"), json!([])),
        only("Members", json!({ "roles": ["member", "editor"] }), json!([])),
        { "heading": true, "names": { "en": "Empty" }, "items": [only("Secret", json!({ "roles": ["member"] }), json!([]))] },
    ]);
    let menu = kitchen.make(&ada, "Main", items).await.unwrap();
    let id = menu.view.menu.id;
    assert!(menu.gone_roles.is_empty());
    kitchen.publish(&ada, &menu).await;
    menus.place(&ada, "header", None, Shows::Menu(id)).await.unwrap();
    let visitors = Visitors::new(storage, Elements::built_in()).await.unwrap().unwrap();
    assert!(visitors.trees(&tag("en"), &locations(), None).await.unwrap().differ());
    assert_eq!(kitchen.header("en").await, "All Out");
    assert_eq!(kitchen.header_for("author").await, "All In(Inside)");
    assert_eq!(kitchen.header_for("editor").await, "All In(Inside) Members");
    assert_eq!(
        kitchen.header_for("member").await,
        "All In(Inside) Members Empty(Secret)"
    );

    let nobody = json!([only("A", json!({ "roles": ["guest"] }), json!([]))]);
    invalid(kitchen.make(&ada, "No such role", nobody).await);

    // Nobody has a role that is deleted. The menu says so, and can still be changed.
    let before = stored(storage, Kind::Role, role).await;
    apply(storage, &world.changes(|builder| builder.delete(&before).map(|_| ()))).await;
    let now = menus.get(&ada, id).await.unwrap();
    assert_eq!(now.gone_roles, ["member".to_owned()].into());
    let json = now.to_json();
    assert_eq!(json["items"][3]["gone_roles"], json!(["member"]));
    assert_eq!(json["items"][3]["seen_by"], json!({ "roles": ["editor", "member"] }));
    let edit = ItemEdit {
        id: Some(now.view.menu.items[3].id),
        names: [(tag("en"), "Editors".to_owned())].into(),
        ..ItemEdit::default()
    };
    menus.change_item(&ada, id, now.view.version, &edit).await.unwrap();
}

/// The first choice of two people at the same moment is one row, and the last one counts.
pub async fn two_people_choose_for_a_place_at_once<S: Storage>(storage: &S) {
    let kitchen = Kitchen::open(storage).await;
    let (menus, ada) = (kitchen.menus(), kitchen.office.person("editor").await);
    let menu = kitchen.make(&ada, "Main", json!([there("A")])).await.unwrap();
    let id = kitchen.publish(&ada, &menu).await.view.menu.id;
    let meanwhile = Meanwhile::new(storage, async {
        menus.place(&ada, "footer", None, Shows::Nothing).await.unwrap();
    });
    let racing = Menus::new(&meanwhile, kitchen.office.world());
    racing.place(&ada, "footer", None, Shows::Menu(id)).await.unwrap();
    assert_eq!(kitchen.at("footer", "en").await, "A");
    assert_eq!(storage.count(&Query::new(Kind::MenuLocation)).await.unwrap(), 1);

    // It's deleted while someone chooses it.
    menus.place(&ada, "footer", None, Shows::Nothing).await.unwrap();
    menus.trash(&ada, id).await.unwrap();
    invalid(menus.place(&ada, "footer", None, Shows::Menu(id)).await);
    menus.restore(&ada, id).await.unwrap();
    let meanwhile = Meanwhile::new(storage, async {
        menus.trash(&ada, id).await.unwrap();
        menus.delete(&ada, id).await.unwrap();
    });
    let racing = Menus::new(&meanwhile, kitchen.office.world());
    invalid(racing.place(&ada, "footer", None, Shows::Menu(id)).await);
    assert_eq!(kitchen.at("footer", "en").await, "");
}

/// A menu in the trash shows nowhere, and comes back where it was. Deleted, it leaves nothing.
pub async fn a_menu_goes_to_the_trash_and_comes_back<S: Storage>(storage: &S) {
    let kitchen = Kitchen::open(storage).await;
    let (menus, ada) = (kitchen.menus(), kitchen.office.person("editor").await);
    kitchen.page(&ada, "About", None).await;
    let menu = kitchen.make(&ada, "Main", json!([there("A")])).await.unwrap();
    let id = kitchen.publish(&ada, &menu).await.view.menu.id;
    menus.place(&ada, "header", None, Shows::Menu(id)).await.unwrap();
    invalid(menus.delete(&ada, id).await);
    let trashed = menus.trash(&ada, id).await.unwrap();
    assert_eq!(trashed.view.state(), "trash");
    assert_eq!(kitchen.header("en").await, "About");
    invalid(kitchen.save(&ada, &trashed, json!([])).await);
    invalid(menus.publish(&ada, id, trashed.view.version).await);
    assert!(menus.list(&ada, false).await.unwrap().is_empty());
    assert_eq!(menus.list(&ada, true).await.unwrap().len(), 1);
    menus.restore(&ada, id).await.unwrap();
    assert_eq!(kitchen.header("en").await, "A");

    menus.trash(&ada, id).await.unwrap();
    menus.delete(&ada, id).await.unwrap();
    assert_eq!(menus.get(&ada, id).await, Err(Error::NotFound));
    let places = menus.locations(&ada).await.unwrap();
    assert_eq!(places[0].everywhere.shows, Shows::Usual);
    let called = menus.called(&ada, [id]).await.unwrap();
    assert_eq!((called[&id].name.as_str(), called[&id].menu), ("Main", None));
}

/// Every change can be taken back, and what others did since stays.
pub async fn what_was_done_to_a_menu_can_be_undone<S: Storage>(storage: &S) {
    let kitchen = Kitchen::open(storage).await;
    let (menus, ada) = (kitchen.menus(), kitchen.office.person("editor").await);
    let menu = kitchen
        .make(&ada, "Main", json!([there("A"), there("B")]))
        .await
        .unwrap();
    let id = menu.view.menu.id;
    let created = kitchen.last(&ada, id).await;
    let [a, b] = [0, 1].map(|place| menu.view.menu.items[place].clone());

    kitchen.save(&ada, &menu, json!([keep(&b)])).await.unwrap();
    let removed = kitchen.last(&ada, id).await;
    let now = menus.get(&ada, id).await.unwrap();
    let published = kitchen.publish(&ada, &now).await;
    let publishing = kitchen.last(&ada, id).await;
    let now = kitchen
        .save(&ada, &published, json!([keep(&b), there("C")]))
        .await
        .unwrap();
    let history = menus.history(&ada, id).await.unwrap();
    let did = |added, removed| Summary {
        added,
        removed,
        ..Summary::default()
    };
    let what: Vec<_> = history
        .iter()
        .map(|one| (one.action.as_deref().unwrap(), one.did))
        .collect();
    let expected = [
        ("change", did(1, 0)),
        ("publish", did(0, 0)),
        ("change", did(0, 1)),
        ("create", did(2, 0)),
    ];
    assert_eq!(what, expected);

    let back = menus.undo(&ada, id, removed).await.unwrap();
    assert_eq!(draft(&back), "A B C");
    assert_eq!(back.view.menu.items[0].id, a.id, "it's the same one");
    // Undoing the undo is a change too.
    let again = menus.undo(&ada, id, kitchen.last(&ada, id).await).await.unwrap();
    assert_eq!(draft(&again), draft(&now));
    let unpublished = menus.undo(&ada, id, publishing).await.unwrap();
    assert_eq!(
        (unpublished.view.state(), draft(&unpublished).as_str()),
        ("draft", "B C")
    );
    read_again(menus.undo(&ada, id, publishing).await);
    invalid(menus.undo(&ada, id, id).await);

    let trashed = menus.undo(&ada, id, created).await.unwrap();
    assert_eq!(trashed.view.state(), "trash");
    let restored = menus.undo(&ada, id, kitchen.last(&ada, id).await).await.unwrap();
    assert_eq!((restored.view.state(), draft(&restored).as_str()), ("draft", "B C"));
}

/// Decisions 11 and 12: who may do what, and what an AI tool gets.
pub async fn menus_are_for_editors_and_their_tools<S: Storage>(storage: &S) {
    let kitchen = Kitchen::open(storage).await;
    let menus = kitchen.menus();
    let (ada, eve) = (
        kitchen.office.person("editor").await,
        kitchen.office.person("author").await,
    );
    is_refused(menus.list(&eve, false).await, Action::UseMenu);
    is_refused(kitchen.make(&eve, "Main", json!([])).await, Action::ChangeMenu);
    let person = kitchen.make(&ada, "Hers", json!([there("A")])).await.unwrap();
    is_refused(menus.get(&eve, person.view.menu.id).await, Action::UseMenu);
    let recent = storage
        .changes(&ChangeQuery {
            newest_first: true,
            limit: 5,
            ..ChangeQuery::default()
        })
        .await
        .unwrap();
    assert!(menus.news(&eve, &recent).await.unwrap().is_empty());
    let news = menus.news(&ada, &recent).await.unwrap();
    assert_eq!(news[0].menu, Some(person.view.menu.id));

    let usual = ai(&ada, "connection-1", Permissions::default());
    let made = kitchen.make(&usual, "Main", json!([there("A")])).await.unwrap();
    let id = made.view.menu.id;
    let changed = kitchen.save(&usual, &made, json!([there("B")])).await.unwrap();
    is_refused(
        menus.publish(&usual, id, changed.view.version).await,
        Action::PublishMenu,
    );
    is_refused(
        menus.place(&usual, "header", None, Shows::Menu(id)).await,
        Action::PublishMenu,
    );
    is_refused(menus.trash(&usual, id).await, Action::TrashMenu);
    is_refused(
        menus.discard(&usual, id, changed.view.version).await,
        Action::DiscardMenu,
    );
    // It takes its own work back, also without the permission for the trash.
    let history = menus.history(&usual, id).await.unwrap();
    menus.undo(&usual, id, history[1].change).await.unwrap();
    assert_eq!(menus.get(&ada, id).await.unwrap().view.state(), "trash");

    // What visitors see is only for those that may publish.
    let hers = person.view.menu.id;
    kitchen.publish(&ada, &person).await;
    let tool = ai(&ada, "connection-2", NO_PUBLISHING);
    menus.trash(&tool, hers).await.unwrap();
    menus.restore(&tool, hers).await.unwrap();
    menus.place(&ada, "header", None, Shows::Menu(hers)).await.unwrap();
    is_refused(menus.trash(&tool, hers).await, Action::TrashMenu);
    let publishing = menus.history(&ada, hers).await.unwrap();
    let publishing = publishing
        .iter()
        .find(|one| one.action.as_deref() == Some("publish"))
        .unwrap();
    is_refused(menus.undo(&tool, hers, publishing.change).await, Action::PublishMenu);

    let all = ai(&ada, "connection-2", EVERYTHING);
    is_refused(
        menus.place(&all, "footer", None, Shows::Nothing).await,
        Action::PublishMenu,
    );
    kitchen.office.let_ai_publish().await;
    menus.place(&all, "footer", None, Shows::Menu(hers)).await.unwrap();
    is_refused(menus.undo(&all, hers, publishing.change).await, Action::PublishMenu);
    menus.trash(&all, hers).await.unwrap();
    is_refused(menus.delete(&all, hers).await, Action::DeleteMenu);
    let blind = Permissions {
        read: false,
        ..EVERYTHING
    };
    is_refused(
        menus.list(&ai(&ada, "connection-3", blind), false).await,
        Action::UseMenu,
    );
}

/// A page with menus takes few queries, however many items they have.
pub async fn a_long_menu_takes_few_queries<S: Storage>(storage: &S) {
    let kitchen = Kitchen::open(storage).await;
    let (menus, ada) = (kitchen.menus(), kitchen.office.person("editor").await);
    let mut items = Vec::new();
    for number in 0..12 {
        let page = kitchen.page(&ada, &format!("Page {number}"), None).await;
        items.push(json!({ "entry": page.id.to_string() }));
    }
    let menu = kitchen.make(&ada, "Main", json!(items)).await.unwrap();
    let id = kitchen.publish(&ada, &menu).await.view.menu.id;
    for place in ["header", "footer"] {
        menus.place(&ada, place, None, Shows::Menu(id)).await.unwrap();
    }
    let counting = Meanwhile::new(storage, async {});
    let visitors = Visitors::new(&counting, Elements::built_in()).await.unwrap().unwrap();
    counting.queries();
    counting.whole_posts();
    let found = seen(&visitors, "en", None, &Viewer::Visitor).await;
    assert_eq!((found["header"].len(), found["footer"].len()), (12, 12));
    assert_eq!((counting.queries(), counting.whole_posts()), (3, 0));
}

/// What a menu costs on a public page depends on how deep the pages in it are, and never on how many there are. The same
/// goes for the page itself, and for an address where nothing is.
pub async fn a_long_menu_of_subpages_takes_few_queries<S: Storage>(storage: &S) {
    let kitchen = Kitchen::open(storage).await;
    let (menus, ada) = (kitchen.menus(), kitchen.office.person("editor").await);
    let content = kitchen.office.content();
    let page = async |title: &str, parent| {
        let new = NewEntry {
            post_type: "page".into(),
            title: title.into(),
            parent,
            ..NewEntry::default()
        };
        let page = content.create(&ada, &new).await.unwrap();
        content.publish(&ada, page.id, page.version).await.unwrap().id
    };
    // Four levels, each with pages of its own.
    let mut above = Vec::new();
    for level in 0..4 {
        let parent = above.last().copied();
        above.push(page(&format!("Level {level}"), parent).await);
    }
    let link = |id: Id| json!({ "entry": id.to_string() });
    let mut items: Vec<_> = above.iter().copied().map(link).collect();
    let counting = Meanwhile::new(storage, async {});
    let visitors = Visitors::new(&counting, Elements::built_in()).await.unwrap().unwrap();
    let mut costs = Vec::new();
    let mut version = None;
    for round in 0..2 {
        for (index, parent) in above.iter().enumerate() {
            for number in 0..1 + round * 3 {
                items.push(link(
                    page(&format!("Under {index} {round} {number}"), Some(*parent)).await,
                ));
            }
        }
        let menu = match version {
            None => kitchen.make(&ada, "Main", json!(items)).await.unwrap(),
            Some((id, version)) => {
                let json = json!({ "version": version, "items": items });
                let (seen, edit) = MenuEdit::from_json(&json).unwrap();
                menus.change(&ada, id, seen, &edit).await.unwrap()
            }
        };
        let live = kitchen.publish(&ada, &menu).await.view;
        version = Some((live.menu.id, live.version));
        menus
            .place(&ada, "header", None, Shows::Menu(live.menu.id))
            .await
            .unwrap();
        counting.queries();
        let found = seen(&visitors, "en", None, &Viewer::Visitor).await;
        assert_eq!(found["header"].len(), items.len());
        assert!(
            found["header"]
                .iter()
                .any(|link| address(link).matches('/').count() == 5)
        );
        let menu = counting.queries();
        let deep = ["level-0", "level-1", "level-2", "level-3"].map(str::to_owned);
        visitors.at(&deep).await.unwrap();
        let deep = counting.queries();
        assert!(matches!(
            visitors.at(&["nothing-here".to_owned()]).await,
            Err(Error::NotFound)
        ));
        costs.push((menu, deep, counting.queries()));
    }
    // The places, the menu, the pages in it, and those above them, which are all above something in it.
    // An address with nothing at it: what is there, and what was.
    assert_eq!(costs, [(4, 4, 2), (4, 4, 2)]);
}

/// The page of a menu says what was done last. That takes two versions, and not a hundred.
pub async fn the_last_change_is_read_without_the_rest<S: Storage>(storage: &S) {
    let kitchen = Kitchen::open(storage).await;
    let (menus, ada) = (kitchen.menus(), kitchen.office.person("editor").await);
    let menu = kitchen
        .make(&ada, "Main", json!([there("A"), there("B")]))
        .await
        .unwrap()
        .view
        .menu;
    for number in 0..12 {
        let to = [Step::Down, Step::Up][number % 2];
        menus.step(&ada, menu.id, menu.items[0].id, to).await.unwrap();
    }
    let counting = Meanwhile::new(storage, async {});
    let counted = Menus::new(&counting, kitchen.office.world());
    let last = counted.last_change(&ada, menu.id).await.unwrap().unwrap();
    assert_eq!(counting.versions(), 2);
    assert_eq!((last.version, last.did.moved), (13, 1));
    assert_eq!(menus.history(&ada, menu.id).await.unwrap()[0], last);
}

/// A role that may throw menus away but not publish doesn't change what visitors see: not with the trash, not on the way
/// back, and not by undoing either. What nobody sees is another matter.
pub async fn only_who_may_publish_changes_what_visitors_see<S: Storage>(storage: &S) {
    let kitchen = Kitchen::open(storage).await;
    let menus = kitchen.menus();
    let (ada, helper) = (
        kitchen.office.person("editor").await,
        kitchen.office.person("subscriber").await,
    );
    let world = kitchen.office.world();
    let role = world.id();
    let mut builder = world.builder();
    let record = Record::new(Kind::Role, role).with("name", Scalar::Text("helper".into()));
    builder
        .insert(record.with("label", Scalar::Text("Helper".into())))
        .unwrap();
    for capability in ["read", "edit_others_pages", "delete_others_pages"] {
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

    let menu = kitchen.make(&ada, "Main", json!([there("A")])).await.unwrap();
    let id = kitchen.publish(&ada, &menu).await.view.menu.id;
    menus.place(&ada, "header", None, Shows::Menu(id)).await.unwrap();
    is_refused(
        menus.place(&helper, "header", None, Shows::Nothing).await,
        Action::PublishMenu,
    );
    is_refused(menus.trash(&helper, id).await, Action::TrashMenu);
    let may = |details: MenuDetails| details.view.allowed.contains(&Action::TrashMenu);
    assert!(!may(menus.get(&helper, id).await.unwrap()) && may(menus.get(&ada, id).await.unwrap()));
    let last = async || menus.last_change(&ada, id).await.unwrap().unwrap().change;
    is_refused(menus.undo(&helper, id, last().await).await, Action::PublishMenu);
    assert_eq!(kitchen.header("en").await, "A");
    menus.trash(&ada, id).await.unwrap();
    is_refused(menus.restore(&helper, id).await, Action::RestoreMenu);
    is_refused(menus.undo(&helper, id, last().await).await, Action::RestoreMenu);
    menus.restore(&ada, id).await.unwrap();
    is_refused(menus.undo(&helper, id, last().await).await, Action::TrashMenu);
    assert_eq!(kitchen.header("en").await, "A");

    menus.place(&ada, "header", None, Shows::Usual).await.unwrap();
    menus.trash(&helper, id).await.unwrap();
    menus.restore(&helper, id).await.unwrap();
}

/// Somebody chooses a menu for the header at the moment that an AI tool, which may not publish, throws it away. The tool
/// is refused, as when it had come a moment later. And whoever chooses a menu that is thrown away at that moment hears it.
pub async fn a_menu_is_placed_while_a_tool_throws_it_away<S: Storage>(storage: &S) {
    let kitchen = Kitchen::open(storage).await;
    let (menus, ada) = (kitchen.menus(), kitchen.office.person("editor").await);
    let menu = kitchen.make(&ada, "Main", json!([there("A")])).await.unwrap();
    let id = kitchen.publish(&ada, &menu).await.view.menu.id;
    let tool = ai(&ada, "connection-1", NO_PUBLISHING);
    let meanwhile = Meanwhile::new(storage, async {
        menus.place(&ada, "header", None, Shows::Menu(id)).await.unwrap();
    });
    let racing = Menus::new(&meanwhile, kitchen.office.world());
    let trashed = racing.trash(&tool, id).await.map(|menu| menu.view.state());
    assert_eq!(kitchen.header("en").await, "A", "the tool got {trashed:?}");
    is_refused(trashed, Action::TrashMenu);

    menus.place(&ada, "header", None, Shows::Usual).await.unwrap();
    let meanwhile = Meanwhile::new(storage, async {
        menus.trash(&ada, id).await.unwrap();
    });
    let racing = Menus::new(&meanwhile, kitchen.office.world());
    let placed = racing.place(&ada, "header", None, Shows::Menu(id)).await;
    assert!(matches!(placed, Err(Error::Invalid(_))), "{placed:?}");
}

/// What is in the database can come from a restore or an import. So an address is checked when it's shown too.
pub async fn a_stored_address_is_checked_too<S: Storage>(storage: &S) {
    let kitchen = Kitchen::open(storage).await;
    let (menus, ada) = (kitchen.menus(), kitchen.office.person("editor").await);
    let menu = kitchen
        .make(&ada, "Main", json!([there("A"), there("B")]))
        .await
        .unwrap();
    let id = kitchen.publish(&ada, &menu).await.view.menu.id;
    menus.place(&ada, "header", None, Shows::Menu(id)).await.unwrap();
    let record = stored(storage, Kind::Menu, id).await;
    let mut menu = Menu::from_record(&record).unwrap();
    menu.live[0].to = Goes::Address("javascript:alert(1)".into());
    let after = menu.write_into(record.clone());
    apply(
        storage,
        &kitchen
            .office
            .world()
            .changes(|builder| builder.update(&record, after).map(|_| ())),
    )
    .await;
    let visitors = Visitors::new(storage, Elements::built_in()).await.unwrap().unwrap();
    let links = seen(&visitors, "en", None, &Viewer::Visitor).await;
    let names: Vec<_> = links["header"].iter().map(|link| link.name.as_deref()).collect();
    assert_eq!(names, [Some("B")]);
}

/// Pages that are too deep, in a circle or under something that isn't there have no address, and it takes a few questions
/// to know. That goes for each by itself, also when they are in the same menu.
pub async fn an_address_has_an_end<S: Storage>(storage: &S) {
    let kitchen = Kitchen::open(storage).await;
    let (menus, ada, world) = (
        kitchen.menus(),
        kitchen.office.person("editor").await,
        kitchen.office.world(),
    );
    let page = async |name: &str| kitchen.page(&ada, name, None).await.id;
    let under = async |id: Id, parent: Id| {
        let before = stored(storage, Kind::Post, id).await;
        let after = before.clone().with("parent_id", Scalar::Id(parent));
        apply(
            storage,
            &world.changes(|builder| builder.update(&before, after).map(|_| ())),
        )
        .await;
    };
    let mut deep = Vec::new();
    for number in 1..=21 {
        let id = page(&format!("P{number}")).await;
        if let Some(above) = deep.last() {
            under(id, *above).await;
        }
        deep.push(id);
    }
    let [one, two, itself] = [page("One").await, page("Two").await, page("Itself").await];
    under(one, two).await;
    under(two, one).await;
    under(itself, itself).await;
    let link = |id: Id| json!({ "entry": id.to_string() });
    let items = [deep[18], deep[19], deep[20], one, two, itself, deep[0]].map(link);
    let menu = kitchen.make(&ada, "Main", json!(items)).await.unwrap();
    let id = kitchen.publish(&ada, &menu).await.view.menu.id;
    menus.place(&ada, "header", None, Shows::Menu(id)).await.unwrap();
    let counting = Meanwhile::new(storage, async {});
    let visitors = Visitors::new(&counting, Elements::built_in()).await.unwrap().unwrap();
    counting.queries();
    let links = seen(&visitors, "en", None, &Viewer::Visitor).await;
    let queries = counting.queries();
    let depths: Vec<_> = links["header"]
        .iter()
        .map(|link| address(link).matches('/').count())
        .collect();
    assert_eq!(depths, [19, 20, 1], "{:?}", links["header"]);
    assert!(queries <= 3 + 19, "{queries}");
}
