//! Pages that are made of elements: how visitors get them, and that nobody notices when the elements, the page or the
//! design change (record 0001, decision 86).

use app::api::ServerHost;
use base64::prelude::*;
use componentor_core::operations::{Content, EntryEdit, Host as _, NewEntry};
use componentor_core::page::{Elements, Folder};
use componentor_migrations::testing::connect;
use componentor_storage_conformance::operations::Office;
use componentor_store_laravel::LaravelStore;
use laravel::testing::prelude::*;
use serde_json::{Value as Json, json};
use sha2::{Digest as _, Sha256};

use crate::support::*;

/// How many times something changes while people read.
///
/// All the tests may ask MySQL at most a million things (`budget.rs` in `crates/migrations`). Each change is like the one before,
/// so fewer of them show the same.
fn changes() -> usize {
    let is_mysql = std::env::var("DATABASE_URL").is_ok_and(|url| url.starts_with("mysql"));
    if is_mysql { 12 } else { 40 }
}

/// A page as a browser would take it: its look, and the rest. Fails if the browser would refuse its look.
async fn look_at(app: &Application, path: &str) -> (String, String) {
    let page = app.get(path).await;
    page.assert_ok();
    its_look(&page)
}

/// How many pages people get for each change.
const READINGS: usize = 6;

/// Something changes [`changes`] times while people read. They get [`READINGS`] pages for each time, however fast the machine
/// is: whoever reads all the time asks the database for more the slower the changes are.
async fn while_people_read(app: &Application, path: &str, right: impl Fn(&str, &str), change: impl AsyncFnMut(usize)) {
    while_people_read_from([app, app, app], path, right, change).await;
}

/// The same, where each asks a server of its own.
async fn while_people_read_from(
    [one, two, three]: [&Application; 3],
    path: &str,
    right: impl Fn(&str, &str),
    mut change: impl AsyncFnMut(usize),
) {
    let may_read = tokio::sync::Semaphore::new(0);
    let left = std::cell::Cell::new(changes() * READINGS);
    let reader = async |app: &Application| {
        while let Some(rest) = left.get().checked_sub(1) {
            left.set(rest);
            may_read.acquire().await.unwrap().forget();
            let (look, html) = look_at(app, path).await;
            right(&look, &html);
        }
    };
    let changing = async {
        for number in 1..=changes() {
            may_read.add_permits(READINGS);
            change(number).await;
        }
    };
    tokio::join!(reader(one), reader(two), reader(three), changing);
}

/// An element that a plugin could bring. In each version of the plugin it says and looks like another number.
fn card(number: usize) -> Folder {
    let words = "name = Card\ndescription = A card\nsetting-title = Title\n";
    Folder {
        element: json!({
            "type": "acme/card", "version": 1, "group": "layout", "icon": "M4 4h16", "holds": "anything",
            "settings": [{ "name": "title", "type": "text" }],
        })
        .to_string(),
        template: format!("<div class=\"made-{number}\">{{{{ title }}}}{{{{ inside }}}}</div>"),
        style: format!(".acme--card {{ order: {number}; }}"),
        languages: [words.into(), words.into()],
        from: None,
    }
}

fn with_card(number: usize) -> Elements {
    Elements::built_in().with(&[card(number)]).unwrap()
}

/// The look of an edition: another one for each, and never none.
fn spacing(edition: usize) -> String {
    format!("{}px", edition + 1)
}

/// The number after `before`.
fn number_after(text: &str, before: &str) -> Option<usize> {
    let (_, rest) = text.split_once(before)?;
    let digits = rest.find(|letter: char| !letter.is_ascii_digit()).unwrap_or(rest.len());
    rest[..digits].parse().ok()
}

async fn publish(ann: &mut Browser<'_>, title: &str, root: &Json) -> Json {
    let entry = json!({ "title": title, "content": { "root": root } });
    let entry = ann.api("/content/page", entry).await;
    ann.act(&entry, "publish").await
}

