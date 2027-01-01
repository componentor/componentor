//! The cases about making content types piece by piece, and about what their fields can point at (record 0015).

use componentor_core::access::{Action, Caller, Permissions, roles};
use componentor_core::content::fields;
use componentor_core::operations::types::{Gone, TypeChanged, TypeDetails, TypeEdit};
use componentor_core::operations::{Choices, EntryView, Find, FoundEntry, NewEntry, NewType, Pointed, Types, Wanted};
use componentor_core::page::{Elements, Given, Look, design_of_one};
use componentor_core::ports::Storage;
use componentor_core::record::Scalar;
use componentor_core::schema::{Location, Target};
use componentor_core::visitors::{Visitors, Wanted as Shows, Wording};
use componentor_core::{Error, Id, Kind};
use serde_json::{Value as Json, json};

use crate::languages::tag;
use crate::operations::{EVERYTHING, Meanwhile, Office, ai};
use crate::{World, apply, page_saying, stored};

fn edits(json: &Json) -> Vec<TypeEdit> {
    TypeEdit::list_from_json(json).expect("the edits are valid")
}

/// Everything in a draft, by the names on the way to it.
fn paths(details: &TypeDetails) -> Vec<String> {
    fn list(fields: &Json, above: &str, found: &mut Vec<String>) {
        for field in fields.as_array().into_iter().flatten() {
            let path = format!("{above}{}", field["name"].as_str().unwrap_or_default());
            let below = format!("{path}.");
            found.push(path);
            list(&field["fields"], &below, found);
            list(&field["layouts"], &below, found);
        }
    }
    let mut found = Vec::new();
    list(&details.form.definitions(), "", &mut found);
    found
}

struct Making<'a, S> {
    office: &'a Office<'a, S>,
    by: Caller,
}

impl<S: Storage> Making<'_, S> {
    fn types(&self) -> Types<'_, S, World> {
        self.office.types()
    }

    async fn change(&self, name: &str, json: Json) -> componentor_core::Result<TypeChanged> {
        self.types().change(&self.by, name, &edits(&json)).await
    }

    async fn publish(&self, name: &str) -> componentor_core::Result<TypeChanged> {
        let version = self.types().get(&self.by, name).await?.version;
        self.types().publish(&self.by, name, version).await
    }

    async fn entry(&self, ty: &str, fields: Json) -> componentor_core::Result<EntryView> {
        let new = NewEntry {
            post_type: ty.into(),
            title: "One".into(),
            fields: fields.as_object().cloned().unwrap_or_default(),
            ..NewEntry::default()
        };
        self.office.content().create(&self.by, &new).await
    }
}

/// A trip with days, published.
async fn trips<'a, S: Storage>(office: &'a Office<'a, S>) -> Making<'a, S> {
    let by = office.person("administrator").await;
    let making = Making { office, by };
    let start = edits(&json!([
        { "do": "add_field", "field": { "type": "repeater", "label": "Days", "fields": [
            { "type": "text", "label": "Title" },
            { "type": "select", "label": "Travel by", "choices": ["Bus", "Boat"] },
        ] } },
        { "do": "add_field", "field": { "type": "text", "label": "Phone number" } },
    ]));
    making.types().begin(&making.by, "Trips", &start).await.unwrap();
    making.publish("trips").await.unwrap();
    making
}

/// A type begins as a draft that only those who make it see. It has entries from when it's published.
pub async fn a_type_is_made_piece_by_piece<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let making = Making {
        by: office.person("administrator").await,
        office: &office,
    };
    let begun = making.types().begin(&making.by, " Trips ", &[]).await.unwrap();
    assert_eq!(
        (begun.details.name.as_str(), begun.details.label.as_str()),
        ("trips", "Trips")
    );
    assert!(begun.details.is_new && begun.details.has_changes);
    let names = async || {
        let site = office.content().site(&making.by).await.unwrap();
        site.types.into_iter().map(|view| view.ty.name).collect::<Vec<_>>()
    };
    assert_eq!(names().await, ["post", "page"]);
    assert!(making.entry("trips", json!({})).await.is_err());

    let added = making
        .change(
            "trips",
            json!([{ "do": "add_field", "field": { "type": "repeater", "label": "Days" } }]),
        )
        .await
        .unwrap();
    // Nothing is published that lacks something.
    let Err(Error::Invalid(says)) = making.publish("trips").await else {
        panic!("it was published")
    };
    assert!(says.contains("Days") && says.contains("a field inside it"), "{says}");
    let day = added.made[0].clone();
    let title = json!([{ "do": "add_field", "field": { "type": "text", "label": "Title" }, "at": { "end_of": day } }]);
    making.change("trips", title).await.unwrap();
    let published = making.publish("trips").await.unwrap().details;
    assert!(!published.is_new && !published.has_changes);
    // The fields are the same ones as before, for whoever has the page open.
    assert!(published.live.contains_key(&day));
    assert_eq!(names().await, ["post", "page", "trips"]);
    making
        .entry("trips", json!({ "days": [{ "title": "One" }] }))
        .await
        .unwrap();
    let author = office.person("author").await;
    let site = office.content().site(&author).await.unwrap();
    assert!(site.types[2].may_create, "an author may write trips too");

    // Two types can be called the same, and not have the same address.
    let other = making.types().begin(&making.by, "Trips", &[]).await.unwrap();
    assert_eq!(other.details.name, "trips_2");
    let listed = making.types().list(&making.by).await.unwrap();
    let listed: Vec<_> = listed.iter().map(|one| (one.name.as_str(), one.is_new)).collect();
    assert_eq!(
        listed,
        [("post", false), ("page", false), ("trips", false), ("trips_2", true)]
    );
}

