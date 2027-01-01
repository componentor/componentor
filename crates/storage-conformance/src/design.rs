//! The cases about what a site has got itself for its look (record 0005, decisions 40 and 42): CSS that people write, and fonts.

use componentor_core::access::{Action, Caller, Permissions};
use componentor_core::design::FontFile;
use componentor_core::operations::{Designs, EntryView, FontRemoved, NewEntry, NewFont};
use componentor_core::ports::Storage;
use componentor_core::{Error, Result};
use serde_json::{Value as Json, json};

use crate::library::{Rooms, is_refused};
use crate::operations::{EVERYTHING, Office, ai, block};

const RED: &str = "color: red;";

fn css(text: &str) -> Json {
    json!({ "type": "core/spacer", "style": { "css": text } })
}

fn put(block: Json) -> Json {
    json!([{ "do": "insert", "block": block, "at": { "end_of": null } }])
}

fn of_block(entry: &EntryView, index: usize, text: Option<&str>) -> Json {
    json!([{ "do": "set_style", "block": block(entry, index), "style": { "css": text } }])
}

/// The CSS of each element at the top.
fn written(entry: &EntryView) -> Vec<Option<&str>> {
    entry
        .page
        .root()
        .iter()
        .map(componentor_core::page::Element::css)
        .collect()
}

/// Decision 40: administrators write CSS, however they ask. Others can move it, copy it and take it away, and bring back what
/// somebody else wrote in the same entry.
pub async fn administrators_write_css<S: Storage>(storage: &S) {
    let office = Office::open(storage).await;
    let content = office.content();
    let (ada, ben) = (office.person("administrator").await, office.person("editor").await);
    let start = office.post(&ada, "Bread", &["Fresh"]).await;

    for text in [RED, "&:hover { top: 0; }"] {
        is_refused(office.edit(&ben, &start, put(css(text))).await, Action::WriteCss);
        is_refused(
            office.edit(&ben, &start, of_block(&start, 0, Some(text))).await,
            Action::WriteCss,
        );
    }
    let page = json!({ "type": "core/css", "style": { "css": "header { top: 0; }" } });
    is_refused(office.edit(&ben, &start, put(page.clone())).await, Action::WriteCss);
    let new = NewEntry {
        post_type: "post".into(),
        content: Some(json!({ "root": [css(RED)] })),
        ..NewEntry::default()
    };
    is_refused(content.create(&ben, &new).await, Action::WriteCss);
    is_refused(
        content
            .edit_as_text(&ben, start.id, start.version, "<spacer css=\"color: red\"/>")
            .await,
        Action::WriteCss,
    );
    // Names of their own only point at what somebody else wrote.
    let named = json!([{ "do": "set_style", "block": block(&start, 0), "style": { "class": "card" } }]);
    let named = office.edit(&ben, &start, named).await.unwrap().entry;

    let edited = office
        .edit(&ada, &named, of_block(&named, 0, Some(RED)))
        .await
        .unwrap()
        .entry;
    let copy = json!([{ "do": "duplicate", "block": block(&edited, 0) }]);
    let copied = office.edit(&ben, &edited, copy).await.unwrap().entry;
    assert_eq!(written(&copied), [Some(RED), Some(RED)]);
    is_refused(
        office
            .edit(&ben, &copied, of_block(&copied, 0, Some("color: blue;")))
            .await,
        Action::WriteCss,
    );
    // What is for one element isn't for the whole page.
    let whole = json!({ "type": "core/css", "style": { "css": RED } });
    let whole = office.edit(&ben, &copied, put(whole)).await;
    assert!(whole.is_err(), "{whole:?}");
    let gone = json!([
        { "do": "remove", "block": block(&copied, 0) }, { "do": "remove", "block": block(&copied, 1) },
    ]);
    let gone = office.edit(&ben, &copied, gone).await.unwrap().entry;
    assert_eq!(written(&gone), []);
    let back = office.edit(&ben, &gone, put(css(RED))).await.unwrap().entry;
    assert_eq!(written(&back), [Some(RED)]);
    // Of another entry it's something new.
    let other = office.post(&ben, "Buns", &["Sweet"]).await;
    is_refused(office.edit(&ben, &other, put(css(RED))).await, Action::WriteCss);

    // What is wrong is said with its place, and nothing is written.
    let before = office.written().await;
    let wrong = office.edit(&ada, &back, put(css("color: red;\ntop 0;"))).await;
    let Err(Error::Invalid(says)) = wrong else {
        panic!("{wrong:?}")
    };
    assert!(says.contains("line 2, character 1"), "{says}");
    assert_eq!(office.written().await, before);

    // An AI tool takes the permission too, and an administrator behind it.
    let usual = ai(&ada, "connection-1", Permissions::default());
    is_refused(office.edit(&usual, &back, put(css("top: 0;"))).await, Action::WriteCss);
    let given = |person: &Caller| {
        ai(
            person,
            "connection-1",
            Permissions {
                css: true,
                ..Permissions::default()
            },
        )
    };
    is_refused(
        office.edit(&given(&ben), &back, put(css("top: 0;"))).await,
        Action::WriteCss,
    );
    let done = office
        .edit(&given(&ada), &back, put(css("top: 0;")))
        .await
        .unwrap()
        .entry;
    assert_eq!(written(&done), [Some(RED), Some("top: 0;")]);
}

