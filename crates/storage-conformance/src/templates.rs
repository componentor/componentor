//! The cases about templates (record 0005, decisions 12, 22 and 23): what is around the pages, for whom, and who may change it.

use componentor_core::access::{Action, Caller, Permissions};
use std::collections::BTreeSet;

use componentor_core::content::template::{self, Part, Spot};
use componentor_core::content::{Post, PostStatus, post_type};
use componentor_core::operations::{EntryView, Find, NewEntry};
use componentor_core::page::{Elements, EntryList, Order, Value, Which};
use componentor_core::ports::Storage;
use componentor_core::schema::Location;
use componentor_core::visitors::{Parts, Visitors, Wanted, Wording};
use componentor_core::{Error, Id, Result};
use serde_json::{Value as Json, json};

use crate::languages::tag;
use crate::library::is_refused;
use crate::operations::{EVERYTHING, Office, ai, paragraph};

/// A template with one paragraph, in a language.
async fn make<S: Storage>(
    office: &Office<'_, S>,
    by: &Caller,
    part: Part,
    text: &str,
    language: Option<(&str, Id)>,
) -> Result<EntryView> {
    let new = NewEntry {
        post_type: template::TYPE.into(),
        title: "Ours".into(),
        language: language.map(|(name, _)| tag(name)),
        translation_of: language.map(|(_, original)| original),
        fields: [(template::PART.to_owned(), part.as_str().into())]
            .into_iter()
            .collect(),
        content: Some(json!({ "root": [paragraph(text)] })),
        ..NewEntry::default()
    };
    office.content().create(by, &new).await
}

async fn publish<S: Storage>(office: &Office<'_, S>, by: &Caller, entry: &EntryView) -> EntryView {
    office.world().pass(1);
    let published = office.content().publish(by, entry.id, entry.version).await;
    published.expect("it's published")
}

async fn around<S: Storage>(storage: &S, language: &str) -> Parts {
    let visitors = Visitors::new(storage, Elements::built_in()).await.unwrap();
    visitors
        .expect("there's a language")
        .parts(&tag(language), &Spot::Front)
        .await
        .unwrap()
}

/// What visitors get around a page: the text of the header and of the footer.
async fn texts<S: Storage>(storage: &S, language: &str) -> [Option<String>; 2] {
    let parts = around(storage, language).await;
    [Part::Header, Part::Footer].map(|part| {
        let shown = parts.get(part)?;
        let text = shown.page.to_json()["root"][0]["props"]["text"].clone();
        Some(text.as_str().unwrap_or_default().to_owned())
    })
}

fn some(header: Option<&str>, footer: Option<&str>) -> [Option<String>; 2] {
    [header, footer].map(|text| text.map(str::to_owned))
}

/// Drafts are nobody else's business, and a template is there for everybody at once and gone again at once.
pub async fn a_header_is_around_every_page_when_it_is_published<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let ada = office.person("administrator").await;
    assert_eq!(around(storage, "en").await, Parts::default());

    let first = make(&office, &ada, Part::Header, "First", None).await.unwrap();
    assert_eq!(texts(storage, "en").await, some(None, None), "it's a draft");
    let first = publish(&office, &ada, &first).await;
    assert_eq!(texts(storage, "en").await, some(Some("First"), None));

    let edits = json!([{ "do": "replace_text", "block": crate::operations::block(&first, 0), "text": "Newer" }]);
    let edited = office.edit(&ada, &first, edits).await.unwrap().entry;
    assert_eq!(texts(storage, "en").await, some(Some("First"), None));
    let first = publish(&office, &ada, &edited).await;
    assert_eq!(texts(storage, "en").await, some(Some("Newer"), None));

    // Of several, the one that was published last.
    let second = make(&office, &ada, Part::Header, "Second", None).await.unwrap();
    publish(&office, &ada, &second).await;
    let footer = make(&office, &ada, Part::Footer, "Below", None).await.unwrap();
    publish(&office, &ada, &footer).await;
    assert_eq!(texts(storage, "en").await, some(Some("Second"), Some("Below")));
    let all = Find {
        post_type: template::TYPE.into(),
        ..Find::default()
    };
    let found = office.content().list(&ada, &all).await.unwrap().entries;
    let posts: Vec<Post> = found.into_iter().map(|entry| entry.post).collect();
    for (part, id) in [(Part::Header, second.id), (Part::Footer, footer.id)] {
        let seen = template::seen(&posts, part, &[(Spot::Front, tag("en"))], &tag("en"));
        assert_eq!(seen.into_values().collect::<Vec<_>>(), [id]);
    }

    office.content().unpublish(&ada, second.id).await.unwrap();
    assert_eq!(texts(storage, "en").await, some(Some("Newer"), Some("Below")));
    office.content().trash(&ada, first.id).await.unwrap();
    assert_eq!(texts(storage, "en").await, some(None, Some("Below")));
    let back = office.content().restore(&ada, first.id).await.unwrap();
    assert_eq!(
        texts(storage, "en").await,
        some(None, Some("Below")),
        "it's a draft again"
    );
    publish(&office, &ada, &back).await;
    assert_eq!(texts(storage, "en").await, some(Some("Newer"), Some("Below")));
}