/// The draft changes nothing for entries. Publishing says what it takes away, and what was taken away comes back with its values.
pub async fn what_is_taken_away_is_told_and_comes_back<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let making = trips(&office).await;
    let phone = json!({ "phone_number": "12345", "days": [{ "title": "One", "travel_by": "bus" }] });
    let entry = making.entry("trips", phone).await.unwrap();
    making
        .entry("trips", json!({ "days": [{ "title": "One", "travel_by": "boat" }] }))
        .await
        .unwrap();
    making
        .entry("trips", json!({ "days": [{ "title": "One" }] }))
        .await
        .unwrap();
    let changed = making
        .change(
            "trips",
            json!([
                { "do": "remove_field", "field": "phone_number" },
                { "do": "remove_field", "field": "days.title" },
                { "do": "change_field", "field": "days.travel_by", "set": { "choices": [{ "value": "boat", "label": "Ship" }] } },
                { "do": "add_field", "field": { "type": "text", "label": "Phone number" } },
            ]),
        )
        .await
        .unwrap();
    // The new one isn't the old one, whose values are still there.
    assert_eq!(paths(&changed.details), ["days", "days.travel_by", "phone_number_2"]);
    let removed: Vec<_> = changed.details.removed.iter().map(|(path, _)| path.as_str()).collect();
    assert_eq!(removed, ["days.title", "phone_number"]);
    let read = async || office.get(&making.by, entry.id).await;
    assert_eq!(read().await.fields["phone_number"], "12345");

    let effects = making.types().effects(&making.by, "trips").await.unwrap();
    let mut told: Vec<_> = effects
        .iter()
        .map(|one| (one.label.as_str(), &one.gone, one.entries))
        .collect();
    told.sort_by_key(|(label, ..)| *label);
    let bus = Gone::Choice("bus".into(), "Bus".into());
    assert_eq!(
        told,
        [
            ("Days › Title", &Gone::Field, 3),
            ("Days › Travel by", &bus, 1),
            ("Phone number", &Gone::Field, 1)
        ]
    );
    making.publish("trips").await.unwrap();
    assert!(making.types().effects(&making.by, "trips").await.unwrap().is_empty());

    let back = json!([{ "do": "bring_back", "field": "phone_number" }, { "do": "bring_back", "field": "days.title" }]);
    let back = making.change("trips", back).await.unwrap().details;
    assert_eq!(
        paths(&back),
        ["days", "days.travel_by", "days.title", "phone_number_2", "phone_number"]
    );
    assert!(back.removed.is_empty());
    making.publish("trips").await.unwrap();
    let entry = read().await;
    assert_eq!(
        (&entry.fields["phone_number"], &entry.fields["days"][0]["title"]),
        (&json!("12345"), &json!("One"))
    );
}