#[laravel::test]
async fn the_elements_change_while_people_read(app: Application) {
    let mut ann = ann(&app).await;
    let host = app.resolve::<ServerHost>().await;
    host.replace_elements(with_card(0));
    let root = json!([{ "type": "acme/card", "props": { "title": "Rye" }, "slots": { "default": [
        { "type": "core/paragraph", "props": { "text": "Dark and good" } },
    ] } }]);
    let entry = publish(&mut ann, "Bread", &root).await;
    let right = |look: &str, html: &str| {
        assert!(html.contains("<p>Dark and good</p>"), "{html}");
        // The element is in the page in one of its versions, whole, or its plugin is off.
        let (made, looks) = (number_after(html, "made-"), number_after(look, ".acme--card{order:"));
        assert_eq!(made, looks, "the look of another version, or none");
        assert_eq!(made.is_some(), html.contains("Rye"));
    };
    while_people_read(&app, "/bread", right, async |number| {
        // Every fourth time the plugin is off for a while.
        host.replace_elements(match number % 4 {
            0 => host.elements().without("acme"),
            _ => with_card(number),
        });
        // Until somebody has got a page with this one.
        loop {
            let (_, html) = look_at(&app, "/bread").await;
            if number_after(&html, "made-") == (number % 4 != 0).then_some(number) {
                break;
            }
        }
    })
    .await;

    // Off, and people go on with the rest of the page. Whoever does is told what is missing.
    host.replace_elements(Elements::built_in());
    let id = entry["id"].as_str().unwrap();
    let outline = ann.get(&format!("/api/v1/entries/{id}/outline")).await.json();
    assert_eq!(outline["outline"][0]["missing"], true, "{outline}");
    let inside = outline["outline"][1]["id"].clone();
    ann.get(&format!("/dashboard/entries/{id}/build")).await.assert_ok();
    let edits = json!({ "version": entry["version"], "edits": [
        { "do": "replace_text", "block": inside, "text": "Darker" },
    ] });
    let edited = ann.api(&format!("/entries/{id}/edits"), edits).await["entry"].clone();
    ann.act(&edited, "publish").await;
    let (look, html) = look_at(&app, "/bread").await;
    assert!(html.contains("<p>Darker</p>") && !html.contains("Rye") && !look.contains("acme"));
    // On again, and nothing is lost.
    host.replace_elements(with_card(7));
    let (_, html) = look_at(&app, "/bread").await;
    assert!(
        html.contains("<div class=\"acme--card made-7\">Rye<p>Darker</p></div>"),
        "{html}"
    );
}

#[laravel::test]
async fn a_page_and_the_design_change_while_people_read(app: Application) {
    let mut ann = ann(&app).await;
    let root = |number: usize| {
        json!([{ "id": "sectionone", "type": "core/section", "slots": { "default": [
            { "id": "paragraph1", "type": "core/paragraph", "props": { "text": format!("Edition {number}.") },
              "style": { "base": { "letterSpacing": spacing(number) } } },
        ] } }])
    };
    let mut entry = publish(&mut ann, "Bread", &root(0)).await;
    let at = format!("/entries/{}/edits", entry["id"].as_str().unwrap());
    let right = |look: &str, html: &str| {
        let edition = number_after(html, "Edition ").unwrap();
        let own = format!("{{letter-spacing:{}}}", spacing(edition));
        assert!(look.contains(&own), "edition {edition} with the look of another");
        // Every color comes from one and the same design, in the page and in the browser around it.
        let accent = look.split_once("--color-accent:light-dark(").unwrap().1;
        let page = look.split_once("--color-page:light-dark(").unwrap().1;
        assert_eq!(accent[..7], page[..7]);
        assert!(html.contains(&format!("content=\"{}\"", &page[..7])));
    };
    let design = |version: Json, color: &str| {
        let both = json!({ "light": color, "dark": color });
        // One of them doesn't change in the dark, so it's still written with both.
        let dark = json!({ "light": color, "dark": "#000001" });
        json!({ "version": version, "change": { "color": { "page": dark, "accent": dark, "text": both } } })
    };
    let mut version = ann.api("/design", design(json!(0), "#fffff0")).await["version"].clone();
    while_people_read(&app, "/bread", right, async |number| {
        let edits = json!({ "version": entry["version"], "edits": [
            { "do": "replace_text", "block": "paragraph1", "text": format!("Edition {number}.") },
            { "do": "set_style", "block": "paragraph1",
              "style": { "base": { "letterSpacing": spacing(number) } } },
        ] });
        let edited = ann.api(&at, edits).await["entry"].clone();
        entry = ann.act(&edited, "publish").await;
        let design = ann
            .api("/design", design(version.clone(), &format!("#ffff{number:02x}")))
            .await;
        version = design["version"].clone();
    })
    .await;
    let changes = changes();
    let (look, html) = look_at(&app, "/bread").await;
    assert!(html.contains(&format!("Edition {changes}.")) && look.contains(&format!("#ffff{changes:02x}")));
}