/// The CSS of the site is in its design, and visitors see a change at once.
pub async fn the_site_has_css_of_its_own<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let designs = Designs::new(storage, rooms.world());
    let (ada, ben) = (rooms.person("administrator").await, rooms.person("editor").await);
    let picture = rooms.upload(&ada, "bread.jpg", 1).await.picture.id;
    let text = format!(".card {{ background: url(\"picture:{picture}\"); }}");
    let change = json!({ "css": text });
    is_refused(designs.change(&ben, 0, &change).await, Action::ChangeSiteCss);

    let tool = |may: Permissions| ai(&ada, "connection-1", may);
    is_refused(
        designs.change(&tool(EVERYTHING), 0, &change).await,
        Action::ChangeSiteCss,
    );
    rooms.office.let_ai_publish().await;
    for may in [
        Permissions {
            css: false,
            ..EVERYTHING
        },
        Permissions {
            publish: false,
            ..EVERYTHING
        },
    ] {
        is_refused(designs.change(&tool(may), 0, &change).await, Action::ChangeSiteCss);
    }
    let by_tool = designs.change(&tool(EVERYTHING), 0, &change).await.unwrap();
    assert_eq!(by_tool.design.css(), text);
    // The rest of the design is for people, also together with CSS.
    let both = json!({ "css": "", "color": { "accent": { "light": "#111111", "dark": "#eeeeee" } } });
    is_refused(
        designs.change(&tool(EVERYTHING), by_tool.version, &both).await,
        Action::ChangeDesign,
    );
    assert!(matches!(designs.change(&ada, 0, &both).await, Err(Error::ReadAgain(_))));
    let wrong = designs
        .change(&ada, by_tool.version, &json!({ "css": "a {\n top: 0; }}" }))
        .await;
    assert!(
        matches!(&wrong, Err(Error::Invalid(says)) if says.contains("line 2, character 11")),
        "{wrong:?}"
    );
    assert_eq!(designs.get(&ben).await.unwrap().to_json()["css"], text);

    let used = rooms.library().used_in(&ada, &[picture]).await.unwrap();
    assert_eq!(used.design, ["css"]);
    // Visitors see it, so a tool that can't publish leaves it there.
    let quiet = tool(Permissions {
        publish: false,
        ..EVERYTHING
    });
    is_refused(rooms.library().trash(&quiet, picture).await, Action::TrashPicture);
    designs
        .change(&ada, by_tool.version, &json!({ "css": null }))
        .await
        .unwrap();
    assert!(rooms.library().used_in(&ada, &[picture]).await.unwrap().is_empty());
}

/// A file with one weight, kept as the server keeps it.
async fn font<S: Storage>(rooms: &Rooms<'_, S>, name: &str, hash: u64, weight: u16) -> NewFont {
    let hash = format!("{hash:016x}");
    let file = FontFile {
        key: rooms.keep_font(&format!("{hash}.woff2")).await,
        hash,
        bytes: 20_000,
        weight: (weight, weight),
        is_italic: false,
        slant: None,
        stretch: None,
        axes: Vec::new(),
        ascent: 1.0,
        descent: 0.25,
        gap: 0.0,
        width: 0.5,
        covers: vec![(0x20, 0x7e)],
    };
    NewFont {
        name: name.into(),
        like: "sans".into(),
        file,
    }
}