/// Any change of the draft can be taken back, also the last publishing. What others did stays.
pub async fn changes_to_types_are_undone<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let making = trips(&office).await;
    let undo = async |change: Option<Id>| {
        let change = change.expect("something changed");
        making.types().undo(&making.by, "trips", change).await
    };
    let one = async |edit: Json| making.change("trips", json!([edit])).await.unwrap();
    let gone = one(json!({ "do": "remove_field", "field": "days" })).await;
    let label = json!({ "do": "change_field", "field": "phone_number", "set": { "label": "Mobile" } });
    let renamed = one(label).await;
    assert_eq!(
        paths(&renamed.details),
        ["phone_number"],
        "its name in code stays, because it's live"
    );
    let undone = undo(gone.change).await.unwrap();
    assert_eq!(
        paths(&undone.details),
        ["days", "days.title", "days.travel_by", "phone_number"]
    );
    assert_eq!(undone.details.form.get("phone_number").unwrap().1["label"], "Mobile");
    // An undo is undone like anything else.
    let again = undo(undone.change).await.unwrap();
    assert_eq!(paths(&again.details), ["phone_number"]);
    undo(again.change).await.unwrap();
    let back = undo(renamed.change).await.unwrap();
    assert!(!back.details.has_changes, "it's as it was published");

    // Somebody has changed the same since.
    let help = |help: &str| json!({ "do": "change_field", "field": "phone_number", "set": { "help": help } });
    let first = one(help("One")).await;
    one(help("Two")).await;
    assert!(matches!(undo(first.change).await, Err(Error::ReadAgain(_))));

    // What was published is a draft again, and entries have what they had before.
    one(json!({ "do": "remove_field", "field": "days" })).await;
    let published = making.publish("trips").await.unwrap();
    assert!(
        making
            .entry("trips", json!({ "days": [{ "title": "One" }] }))
            .await
            .is_err()
    );
    let undone = undo(published.change).await.unwrap().details;
    assert!(undone.has_changes);
    assert_eq!(paths(&undone), ["phone_number"]);
    making
        .entry("trips", json!({ "days": [{ "title": "One" }] }))
        .await
        .unwrap();
    assert!(undo(published.change).await.is_err(), "it was done already");

    let history = making.types().history(&making.by, "trips").await.unwrap();
    let removed = history.iter().find(|one| Some(one.change) == gone.change).unwrap();
    assert_eq!((removed.removed.len(), removed.added.len()), (1, 0));
    assert_eq!(removed.removed, ["Days"]);
    assert!(removed.moved.is_empty() && removed.set.is_empty(), "{removed:?}");
    let first = history.last().unwrap();
    assert_eq!(first.action.as_deref(), Some("create_type"));
    assert!(undo(Some(first.change)).await.is_err());

    // Throwing the draft away can be taken back too.
    let version = making.types().get(&making.by, "trips").await.unwrap().version;
    let discarded = making.types().discard(&making.by, "trips", version).await.unwrap();
    assert!(!discarded.details.has_changes);
    assert_eq!(paths(&discarded.details).len(), 4);
    assert_eq!(paths(&undo(discarded.change).await.unwrap().details), ["phone_number"]);
}

/// The history says which fields got another place, and what is different of the type itself.
pub async fn the_history_of_a_type_says_what_moved<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let making = trips(&office).await;
    let last = async || {
        let history = making.types().history(&making.by, "trips").await.unwrap();
        history.into_iter().next().unwrap()
    };
    let up = json!([{ "do": "move_field", "field": "phone_number", "at": { "before": "days" } }]);
    let moved = making.change("trips", up).await.unwrap();
    let change = last().await;
    // One of the two moved, and it's enough to name that one.
    assert_eq!(change.moved.len(), 1, "{change:?}");
    assert!(change.added.is_empty() && change.removed.is_empty() && change.changed.is_empty());
    assert_eq!(change.to_json()["did"]["moved"], json!(change.moved));
    making
        .types()
        .undo(&making.by, "trips", moved.change.unwrap())
        .await
        .unwrap();
    assert_eq!(last().await.moved.len(), 1, "taking it back moves it too");

    let named = json!([{ "do": "set_type", "label": "Journeys" }, { "do": "set_type", "only_inside": true }]);
    making.change("trips", named).await.unwrap();
    let change = last().await;
    assert_eq!(change.set, ["label", "only_inside"]);
    assert!(change.moved.is_empty() && change.changed.is_empty(), "{change:?}");

    // Publishing changes who gets them, and nothing in them.
    making.publish("trips").await.unwrap();
    let change = last().await;
    assert_eq!(change.action.as_deref(), Some("publish_type"));
    assert!(change.changed.is_empty(), "{change:?}");
}