/// A page has the header in its own language, and otherwise that of the main one.
pub async fn a_template_speaks_the_language_of_the_page<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    office.site.speak(&["nb", "de"]).await;
    let ada = office.person("administrator").await;
    let english = make(&office, &ada, Part::Header, "Hello", None).await.unwrap();
    let english = publish(&office, &ada, &english).await;
    for language in ["en", "nb", "de"] {
        assert_eq!(texts(storage, language).await, some(Some("Hello"), None), "{language}");
    }
    let norwegian = make(&office, &ada, Part::Header, "Hei", Some(("nb", english.id)))
        .await
        .unwrap();
    assert_eq!(texts(storage, "nb").await, some(Some("Hello"), None), "it's a draft");
    publish(&office, &ada, &norwegian).await;
    assert_eq!(texts(storage, "nb").await, some(Some("Hei"), None));
    assert_eq!(texts(storage, "de").await, some(Some("Hello"), None));

    // One that was published later counts in every language, also where the older one has a version of its own.
    let later = make(&office, &ada, Part::Header, "Later", None).await.unwrap();
    publish(&office, &ada, &later).await;
    for language in ["en", "nb", "de"] {
        assert_eq!(texts(storage, language).await, some(Some("Later"), None), "{language}");
    }
}

/// A template changes how the whole site looks, so it takes the same right as the design does.
pub async fn templates_are_for_those_who_change_the_design<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let ada = office.person("administrator").await;
    let editor = office.person("editor").await;
    let header = make(&office, &ada, Part::Header, "Hello", None).await.unwrap();
    is_refused(make(&office, &editor, Part::Footer, "Mine", None).await, Action::Create);
    let header = publish(&office, &ada, &header).await;
    is_refused(content.get(&editor, header.id).await, Action::Read);
    is_refused(
        content.publish(&editor, header.id, header.version).await,
        Action::Publish,
    );
    is_refused(content.trash(&editor, header.id).await, Action::Trash);
    // Nobody finds out from a list what they may not read.
    let find = Find {
        post_type: template::TYPE.into(),
        ..Find::default()
    };
    if let Ok(found) = content.list(&editor, &find).await {
        assert!(found.entries.is_empty());
    }
    // An AI tool needs a permission of its own, and gets no further than its person with it.
    let without = Permissions {
        templates: false,
        plugins: false,
        ..EVERYTHING
    };
    let tool = ai(&ada, "one", without);
    is_refused(
        make(&office, &tool, Part::Footer, "By a tool", None).await,
        Action::Create,
    );
    is_refused(content.get(&tool, header.id).await, Action::Read);
    is_refused(content.trash(&tool, header.id).await, Action::Trash);
    assert!(content.site(&tool).await.unwrap().templates.is_none());
    let of_editor = ai(&editor, "two", EVERYTHING);
    is_refused(
        make(&office, &of_editor, Part::Footer, "By a tool", None).await,
        Action::Create,
    );
    assert!(content.site(&of_editor).await.unwrap().templates.is_none());
    let tool = ai(&ada, "three", EVERYTHING);
    assert!(content.site(&tool).await.unwrap().templates.is_some());
    let footer = make(&office, &tool, Part::Footer, "By a tool", None).await.unwrap();
    // Publishing takes the switch of the site too, as for everything else.
    is_refused(content.publish(&tool, footer.id, footer.version).await, Action::Publish);
    is_refused(content.trash(&tool, header.id).await, Action::Trash);
    assert_eq!(texts(storage, "en").await, some(Some("Hello"), None));
}