/// Several servers with one database, where one has the next version of a plugin already. Whoever answers gives a whole
/// page, and the newest that is published.
#[tokio::test]
async fn every_server_gives_whole_pages_while_one_is_ahead() {
    with_site(async |url| {
        let storage = LaravelStore::on(connect(url));
        let office = Office::open(&storage).await;
        let folder = tempfile::tempdir().unwrap();
        let start = |number: usize| {
            let app = app::configure().for_testing(folder.path()).with_envs([
                ("APP_KEY", "base64:QUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUE="),
                ("DB_CONNECTION", "default"),
                ("DATABASE_URL", url),
            ]);
            (app.create(), number)
        };
        let servers = [start(1), start(2), start(2)];
        for (app, number) in &servers {
            app.resolve::<ServerHost>().await.replace_elements(with_card(*number));
        }
        // The first of them is where somebody writes.
        let first = &servers[0].0;
        let host = first.resolve::<ServerHost>().await;
        let content = Content::new(&storage, &*host);
        let owner = office.person("administrator").await;
        let edition = |number: usize| {
            json!([
                { "do": "replace_text", "block": "paragraph1", "text": format!("Edition {number}.") },
                { "do": "set_style", "block": "paragraph1",
                  "style": { "base": { "letterSpacing": spacing(number) } } },
            ])
        };
        let root = json!([{ "id": "acmecard01", "type": "acme/card", "version": 1, "props": { "title": "Rye" },
            "slots": { "default": [{ "id": "paragraph1", "type": "core/paragraph", "props": { "text": "" } }] } }]);
        let new = NewEntry {
            post_type: "page".into(),
            title: "Bread".into(),
            content: Some(json!({ "root": root })),
            ..NewEntry::default()
        };
        let mut entry = first.scope(async || content.create(&owner, &new).await).await.unwrap();
        let mut publish = async |number: usize| {
            let edits = EntryEdit::list_from_json(&edition(number)).unwrap();
            let written = first.scope(async || {
                let edited = content.edit(&owner, entry.id, entry.version, &edits).await?;
                content.publish(&owner, entry.id, edited.entry.version).await
            });
            entry = written.await.unwrap();
        };
        publish(0).await;

        let right = |look: &str, html: &str| {
            let made = number_after(html, "made-");
            assert!(made.is_some() && made == number_after(look, ".acme--card{order:"));
            let edition = number_after(html, "Edition ").unwrap();
            assert!(look.contains(&format!("{{letter-spacing:{}}}", spacing(edition))));
        };
        while_people_read_from(
            [0, 1, 2].map(|at: usize| &servers[at].0),
            "/bread",
            right,
            async |number| {
                publish(number).await;
                // Nobody has to wait for one server to hear from another.
                for (app, _) in &servers {
                    let (_, html) = look_at(app, "/bread").await;
                    assert_eq!(number_after(&html, "Edition "), Some(number));
                }
            },
        )
        .await;
    })
    .await;
}