/// What changed last in all types is one list, with only what each person may see the history of. The page that lists a type is
/// found by what is on it.
pub async fn many_types_are_one_list<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let making = trips(&office).await;
    making.types().begin(&making.by, "Boats", &[]).await.unwrap();
    making.publish("boats").await.unwrap();
    let author = office.person("author").await;
    let post = |ty: &str, title: &str| NewEntry {
        post_type: ty.into(),
        title: title.into(),
        ..NewEntry::default()
    };
    let content = office.content();
    let later = || office.world().pass(1000);
    for (ty, title) in [("post", "First"), ("trips", "Second"), ("boats", "Third")] {
        later();
        content.create(&making.by, &post(ty, title)).await.unwrap();
    }
    later();
    let live = content.create(&making.by, &post("post", "Live")).await.unwrap();
    content.publish(&making.by, live.id, live.version).await.unwrap();
    later();
    content.create(&author, &post("post", "Theirs")).await.unwrap();
    let titles = |found: &[FoundEntry]| found.iter().map(|one| one.title.clone()).collect::<Vec<_>>();
    let few = |limit| Find {
        limit: Some(limit),
        ..Find::default()
    };
    let types = ["post", "trips", "boats"];
    let all = content.newest(&making.by, &types, &few(20)).await.unwrap();
    assert_eq!(titles(&all), ["Theirs", "Live", "Third", "Second", "First"]);
    let last = content.newest(&making.by, &types, &few(2)).await.unwrap();
    assert_eq!(titles(&last), ["Theirs", "Live"]);
    let some = content.newest(&making.by, &["post", "boats"], &few(20)).await.unwrap();
    assert_eq!(titles(&some), ["Theirs", "Live", "Third", "First"]);
    // Everybody can see what is published, but its history is for those who may change it.
    let theirs = content.newest(&author, &["post"], &few(20)).await.unwrap();
    assert_eq!(titles(&theirs), ["Theirs"]);
    assert!(content.newest(&making.by, &[], &few(20)).await.unwrap().is_empty());

    let list = |ty: &str| {
        json!({ "root": [{ "type": "core/section", "slots": { "default": [
            { "type": "core/entries", "props": { "type": ty }, "slots": { "default": [
                { "type": "core/paragraph", "props": { "text": "One of them" } },
            ] } },
        ] } }] })
    };
    // A page that says the name of a type has no list of it.
    let words = json!({ "root": [{ "type": "core/paragraph", "props": { "text": "All about boats" } }] });
    for (title, page) in [("Our trips", list("trips")), ("Boats", words)] {
        let page = NewEntry {
            content: Some(page),
            ..post("page", title)
        };
        content.create(&making.by, &page).await.unwrap();
    }
    let lists = async |ty: &str| {
        let find = Find {
            post_type: "page".into(),
            lists: Some(ty.into()),
            ..Find::default()
        };
        titles(&content.list(&making.by, &find).await.unwrap().entries)
    };
    assert_eq!(lists("trips").await, ["Our trips"]);
    assert!(lists("boats").await.is_empty());
}

/// What someone chooses from is what the list of each type begins with, for everyone, and it's as many questions for many types as
/// for one.
pub async fn choosing_among_types_is_one_question<S: Storage>(storage: &S) {
    let asking = Meanwhile::new(storage, async {});
    let office = Office::open(&asking).await;
    let admin = office.person("administrator").await;
    let (ada, ben) = (office.person("author").await, office.person("contributor").await);
    let content = office.content();
    let mut types = vec!["page".to_owned(), "post".to_owned()];
    for number in 0..4 {
        let (name, label) = (format!("kind-{number}"), format!("Kind {number}"));
        let new = NewType {
            name: name.clone(),
            label,
            ..NewType::default()
        };
        content.create_type(&admin, &new).await.unwrap();
        types.push(name);
    }
    let change = async |by: &Caller, entry: &EntryView, edit: Json| {
        office.site.world.pass(1000);
        office.edit(by, entry, json!([edit])).await.unwrap().entry
    };
    for (number, ty) in types.iter().enumerate() {
        for (by, title) in [
            (&ada, "Bread"),
            (&admin, "ÅPENT"),
            (&ben, "aapent"),
            (&admin, "Éclair"),
            (&ada, "Rye bread"),
        ] {
            office.site.world.pass(1000);
            let new = NewEntry {
                post_type: ty.clone(),
                title: title.into(),
                content: Some(page_saying("Words")),
                ..NewEntry::default()
            };
            // Who may not write pages, writes none.
            let Ok(entry) = content.create(by, &new).await else {
                continue;
            };
            if *by == ben || (title == "Éclair" && number % 2 == 0) {
                continue;
            }
            let live = content.publish(by, entry.id, entry.version).await.unwrap();
            if title == "Rye bread" {
                // Ben may read it, and not that it will be called something else.
                change(by, &live, json!({ "do": "set_title", "title": "Secret cake" })).await;
            }
            if title == "ÅPENT" {
                // What it's called changes under a working copy that somebody made for its address.
                change(by, &live, json!({ "do": "set_slug", "slug": "hours" })).await;
                let before = stored(storage, Kind::Post, entry.id).await;
                let after = before.clone().with("title", Scalar::Text("Åpent nå".into()));
                let changes = office
                    .site
                    .world
                    .changes(|builder| builder.update(&before, after).map(|_| ()));
                apply(storage, &changes).await;
            }
        }
    }
    let types: Vec<&str> = types.iter().map(String::as_str).collect();
    let all_of = |access: &[(String, bool)], name: &str| access.iter().any(|(ty, may)| ty == name && *may);
    for by in [&admin, &ada, &ben] {
        let mut may = Vec::new();
        for ty in &types {
            let find = Find {
                post_type: (*ty).to_owned(),
                ..Find::default()
            };
            may.push(((*ty).to_owned(), content.list(by, &find).await.is_ok()));
        }
        let theirs: Vec<&str> = types.iter().copied().filter(|ty| all_of(&may, ty)).collect();
        for (search, limit) in [
            ("", 20),
            ("", 2),
            ("å", 1),
            ("Å", 20),
            ("bread", 1),
            ("cake", 5),
            ("hours", 5),
            ("é", 1),
        ] {
            let choices = content.choices(by, &theirs, None, search, limit).await.unwrap();
            for ty in &theirs {
                let find = Find {
                    post_type: (*ty).to_owned(),
                    search: Some(search.to_owned()),
                    limit: Some(u32::try_from(limit).unwrap()),
                    ..Find::default()
                };
                let list = content.list(by, &find).await.unwrap();
                let listed = list.entries.iter();
                let listed: Vec<_> = listed
                    .map(|one| (one.id, one.title.as_str(), one.slug.as_str(), one.unpublished_changes))
                    .collect();
                let none = Choices::default();
                let found = choices.get(*ty).unwrap_or(&none);
                let chosen = found.entries.iter();
                let chosen: Vec<_> = chosen
                    .map(|one| {
                        (
                            one.post.id,
                            one.title.as_str(),
                            one.slug.as_str(),
                            one.unpublished_changes,
                        )
                    })
                    .collect();
                assert_eq!(chosen, listed, "{ty} {search}");
                let all = Find {
                    limit: Some(100),
                    ..find
                };
                let all = content.list(by, &all).await.unwrap().entries.len();
                assert_eq!(found.more, all > limit, "{ty} {search}");
            }
        }
    }
    // As many questions for all of them as for one, also when what is found isn't what was looked for.
    for search in ["", "bread", "å"] {
        let mut asked = Vec::new();
        for some in [&types[..1], &types[1..2], &types[..]] {
            asking.queries();
            content.choices(&admin, some, None, search, 1).await.unwrap();
            asked.push(asking.queries());
        }
        assert!(asked[2] <= asked[0].max(asked[1]), "{search}: {asked:?}");
    }
    asking.queries();
    content.choices(&admin, &types, None, "", 20).await.unwrap();
    let wanted = Wanted {
        to: Target::Posts,
        only: Vec::new(),
        language: None,
        search: None,
        limit: Some(20),
    };
    let choosing = asking.queries();
    content.pointable(&admin, &wanted).await.unwrap();
    let pointing = asking.queries();
    assert!(choosing < 12 && pointing < 12, "{choosing} {pointing}");
}