/// It has no address, no type that people see, and it says what it's for.
pub async fn a_template_is_nothing_by_itself<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let ada = office.person("administrator").await;
    let header = make(&office, &ada, Part::Header, "Hello", None).await.unwrap();
    let header = publish(&office, &ada, &header).await;
    assert_eq!(header.post.status, PostStatus::Publish);
    let visitors = Visitors::new(storage, Elements::built_in()).await.unwrap().unwrap();
    assert_eq!(visitors.address(&header.post).await.unwrap(), None);
    let slug = header.post.slug.clone();
    for parts in [vec![slug.clone()], vec![template::TYPE.to_owned(), slug]] {
        assert!(matches!(visitors.at(&parts).await, Err(Error::NotFound)), "{parts:?}");
    }
    assert!(!visitors.has_pages(&tag("en")).await.unwrap());
    let types = post_type::list(storage).await.unwrap();
    let hidden: Vec<_> = types.iter().filter(|ty| ty.hidden).map(|ty| ty.name.as_str()).collect();
    assert_eq!(hidden, [template::TYPE]);

    for fields in [json!({}), json!({ "part": "sidebar" })] {
        let new = NewEntry {
            post_type: template::TYPE.into(),
            title: "Ours".into(),
            fields: match fields {
                Json::Object(fields) => fields,
                _ => unreachable!(),
            },
            ..NewEntry::default()
        };
        let made = office.content().create(&ada, &new).await;
        let published = match made {
            Ok(entry) => office.content().publish(&ada, entry.id, entry.version).await,
            Err(error) => Err(error),
        };
        assert!(matches!(published, Err(Error::Fields(_))), "{published:?}");
    }
}

/// The titles in a list, on the page of `about`, and where the older ones begin.
async fn listed<S: Storage>(
    storage: &S,
    list: &EntryList,
    about: Option<&Post>,
    after: Option<&str>,
) -> (Vec<String>, Option<String>) {
    let visitors = Visitors::new(storage, Elements::built_in()).await.unwrap().unwrap();
    let wanted = Wanted {
        tag: &tag("en"),
        about,
        address: None,
        pages: Vec::new(),
        lists: Some(vec![list.clone()]),
        all: true,
        after,
        here: "/",
        wording: Wording {
            day: &|at| Some(at.unix_millis().to_string()),
            date: &|date| Some(date.to_owned()),
            number: &|number| number.to_string(),
            yes: &|yes| yes.to_string(),
            link: &str::to_owned,
        },
    };
    let (given, _) = visitors.given(&wanted).await.unwrap();
    let listed = &given.lists[&list.key()];
    let title = |name: &Value| match name {
        Value::Text(text) => text.clone(),
        other => panic!("{other:?}"),
    };
    let titles = listed
        .entries
        .iter()
        .map(|entry| title(&entry.0["entry.title"]))
        .collect();
    let older = listed.older.as_deref().and_then(|link| link.split_once("?older="));
    (titles, older.map(|(_, place)| place.to_owned()))
}