/// A video needs its website, and only the page that has one lets it in.
#[laravel::test]
async fn only_a_page_with_a_video_lets_its_website_in(app: Application) {
    let mut ann = ann(&app).await;
    let video =
        json!([{ "type": "core/video", "props": { "video": "https://vimeo.com/76979871", "title": "A loaf" } }]);
    publish(&mut ann, "Film", &video).await;
    publish(&mut ann, "Bread", &json!([{ "type": "core/divider" }])).await;
    let policy = async |path: &str| {
        let page = app.get(path).await;
        page.header("content-security-policy").unwrap().to_owned()
    };
    let with = policy("/film").await;
    assert!(
        with.ends_with("; frame-src https://player.vimeo.com https://www.youtube-nocookie.com"),
        "{with}"
    );
    assert!(!policy("/bread").await.contains("https:"));
}

#[laravel::test]
async fn a_built_page_goes_from_edge_to_edge_and_has_one_title(app: Application) {
    let mut ann = ann(&app).await;
    let heading = |level| json!({ "type": "core/heading", "props": { "level": level, "text": "Fresh bread" } });
    let section = |inside: Json| json!([{ "type": "core/section", "slots": { "default": [inside] } }]);
    publish(&mut ann, "Own", &section(heading(1))).await;
    publish(&mut ann, "None", &section(heading(2))).await;
    publish(&mut ann, "Text", &json!([heading(2)])).await;
    for (path, is_built, titles) in [
        ("/own", true, "<h1>Fresh bread</h1>"),
        ("/none", true, "<h1>None</h1>"),
        ("/text", false, "<h1>Text</h1>"),
    ] {
        let (_, html) = look_at(&app, path).await;
        assert_eq!(html.contains("<body class=\"is-built\">"), is_built, "{path}");
        assert_eq!(html.matches("<h1").count(), 1, "{path}");
        assert!(html.contains(titles), "{path}: {html}");
    }
}

/// Only someone who may change the look of the site changes the design, and never an AI tool. Everyone who writes
/// can use it.
#[laravel::test]
async fn the_design_is_for_those_who_run_the_site(app: Application) {
    let mut ann = ann(&app).await;
    let mut ben = invited(&mut ann, ("Ben", "ben@example.com"), "author").await;
    let see = |json: &Json| {
        let space = json["tokens"]["space"].as_array().unwrap();
        let eight = space.iter().find(|token| token["name"] == "space.8").unwrap();
        (eight["value"].clone(), json["allowed"].clone())
    };
    let design = ben.get("/api/v1/design").await.json();
    assert_eq!(see(&design), (json!("2rem"), json!(["use_design"])));
    let change = json!({ "version": 0, "change": { "space": { "8": "3rem" } } });
    let (status, _) = ben.try_api("/design", change.clone()).await;
    assert_eq!(status, 403);
    let design = ann.api("/design", change.clone()).await;
    let all = json!([
        "use_design",
        "change_design",
        "write_css",
        "change_site_css",
        "add_font",
        "delete_font"
    ]);
    assert_eq!(see(&design), (json!("3rem"), all));
    // Somebody was first, and what isn't a length is no room.
    let (status, late) = ann.try_api("/design", change).await;
    assert_eq!((status, &late["error"]["code"]), (409, &json!("read_again")), "{late}");
    let wrong = json!({ "version": 1, "change": { "space": { "8": "url(//evil.example)" } } });
    assert_eq!(ann.try_api("/design", wrong).await.0, 422);

    let elements = ben.get("/api/v1/elements?language=nb").await.json();
    assert_eq!(elements["elements"][0]["type"], "core/section");
    assert_eq!(elements["language"], "nb");
    let own = json!({ "title": "x", "content": { "root": [
        { "type": "core/paragraph", "props": { "text": "x" }, "style": { "base": { "color": "color.brand" } } },
    ] } });
    let (status, refused) = ben.try_api("/content/post", own.clone()).await;
    let says = refused["error"]["message"].as_str().unwrap();
    assert!(status == 422 && says.contains("has no `color.brand`"), "{says}");
    let brand = json!({ "light": "#7a4a1f", "dark": "#e0b184" });
    ann.api(
        "/design",
        json!({ "version": 1, "change": { "color": { "brand": brand } } }),
    )
    .await;
    ben.api("/content/post", own).await;
}