/// Two people work on one type, and each keeps what they did. Whoever publishes has seen what they publish.
pub async fn two_people_make_one_type<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let making = trips(&office).await;
    let ben = office.person("administrator").await;
    let seen = making.types().get(&making.by, "trips").await.unwrap();
    let theirs = edits(
        &json!([{ "do": "change_field", "field": "phone_number", "set": { "help": "Theirs", "required": true } }]),
    );
    making.types().change(&ben, "trips", &theirs).await.unwrap();
    let mine =
        json!([{ "do": "change_field", "field": "phone_number", "set": { "help": "Mine" }, "seen": { "help": null } }]);
    let mine = making.change("trips", mine).await.unwrap();
    let (_, phone) = mine.details.form.get("phone_number").unwrap();
    assert_eq!((&phone["help"], &phone["required"]), (&json!("Mine"), &json!(true)));
    let over = &mine.overwritten[0];
    assert_eq!(
        (over.field.as_str(), over.setting.as_str(), &over.was),
        ("phone_number", "help", &json!("Theirs"))
    );
    for result in [
        making.types().publish(&making.by, "trips", seen.version).await,
        making.types().discard(&making.by, "trips", seen.version).await,
    ] {
        assert!(matches!(result, Err(Error::ReadAgain(_))), "{result:?}");
    }
    let gone = json!([{ "do": "remove_field", "field": "phone_number" }]);
    making.types().change(&ben, "trips", &edits(&gone)).await.unwrap();
    assert!(matches!(making.change("trips", gone).await, Err(Error::ReadAgain(_))));
}

/// Posts and pages get fields the same way, and stay what they are.
pub async fn posts_get_fields_too<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let making = Making {
        by: office.person("administrator").await,
        office: &office,
    };
    let start = making.types().get(&making.by, "post").await.unwrap();
    assert!(start.is_built_in && !start.has_changes && start.version == 0);
    let source = json!([{ "do": "add_field", "field": { "type": "link", "label": "Source" } }]);
    let added = making.change("post", source).await.unwrap();
    assert!(added.details.has_changes);
    making.publish("post").await.unwrap();
    making
        .entry("post", json!({ "source": { "url": "https://example.com" } }))
        .await
        .unwrap();
    let site = office.content().site(&making.by).await.unwrap();
    let names: Vec<_> = site.types.iter().map(|view| view.ty.name.as_str()).collect();
    assert_eq!(names, ["post", "page"]);
    assert!(
        making
            .change("post", json!([{ "do": "set_type", "label": "News" }]))
            .await
            .is_err()
    );
    assert!(making.types().delete(&making.by, "post").await.is_err());
    // The first change can be taken back, once the publishing is.
    let history = making.types().history(&making.by, "post").await.unwrap();
    assert_eq!(history.len(), 2);
}