/// Decision 42: who brings fonts and deletes them, where one is used, and that its file is there for as long as the font is.
pub async fn a_site_has_fonts_of_its_own<S: Storage>(storage: &S) {
    let rooms = Rooms::open(storage).await;
    let office = &rooms.office;
    let designs = Designs::new(storage, rooms.world());
    let (ada, ben) = (office.person("administrator").await, office.person("editor").await);
    let regular = font(&rooms, "Nunito Sans", 1, 400).await;
    let bold = font(&rooms, "Nunito Sans", 2, 700).await;
    is_refused(
        designs.add_fonts(&ben, std::slice::from_ref(&regular)).await,
        Action::AddFont,
    );
    let usual = ai(&ada, "connection-1", Permissions::default());
    is_refused(designs.may_add_fonts(&usual).await, Action::AddFont);

    let tool = ai(
        &ada,
        "connection-1",
        Permissions {
            upload: true,
            ..Permissions::default()
        },
    );
    let (view, names) = designs
        .add_fonts(&tool, &[regular.clone(), bold.clone()])
        .await
        .unwrap();
    assert_eq!(names, ["nunito-sans", "nunito-sans"]);
    let seen = view.to_json();
    assert_eq!(seen["fonts"][0]["files"].as_array().map(Vec::len), Some(2));
    assert!(rooms.is_kept(&regular.file.key).await && rooms.is_kept(&bold.file.key).await);
    // The same file again changes nothing, and the new copy of it is nobody's.
    let again = font(&rooms, "Nunito Sans", 1, 400).await;
    let (same, _) = designs.add_fonts(&ada, std::slice::from_ref(&again)).await.unwrap();
    assert_eq!(same.design, view.design);
    assert!(!rooms.is_kept(&again.file.key).await && rooms.is_kept(&regular.file.key).await);

    // It's used by the design, by an element that has chosen it, and by CSS.
    let change = json!({ "font": { "heading": "nunito-sans" }, "css": "a { font-family: \"Nunito Sans\"; }" });
    let version = designs.change(&ada, same.version, &change).await.unwrap().version;
    let chosen = office.post(&ben, "Chosen", &["Fresh"]).await;
    let choose = json!([{
        "do": "set_style", "block": block(&chosen, 0), "style": { "base": { "font": "font.nunito-sans" } },
    }]);
    office.edit(&ben, &chosen, choose).await.unwrap();
    let in_css = office.post(&ada, "In CSS", &["Fresh"]).await;
    let write = of_block(&in_css, 0, Some("font-family: var(--font-nunito-sans);"));
    office.edit(&ada, &in_css, write).await.unwrap();
    office.post(&ada, "Neither", &["Nunito Sans"]).await;

    is_refused(
        designs.remove_font(&tool, "nunito-sans", None, true).await,
        Action::DeleteFont,
    );
    is_refused(
        designs.remove_font(&ben, "nunito-sans", None, true).await,
        Action::DeleteFont,
    );
    let Ok(FontRemoved::IsUsed(uses)) = designs.remove_font(&ada, "nunito-sans", None, false).await else {
        panic!("it's used")
    };
    assert_eq!(uses, designs.font_uses(&ada, "nunito-sans").await.unwrap());
    assert_eq!(uses.design, ["font.heading", "css"]);
    let mut titles: Vec<_> = uses.entries.iter().map(|used| used.title.as_str()).collect();
    titles.sort_unstable();
    assert_eq!((titles, uses.others), (vec!["Chosen", "In CSS"], 0));
    assert_eq!(designs.get(&ada).await.unwrap().version, version);

    // One file of it goes without a question, because the words still have it.
    let gone = designs
        .remove_font(&ada, "nunito-sans", Some(&bold.file.hash), false)
        .await;
    assert!(matches!(gone, Ok(FontRemoved::Gone(_))), "{gone:?}");
    assert!(!rooms.is_kept(&bold.file.key).await);
    let Ok(FontRemoved::Gone(view)) = designs.remove_font(&ada, "nunito-sans", None, true).await else {
        panic!("it's gone")
    };
    assert!(view.design.fonts().is_empty() && !rooms.is_kept(&regular.file.key).await);
    assert!(
        view.to_json()["changed"].get("font").is_none(),
        "headings are as they were"
    );
    let missing: Result<_> = designs.remove_font(&ada, "nunito-sans", None, true).await;
    assert_eq!(missing, Err(Error::NotFound));
    // A file that was set aside for too long is gone, and then nothing is written.
    let late = font(&rooms, "Late", 3, 400).await;
    assert!(!rooms.is_kept(&late.file.key).await);
    let late = designs.add_fonts(&ada, &[late]).await;
    assert!(late.is_err(), "{late:?}");
    assert!(designs.get(&ada).await.unwrap().design.fonts().is_empty());
}