/// A style with a name is one for the whole site: an element follows it, and one change is seen on every page.
#[laravel::test]
async fn a_named_style_is_one_look_for_every_page(app: Application) {
    let mut ann = ann(&app).await;
    let mut ben = invited(&mut ann, ("Ben", "ben@example.com"), "author").await;
    let button = |named: &str| json!([{ "type": "core/button", "props": { "text": "Order" }, "style": { "called": "The way in", "named": named } }]);
    let big = |radius: &str| {
        json!({ "styles": { "big": {
            "name": "Big", "for": "core/button", "style": { "base": { "radius": radius } } } } })
    };
    // It has to be there first, and it's only for what it's for.
    let new = |named: &str| json!({ "title": "x", "content": { "root": button(named) } });
    let (status, refused) = ben.try_api("/content/post", new("big")).await;
    let says = refused["error"]["message"].as_str().unwrap();
    assert!(status == 422 && says.contains("no named style `big`"), "{says}");
    let change = json!({ "version": 0, "change": big("radius.full") });
    assert_eq!(ben.try_api("/design", change.clone()).await.0, 403);
    let design = ann.api("/design", change).await;
    assert_eq!(design["styles"]["big"]["name"], "Big");
    let wrong = json!([{ "type": "core/divider", "style": { "named": "big" } }]);
    let wrong = json!({ "title": "x", "content": { "root": wrong } });
    assert_eq!(ben.try_api("/content/post", wrong).await.0, 422);

    publish(&mut ann, "Order", &button("big")).await;
    let (look, html) = look_at(&app, "/order").await;
    assert!(look.contains("border-radius:var(--radius-full)"), "{look}");
    assert!(
        !html.contains("The way in"),
        "what people call an element is nothing for visitors"
    );
    ann.api("/design", json!({ "version": 1, "change": big("radius.s") }))
        .await;
    let (look, _) = look_at(&app, "/order").await;
    assert!(
        look.contains("border-radius:var(--radius-s)") && !look.contains("border-radius:var(--radius-full)"),
        "{look}"
    );
    // Gone, and the page is as if nobody had chosen it.
    let gone = json!({ "version": 2, "change": { "styles": { "big": null } } });
    ann.api("/design", gone).await;
    look_at(&app, "/order").await;

    // Everybody who may see the Event log sees who did it.
    let log = ann.get("/dashboard/log").await.text();
    assert_eq!(log.matches("Changed the design of the site").count(), 3, "{log}");
}

/// The core reads the texts of the elements itself, without a library. It reads the same as Fluent does.
#[test]
fn the_texts_of_elements_are_what_fluent_says() {
    use fluent_bundle::{FluentBundle, FluentResource};

    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../core/elements");
    let mut compared = 0;
    for language in ["en", "nb"] {
        let catalog = Elements::built_in().catalog(language, language);
        for element in catalog["elements"].as_array().unwrap() {
            let name = element["type"].as_str().unwrap().strip_prefix("core/").unwrap();
            let file = std::fs::read_to_string(format!("{folder}/{name}/languages/{language}.ftl")).unwrap();
            let mut bundle = FluentBundle::<FluentResource>::default();
            bundle.add_resource(FluentResource::try_new(file).unwrap()).unwrap();
            for (text, key) in [("name", "label"), ("description", "description")] {
                let message = bundle.get_message(text).unwrap().value().unwrap();
                let said = bundle.format_pattern(message, None, &mut Vec::new()).replace('\n', " ");
                assert_eq!(element[key], said, "{name} {language}");
                compared += 1;
            }
        }
    }
    assert_eq!(compared, 116);
}