/// A type goes away with everything that belongs to it, but never with entries.
pub async fn a_type_without_entries_is_deleted<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let before = {
        office.person("administrator").await;
        roles::list(storage).await.unwrap()
    };
    let making = trips(&office).await;
    let entry = making.entry("trips", json!({})).await.unwrap();
    assert!(matches!(
        making.types().delete(&making.by, "trips").await,
        Err(Error::Invalid(_))
    ));
    let content = office.content();
    content.trash(&making.by, entry.id).await.unwrap();
    content.delete(&making.by, entry.id).await.unwrap();
    making.types().delete(&making.by, "trips").await.unwrap();
    assert!(matches!(
        making.types().get(&making.by, "trips").await,
        Err(Error::NotFound)
    ));
    assert_eq!(roles::list(storage).await.unwrap(), before);
    // Its name is free again.
    assert_eq!(
        trips(&office)
            .await
            .types()
            .get(&making.by, "trips")
            .await
            .unwrap()
            .name,
        "trips"
    );
}

/// Making types takes the right to change the settings of the site. An AI tool needs the permission too, works on the draft, and
/// never publishes it.
pub async fn who_may_make_types<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let making = trips(&office).await;
    let types = making.types();
    let add = edits(&json!([{ "do": "add_field", "field": { "type": "color", "label": "Color" } }]));
    let no_types = Permissions {
        types: false,
        ..EVERYTHING
    };
    let written = office.written().await;
    for caller in [
        office.person("editor").await,
        ai(&office.person("editor").await, "one", EVERYTHING),
        ai(&making.by, "two", no_types),
    ] {
        let written = office.written().await;
        assert!(matches!(
            types.change(&caller, "trips", &add).await,
            Err(Error::Refused(_))
        ));
        assert!(matches!(types.get(&caller, "trips").await, Err(Error::Refused(_))));
        // Whether there is one isn't said either.
        assert!(matches!(types.get(&caller, "none").await, Err(Error::Refused(_))));
        assert!(types.begin(&caller, "Things", &[]).await.is_err() && types.list(&caller).await.is_err());
        assert!(types.history(&caller, "trips").await.is_err() && types.effects(&caller, "trips").await.is_err());
        assert_eq!(office.written().await, written);
    }
    assert!(office.written().await >= written);

    let tool = ai(&making.by, "three", EVERYTHING);
    let changed = types.change(&tool, "trips", &add).await.unwrap();
    assert_eq!(changed.details.allowed, [Action::ChangeType]);
    let version = changed.details.version;
    for result in [
        types.publish(&tool, "trips", version).await,
        types.discard(&tool, "trips", version).await,
    ] {
        assert!(matches!(result, Err(Error::Refused(_))));
    }
    assert!(matches!(types.delete(&tool, "trips").await, Err(Error::Refused(_))));
    // It takes back what it did, and nothing else.
    let theirs = making
        .change("trips", json!([{ "do": "remove_field", "field": "phone_number" }]))
        .await
        .unwrap();
    assert!(matches!(
        types.undo(&tool, "trips", theirs.change.unwrap()).await,
        Err(Error::Refused(_))
    ));
    let undone = types.undo(&tool, "trips", changed.change.unwrap()).await.unwrap();
    assert!(!paths(&undone.details).contains(&"color".to_owned()));
}

/// What was found, by name. Nobody is told more than that something is there when they may not know of it.
fn names(found: &[Pointed]) -> Vec<String> {
    let name = |one: &Pointed| match one {
        Pointed::Entry { title, .. } => title.clone(),
        Pointed::Term(term) => term.name.clone(),
        Pointed::Person(_, name) => name.clone(),
        Pointed::Hidden(_) => "hidden".into(),
    };
    found.iter().map(name).collect()
}