/// A list has what visitors can see, in the order that somebody chose, and nothing else.
pub async fn a_list_has_only_what_visitors_can_see<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    office.site.speak(&["nb"]).await;
    let fields = json!([{ "name": "price", "type": "number", "whole": true }, { "name": "kind", "type": "text" }]);
    office
        .site
        .define("bread", Location::PostType("post".into()), fields)
        .await;
    let ada = office.person("administrator").await;
    let bo = office.person("administrator").await;
    let write = async |by: &Caller, ty: &str, title: &str, price: u32, parent: Option<Id>, language: &str| {
        let fields = json!({ "price": price, "kind": "rye" });
        let new = NewEntry {
            post_type: ty.into(),
            title: title.into(),
            parent,
            language: Some(tag(language)),
            fields: fields.as_object().filter(|_| ty == "post").cloned().unwrap_or_default(),
            ..NewEntry::default()
        };
        office.content().create(by, &new).await.unwrap()
    };
    let mut posts = Vec::new();
    for (by, title, price) in [
        (&ada, "Buns", 10),
        (&bo, "Cake", 20),
        (&ada, "Apple pie", 20),
        (&bo, "Dough", 5),
    ] {
        let entry = write(by, "post", title, price, None, "en").await;
        posts.push(publish(&office, by, &entry).await);
    }
    write(&ada, "post", "A draft", 20, None, "en").await;
    let other = write(&ada, "post", "Boller", 20, None, "nb").await;
    publish(&office, &ada, &other).await;
    let gone = write(&ada, "post", "Gone", 20, None, "en").await;
    let gone = publish(&office, &ada, &gone).await;
    office.content().trash(&ada, gone.id).await.unwrap();

    let all = EntryList {
        ty: "post".into(),
        which: Which::All,
        field: None,
        order: Order::Newest,
        number: 10,
        has_more: false,
    };
    let titles = async |list: EntryList, about: Option<&Post>| listed(storage, &list, about, None).await.0;
    assert_eq!(titles(all.clone(), None).await, ["Dough", "Apple pie", "Cake", "Buns"]);
    let by_name = EntryList {
        order: Order::Name,
        ..all.clone()
    };
    assert_eq!(titles(by_name, None).await, ["Apple pie", "Buns", "Cake", "Dough"]);
    let oldest = EntryList {
        order: Order::Oldest,
        number: 2,
        ..all.clone()
    };
    assert_eq!(titles(oldest, None).await, ["Buns", "Cake"]);
    let same = EntryList {
        which: Which::SameAuthor,
        ..all.clone()
    };
    assert_eq!(
        titles(same.clone(), Some(&posts[0].post)).await,
        ["Apple pie"],
        "never the one it's on"
    );
    assert!(titles(same, None).await.is_empty(), "there's no author of a front page");
    for (name, is, titled) in [
        ("price", "20", vec!["Apple pie", "Cake"]),
        ("price", "many", vec![]),
        ("color", "red", vec![]),
    ] {
        let by_field = EntryList {
            field: Some((name.into(), is.into())),
            ..all.clone()
        };
        assert_eq!(titles(by_field, None).await, titled, "{name} {is}");
    }
    for ty in [template::TYPE, "nothing"] {
        assert!(
            titles(
                EntryList {
                    ty: ty.into(),
                    ..all.clone()
                },
                None
            )
            .await
            .is_empty(),
            "{ty}"
        );
    }

    // One page after the other, without any twice.
    let few = EntryList {
        number: 3,
        has_more: true,
        ..all.clone()
    };
    let (first, older) = listed(storage, &few, None, None).await;
    let (second, last) = listed(storage, &few, None, older.as_deref()).await;
    assert_eq!([first, second].concat(), ["Dough", "Apple pie", "Cake", "Buns"]);
    assert_eq!(last, None);

    let about = write(&ada, "page", "About", 0, None, "en").await;
    let about = publish(&office, &ada, &about).await;
    let under = write(&ada, "page", "History", 0, Some(about.id), "en").await;
    publish(&office, &ada, &under).await;
    let pages = EntryList {
        ty: "page".into(),
        which: Which::Under,
        order: Order::Own,
        ..all
    };
    assert_eq!(titles(pages, Some(&about.post)).await, ["History"]);
}

/// The rules say where a template is. What says more counts first, and a rule names an entry in all of its languages.
pub async fn a_template_is_where_its_rules_say<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let ada = office.person("administrator").await;
    let about = NewEntry {
        post_type: "page".into(),
        title: "About".into(),
        ..NewEntry::default()
    };
    let about = office.content().create(&ada, &about).await.unwrap();
    let about = publish(&office, &ada, &about).await;
    let group = about.post.translation_group;
    let rule = |what: &str, of: &str| json!([{ "does": "show", "what": what, "of": of }]);
    for (text, rules) in [
        ("One", rule("entry", &group.to_string())),
        ("Pages", rule("type", "page")),
        ("All", json!([])),
    ] {
        let entry = make(&office, &ada, Part::Header, text, None).await.unwrap();
        let edits = json!([{ "do": "set_field", "field": template::WHERE, "value": rules }]);
        let entry = office.edit(&ada, &entry, edits).await.unwrap().entry;
        publish(&office, &ada, &entry).await;
    }
    let visitors = Visitors::new(storage, Elements::built_in()).await.unwrap().unwrap();
    let page = |group| Spot::Entry("page".into(), group);
    for (spot, sees) in [
        (page(Some(group)), "One"),
        (page(None), "Pages"),
        (Spot::Entry("post".into(), None), "All"),
        (Spot::NotFound, "All"),
    ] {
        let parts = visitors.parts(&tag("en"), &spot).await.unwrap();
        let text = parts.header.unwrap().page.to_json()["root"][0]["props"]["text"].clone();
        assert_eq!(text, sees, "{spot:?}");
    }
    let named = visitors.named(BTreeSet::from([group]), &tag("en")).await.unwrap();
    assert_eq!(named[&group], ("page".to_owned(), "About".to_owned()));
}