#[laravel::test]
async fn the_page_that_somebody_builds_is_shut_off_from_what_is_around_it(app: Application) {
    let mut ann = ann(&app).await;
    let root = json!([{ "type": "core/section", "slots": { "default": [
        { "type": "core/heading", "props": { "level": 2, "text": "Our bread" } }] } }]);
    let body = json!({ "title": "Bread", "content": { "root": root } });
    let page = ann.api("/content/page", body).await;
    let address = format!("/dashboard/entries/{}/build", page["id"].as_str().unwrap());

    let around = ann.get(&address).await;
    around
        .assert_ok()
        .assert_see("sandbox=\"allow-scripts\"")
        .assert_see("Our bread");
    let policy = around.header("content-security-policy").unwrap().to_owned();
    assert!(
        policy.contains("'wasm-unsafe-eval'") && !policy.contains("unsafe-inline"),
        "{policy}"
    );

    // The page in it is a site of its own, that can neither send nor get anything but the letters.
    let inside = ann.get(&format!("{address}/page")).await;
    inside.assert_ok().assert_see("Our bread");
    let policy = inside.header("content-security-policy").unwrap().to_owned();
    assert!(
        policy.starts_with("default-src 'none'") && policy.contains("frame-ancestors 'self'"),
        "{policy}"
    );
    assert!(
        !policy.contains("unsafe") && !policy.contains("connect-src"),
        "{policy}"
    );
    assert_eq!(inside.header("x-frame-options"), Some("SAMEORIGIN"));
    // Its look and its script are those that the policy lets in.
    let html = inside.text();
    for (begin, end) in [("<style>", "</style>"), ("<script type=\"module\">", "</script>")] {
        for part in html.split(begin).skip(1) {
            let hash = BASE64_STANDARD.encode(Sha256::digest(part.split_once(end).unwrap().0));
            assert!(policy.contains(&hash), "{begin} isn't in {policy}");
        }
    }
    let font = ann.get("/fonts/instrument-sans.woff2?frame").await;
    font.assert_ok();
    assert_eq!(font.header("access-control-allow-origin"), Some("*"));

    // Only those who may change it get there. Others read it as they did.
    for path in [address.clone(), format!("{address}/page")] {
        let stranger = app.get(&path).await;
        assert!(
            stranger.header("location").is_some_and(|to| to.contains("/sign-in")),
            "{path}"
        );
    }
    let mut ola = invited(&mut ann, ("Ola", "ola@example.com"), "contributor").await;
    for path in [address.clone(), format!("{address}/page")] {
        let answer = ola.get(&path).await;
        assert!(answer.status() != 200 && !answer.text().contains("Our bread"), "{path}");
    }
    // Who else is on the site is nothing for the browser of somebody who writes.
    assert!(!ann.get(&address).await.text().contains("Ola"));

    // One in the trash is only looked at, on its own page.
    ann.act(&page, "trash").await;
    assert!(ann.get(&address).await.header("location").is_some());
    let inside = ann.get(&format!("{address}/page")).await;
    assert!(inside.status() != 200 && !inside.text().contains("Our bread"));
}

#[laravel::test]
async fn a_browser_that_has_the_core_does_not_get_it_again(app: Application) {
    let core = app.get("/dashboard/builder/core.wasm").await;
    core.assert_ok();
    assert_eq!(core.header("content-type"), Some("application/wasm"));
    let tag = core.header("etag").unwrap().to_owned();
    for known in [tag.clone(), format!("W/{tag}")] {
        let again = app
            .get("/dashboard/builder/core.wasm")
            .header("if-none-match", &known)
            .await;
        assert_eq!(again.status(), 304);
    }
    app.get("/dashboard/builder/screen.js").await.assert_ok();
    app.get("/dashboard/builder/nothing.js").await.assert_not_found();
}