/// A field points at entries that somebody may read, at terms, and at the people who write.
///
/// # Panics
///
/// Panics when the storage doesn't behave like this.
pub async fn what_a_field_can_point_at<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let (ada, ben) = (office.person("author").await, office.person("author").await);
    let (admin, reader) = (office.person("administrator").await, office.person("subscriber").await);
    let rye = office.post(&ada, "Rye bread", &["text"]).await;
    let secret = office.post(&ben, "Secret bread", &["text"]).await;
    office.post(&ada, "Soup", &["text"]).await;
    for (name, by_level) in [("category", true), ("tag", false)] {
        office.site.sort_by(name, by_level).await;
    }
    let food = office.site.create_term(office.site.term("category", "food")).await;
    office.site.create_term(office.site.term("tag", "foolish")).await;

    let wanted = |to: Target, only: &[&str], search: &str| Wanted {
        to,
        only: only.iter().map(|name| (*name).to_owned()).collect(),
        language: None,
        search: Some(search.to_owned()),
        limit: None,
    };
    let content = office.content();
    let found = async |by: &Caller, wanted: Wanted| {
        let (found, _) = content.pointable(by, &wanted).await?;
        Ok::<_, Error>(names(&found))
    };
    // Entries, as far as each may read them, in the types that the field takes.
    assert_eq!(
        found(&ada, wanted(Target::Posts, &[], "BREAD")).await.unwrap(),
        ["Rye bread"]
    );
    assert_eq!(
        found(&admin, wanted(Target::Posts, &["post"], "bread")).await.unwrap(),
        ["Rye bread", "Secret bread"]
    );
    assert!(
        found(&admin, wanted(Target::Posts, &["page"], "bread"))
            .await
            .unwrap()
            .is_empty()
    );
    let all = Wanted {
        limit: Some(1),
        ..wanted(Target::Posts, &[], "")
    };
    let (one, more) = content.pointable(&admin, &all).await.unwrap();
    assert!(one.len() == 1 && more);
    // Terms, of the taxonomies and in the language that are asked for.
    assert_eq!(
        found(&ada, wanted(Target::Terms, &[], "Foo")).await.unwrap(),
        ["food", "foolish"]
    );
    assert_eq!(
        found(&ada, wanted(Target::Terms, &["category"], "")).await.unwrap(),
        ["food"]
    );
    let norwegian = Wanted {
        language: Some(tag("nb")),
        ..wanted(Target::Terms, &[], "")
    };
    assert!(found(&ada, norwegian).await.unwrap().is_empty());
    // Everybody who writes is known to the others. Those who only read are known to who may see the list.
    let writers = ["administrator", "author", "author"];
    assert_eq!(found(&ada, wanted(Target::Users, &[], "")).await.unwrap(), writers);
    assert_eq!(
        found(&admin, wanted(Target::Users, &[], "scrib")).await.unwrap(),
        ["subscriber"]
    );

    // What is pointed at already has a name, or is there without one, or is gone.
    let nobody = office.world().id();
    let ask = async |by: &Caller, to: Target, ids: &[Id]| {
        let mut names = names(&content.pointed_at(by, to, ids.iter().copied().collect()).await.unwrap());
        names.sort();
        names
    };
    assert_eq!(
        ask(&ada, Target::Posts, &[rye.id, secret.id, nobody]).await,
        ["Rye bread", "hidden"]
    );
    assert_eq!(ask(&ada, Target::Terms, &[food, nobody]).await, ["food"]);
    assert_eq!(
        ask(&ada, Target::Users, &[ben.user, reader.user, nobody]).await,
        ["author", "hidden"]
    );
    assert_eq!(ask(&admin, Target::Users, &[reader.user]).await, ["subscriber"]);

    // An AI tool finds what its person finds, if it may read. Who writes nothing here finds nothing.
    let tool = ai(&ada, "one", Permissions::default());
    assert_eq!(
        found(&tool, wanted(Target::Posts, &[], "bread")).await.unwrap(),
        ["Rye bread"]
    );
    assert_eq!(ask(&tool, Target::Posts, &[secret.id]).await, ["hidden"]);
    let blind = Permissions {
        read: false,
        ..EVERYTHING
    };
    for by in [reader, ai(&admin, "two", blind)] {
        for to in [Target::Posts, Target::Terms, Target::Users] {
            let asked = content.pointable(&by, &wanted(to, &[], "")).await;
            assert!(matches!(asked, Err(Error::Refused(_))), "{asked:?}");
            let called = content.pointed_at(&by, to, [rye.id].into()).await;
            assert!(matches!(called, Err(Error::Refused(_))), "{called:?}");
        }
    }
}

/// What is in every kind of field reaches visitors through the design that is made for the type, and only what they may see.
pub async fn every_field_is_shown_to_visitors<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let making = Making {
        by: office.person("administrator").await,
        office: &office,
    };
    let field = |json: Json| json!({ "do": "add_field", "field": json });
    let start = edits(&json!([
        field(json!({ "type": "text", "label": "Place" })),
        field(json!({ "type": "true_false", "label": "Sold out" })),
        field(json!({ "type": "text", "label": "Why", "show_when": { "field": "sold_out", "is": [true] } })),
        field(json!({ "type": "group", "label": "Hotel", "fields": [{ "type": "text", "label": "Street" }] })),
        field(json!({ "type": "group", "label": "Parking", "fields": [{ "type": "text", "label": "Fee" }] })),
        field(json!({ "type": "rich_text", "label": "Story" })),
        field(json!({ "type": "relation", "label": "Before it", "to": "posts" })),
        field(json!({ "type": "relation", "label": "Similar", "to": "posts", "multiple": true })),
        field(json!({ "type": "relation", "label": "Guide", "to": "users" })),
        field(json!({ "type": "repeater", "label": "Days", "fields": [
            { "type": "text", "label": "Title" },
            { "type": "repeater", "label": "Stops", "fields": [{ "type": "text", "label": "Stop" }] },
        ] })),
        field(json!({ "type": "flexible_content", "label": "Parts", "layouts": [
            { "label": "Quote", "fields": [{ "type": "text", "label": "Words" }] },
            { "label": "Tip", "fields": [{ "type": "text", "label": "Advice" }] },
        ] })),
    ]));
    making.types().begin(&making.by, "Trips", &start).await.unwrap();
    making.publish("trips").await.unwrap();
    let secret = making.entry("trips", json!({})).await.unwrap();
    let other = making.entry("trips", json!({})).await.unwrap();
    office
        .content()
        .publish(&making.by, other.id, other.version)
        .await
        .unwrap();
    let new = json!({
        "place": "Bergen", "sold_out": false, "why": "Nobody sees this", "hotel": { "street": "Bryggen 1" },
        "story": "<paragraph>By <b>boat</b></paragraph>", "before_it": secret.id.to_string(),
        "similar": [secret.id.to_string(), other.id.to_string()], "guide": making.by.user.to_string(),
        "days": [
            { "title": "There", "stops": [{ "stop": "Voss" }, { "stop": "Flåm" }] },
            { "title": "Back", "stops": [] },
        ],
        "parts": [{ "layout": "tip", "advice": "Bring a coat" }, { "layout": "quote", "words": "Lovely" }],
    });
    let trip = making.entry("trips", new).await.unwrap();
    let trip = office
        .content()
        .publish(&making.by, trip.id, trip.version)
        .await
        .unwrap();

    let elements = Elements::built_in();
    let fields = fields::of_each(storage, &[Location::PostType("trips".into())])
        .await
        .unwrap();
    let page = design_of_one(&fields[0].offers(), &elements, office.world()).unwrap();
    let shown = async || {
        let visitors = Visitors::new(storage, elements.clone()).await.unwrap().unwrap();
        let wording = Wording {
            day: &|_| None,
            date: &|date| Some(date.to_owned()),
            number: &|number| number.to_string(),
            yes: &|yes| yes.to_string(),
            link: &str::to_owned,
        };
        let wanted = Shows {
            tag: &tag("en"),
            about: Some(&trip.post),
            address: None,
            pages: vec![&page],
            lists: None,
            all: false,
            after: None,
            here: "/",
            wording,
        };
        let (given, pictures) = visitors.given(&wanted).await.unwrap();
        // The program in the browser is told the same.
        assert_eq!(Given::from_json(&given.to_json()), given);
        let look = Look {
            given: &given,
            ..Look::plain(&pictures)
        };
        (page.to_html(&look), visitors.address(&trip.post).await.unwrap())
    };
    let (html, address) = shown().await;
    for there in [
        "Place: Bergen",
        "Hotel</h2>",
        "Street: Bryggen 1",
        "<p>By <strong>boat</strong></p>",
        "Guide: administrator",
        "<li><h3>There</h3>",
        "<li><p>Voss</p></li><li><p>Flåm</p></li>",
        "<li><h3>Back</h3></li>",
        "<li><p>Bring a coat</p></li><li><p>Lovely</p></li>",
        "<li><p><a class=\"goes\" href=\"/trips/one\">One</a></p></li></ul>",
    ] {
        assert!(html.contains(there), "{there} is in {html}");
    }
    // A no says nothing here, and neither does a field that nobody is asked about, or something that isn't published.
    // The name of a group is there when something in it is.
    for gone in ["Sold out", "Parking", "Nobody sees this", "Before it"] {
        assert!(!html.contains(gone), "{gone} isn't in {html}");
    }
    assert!(address.is_some());

    // Without pages of their own they are still there, and nothing leads to them.
    let inside = json!([{ "do": "set_type", "only_inside": true }]);
    assert!(making.change("trips", inside).await.unwrap().details.only_inside);
    making.publish("trips").await.unwrap();
    let (html, address) = shown().await;
    assert!(html.contains("<li><p>One</p></li>") && address.is_none(), "{html}");
}
