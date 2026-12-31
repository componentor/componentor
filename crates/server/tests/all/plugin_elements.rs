//! Elements that plugins bring for pages (record 0018, Decisions 35, 38 and 39): what they're given, how long that is kept,
//! and what is left on a page when the plugin is off. What a template can do is tested in the core.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use app::plugins::change::{No, Wish};
use app::plugins::settings::{self, Typed};
use app::plugins::tables::people;
use componentor_accounts::testing::copies::with_two_copies;
use componentor_plugin_host::limits::Purpose;
use componentor_plugin_package::Manifest;
use laravel::db;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use super::plugins::{World, asking, change, install, manifest, now, plugins};
use super::support::*;

/// It shows what the site says to the question that somebody has typed in it.
const SHOWS: &str = "<div><p class=\"said\">{{ given.said }}|{{ given.name }}|{{ given.page }}</p>{{ inside }}</div>";

/// The name of an element, its `element.json` and its template.
type Folder = (&'static str, Value, &'static str);

fn asks() -> Value {
    json!({
        "settings": [{ "name": "question", "type": "text", "max": 500 }], "holds": "anything",
        "given": { "said": "text", "name": "text", "page": "text" },
        "example": { "props": { "question": "" }, "given": { "said": "An example" } },
    })
}

fn garden(version: &str) -> Value {
    let mut all = manifest("garden", version, &["read-published:post"]);
    let example = json!({ "element": { "type": "garden/shows" }, "language": "en", "entry": null });
    all["functions"] = json!({ "gives": { "example": example }, "ask": { "example": { "ask": "now" } } });
    all["settings"] = json!([{ "key": "size", "label": "Size", "kind": "number", "default": "10" }]);
    all["tables"] = json!({
        "things": { "columns": { "name": { "kind": "text" } } },
        "people": { "columns": { "who": { "kind": "text", "person": true } } },
    });
    all["elements"] = json!({
        "shows": { "function": "gives" }, "clock": { "function": "gives", "keeps": 1 },
        "own": { "function": "gives", "each_visitor": true }, "plain": {},
    });
    all
}

fn elements() -> Vec<Folder> {
    vec![
        ("shows", asks(), SHOWS),
        ("clock", asks(), SHOWS),
        ("own", asks(), SHOWS),
        (
            "plain",
            json!({ "holds": "anything" }),
            "<section>{{ inside }}</section>",
        ),
    ]
}

/// One element that asks this, with a paragraph in it.
fn with(ty: &str, question: &Value) -> Value {
    let paragraph = json!({ "type": "core/paragraph", "props": { "text": "Always here" } });
    let props = if question.is_null() {
        json!({})
    } else {
        json!({ "question": question.to_string() })
    };
    json!({ "root": [{ "type": format!("garden/{ty}"), "props": props, "slots": { "default": [paragraph] } }] })
}

async fn publish(ann: &mut Browser<'_>, ty: &str, title: &str, content: Value) -> Value {
    let entry = ann
        .api(&format!("/content/{ty}"), json!({ "title": title, "content": content }))
        .await;
    ann.act(&entry, "publish").await
}

/// What the element on a page says, if it says anything.
async fn said(app: &Application, path: &str) -> Option<String> {
    let page = app.get(path).await;
    page.assert_ok();
    let html = page.text();
    assert!(html.contains("<p>Always here</p>"), "{html}");
    let (_, rest) = html.split_once("<p class=\"said\">")?;
    Some(rest.split_once("</p>").unwrap().0.replace("&quot;", "\""))
}

async fn add(app: &Application, name: &str) {
    add_to(app, "things", json!({ "name": name })).await;
}

async fn add_to(app: &Application, table: &str, values: Value) {
    let changes = json!([{ "insert": { "table": table, "set": { "values": values } } }]);
    let set = now(app).await;
    let ready = set.plugin("garden").unwrap();
    let question = json!({ "ask": "change", "changes": changes });
    ready.call(None, Purpose::Saving, "ask", &question).await.unwrap();
}

/// In a database of its own, because MySQL can't undo that a table was made.
#[laravel::test]
async fn elements_show_what_a_plugin_knows(_app: Application) -> laravel::Result<()> {
    with_two_copies(app::configure, env!("CARGO_MANIFEST_DIR"), async |app, other| {
        let world = World::new();
        let cookie = app
            .scope(async || {
                app.swap(world.plugins("one"));
                what_is_given_is_kept(app, &world).await
            })
            .await;
        // Another copy of the site has the same.
        other
            .scope(async || {
                other.swap(world.plugins("two"));
                // A visitor never waits for longer than some seconds until a plugin is started, and gets the page without it then.
                plugins(other).await.follow().await.unwrap();
                assert_eq!(said(other, "/things").await.unwrap(), "1||page in en");
            })
            .await;
        app.scope(async || they_stay_when_it_is_off(app, &world, cookie).await)
            .await;
    })
    .await
}

/// Gives who is signed in.
async fn what_is_given_is_kept(app: &Application, world: &World) -> Option<String> {
    let mut ann = ann(app).await;
    let looked = Arc::new(AtomicU32::new(0));
    let listens = Arc::new(AtomicBool::new(true));
    {
        let (looked, listens) = (Arc::clone(&looked), Arc::clone(&listens));
        db::listen(move |query| {
            if listens.load(Ordering::SeqCst) && query.sql.contains("package_given") {
                looked.fetch_add(1, Ordering::SeqCst);
            }
        });
    }
    install(app, &world.with_elements(&garden("1.0.0"), &elements()))
        .await
        .unwrap();
    let names = ann.get_api("/elements").await.to_string();
    assert!(names.contains("garden/shows") && names.contains("The clock"), "{names}");
    publish(&mut ann, "page", "Plain", with("plain", &Value::Null)).await;
    assert_eq!(said(app, "/plain").await, None);
    assert_eq!(
        looked.load(Ordering::SeqCst),
        0,
        "nobody is asked for a page without them"
    );
    listens.store(false, Ordering::SeqCst);

    // Rows of its own: the next visitor sees what has changed.
    let things = json!({ "ask": "count", "rows": { "table": "things" } });
    let made = publish(&mut ann, "page", "Things", with("shows", &things)).await;
    assert_eq!(said(app, "/things").await.unwrap(), "0||page in en");
    let page = app.get("/things").await;
    page.assert_header("cache-control", "public, no-cache");
    assert_eq!(count("package_given").await, 1);
    add(app, "Rye").await;
    assert_eq!(said(app, "/things").await.unwrap(), "1||page in en");
    assert_eq!(count("package_given").await, 1);

    // The same when it's the front page, also for whoever looks at a menu that isn't published.
    let front = async |ann: &mut Browser<'_>, page: &Value| {
        let version = ann.get_api("/front-page").await["version"].clone();
        ann.api("/front-page", json!({ "version": version, "page": page }))
            .await;
    };
    front(&mut ann, &made["id"]).await;
    assert_eq!(said(app, "/").await.unwrap(), "1||page in en");
    app.get("/things")
        .await
        .assert_redirect()
        .assert_header("location", "/");
    let menu = ann.api("/menus", json!({ "name": "Main", "items": [] })).await;
    let preview = ann
        .get(&format!("/dashboard/menus/{}/preview", menu["id"].as_str().unwrap()))
        .await;
    preview.assert_ok().assert_see("<p class=\"said\">1||page in en</p>");
    front(&mut ann, &Value::Null).await;

    // When the plugin fails after that, nobody gets to see what isn't right any more.
    let rows = json!({ "ask": "rows", "rows": { "table": "people" } });
    publish(&mut ann, "page", "People", with("shows", &rows)).await;
    add_to(app, "people", json!({ "who": "ann@example.com" })).await;
    assert!(said(app, "/people").await.unwrap().contains("ann@example.com"));
    for _ in 0..8 {
        add_to(app, "people", json!({ "who": "b".repeat(250) })).await;
    }
    assert_eq!(said(app, "/people").await, None, "it's more than fits in a text");
    let long = json!([{ "delete": { "rows": { "table": "people", "where": [["who", "begins", "bb"]] }, "must": 8 } }]);
    let set = now(app).await;
    let question = json!({ "ask": "change", "changes": long });
    let garden_now = set.plugin("garden").unwrap();
    garden_now.call(None, Purpose::Saving, "ask", &question).await.unwrap();
    assert!(said(app, "/people").await.unwrap().contains("ann@example.com"));

    // Its settings, and what is published.
    publish(
        &mut ann,
        "page",
        "Settings",
        with("shows", &json!({ "ask": "settings" })),
    )
    .await;
    assert!(said(app, "/settings").await.unwrap().contains("\"10\""));
    let about = Manifest::read(
        garden("1.0.0").to_string().as_bytes(),
        app::contact::VERSION.parse().unwrap(),
    );
    let typed = Typed {
        values: [("size".to_owned(), "12".to_owned())].into(),
        ..Typed::default()
    };
    settings::save("garden", &about.unwrap(), &typed)
        .await
        .unwrap()
        .unwrap();
    assert!(said(app, "/settings").await.unwrap().contains("\"12\""));
    publish(
        &mut ann,
        "page",
        "News",
        with("shows", &json!({ "ask": "published", "type": "post" })),
    )
    .await;
    assert!(!said(app, "/news").await.unwrap().contains("Harvest"));
    publish(&mut ann, "post", "Harvest", with("plain", &Value::Null)).await;
    assert!(said(app, "/news").await.unwrap().contains("Harvest"));

    // What nobody tells the site about is good for some time. Then it's made again, and nobody waits for that.
    let time = json!({ "ask": "now" });
    publish(&mut ann, "page", "Slow", with("shows", &time)).await;
    publish(&mut ann, "page", "Clock", with("clock", &time)).await;
    let (slow, clock) = (said(app, "/slow").await, said(app, "/clock").await);
    tokio::time::sleep(Duration::from_millis(1_100)).await;
    assert_eq!(said(app, "/slow").await, slow);
    assert_eq!(said(app, "/clock").await, clock);
    until(async || said(app, "/clock").await != clock).await;

    // Each visitor gets their own, and nobody keeps the page.
    publish(&mut ann, "page", "Own", with("own", &Value::Null)).await;
    let kept = count("package_given").await;
    for name in ["Ann", "%3Cb%3EBob"] {
        let shown = said(app, &format!("/own?name={name}")).await.unwrap();
        assert_eq!(
            shown,
            format!("null|{}|page in en", name.replace("%3Cb%3E", "&lt;b&gt;"))
        );
    }
    let page = app.get("/own").await;
    page.assert_header("cache-control", "private, no-store");
    assert_eq!(page.header("etag"), None);
    assert_eq!(count("package_given").await, kept);
    // Strangers can make it fail as often as they like with what they write there, and it goes on for everybody else.
    for _ in 0..30 {
        assert_eq!(said(app, &format!("/own?name={}", "a".repeat(2_001))).await, None);
    }
    assert!(said(app, "/own?name=Ann").await.is_some());
    // What stands in the address is only for those.
    assert_eq!(said(app, "/things?name=Ann").await.unwrap(), "1||page in en");

    // Somebody who looks at a page changes nothing, whatever the plugin wants. Then the page is there without it.
    let insert = json!([{ "insert": { "table": "things", "set": { "values": { "name": "x" } } } }]);
    publish(
        &mut ann,
        "page",
        "Greedy",
        with("shows", &json!({ "ask": "change", "changes": insert })),
    )
    .await;
    assert_eq!(said(app, "/greedy").await, None);
    assert_eq!(said(app, "/things").await.unwrap(), "1||page in en");
    ann.cookie
}

async fn they_stay_when_it_is_off(app: &Application, world: &World, cookie: Option<String>) {
    let mut ann = Browser::new(app).await;
    ann.cookie = cookie;
    // Pages were published since it was made.
    assert!(said(app, "/news").await.unwrap().contains("Harvest"));
    change(app, Wish::Off("garden".into())).await.unwrap();
    assert_eq!(said(app, "/things").await.unwrap(), "1||page in en");
    assert_eq!(said(app, "/own?name=Ann").await, None);
    // Nobody is offered a new one.
    let known = ann.get_api("/elements").await["elements"].clone();
    let mut theirs = known
        .as_array()
        .unwrap()
        .iter()
        .filter(|one| one["type"].as_str().unwrap().starts_with("garden/"));
    assert!(
        theirs.clone().count() == 4 && theirs.all(|one| one["is_off"] == true),
        "{known}"
    );
    // Its page can be changed and published all the same.
    let entry = ann.get_api("/content/page?search=Things").await["entries"][0].clone();
    assert!(entry["id"].is_string(), "{entry}");

    // What isn't right any more is gone, although nobody can make it again now.
    assert!(said(app, "/news").await.unwrap().contains("Harvest"));
    let harvest = ann.get_api("/content/post?search=Harvest").await["entries"][0].clone();
    ann.act(&harvest, "unpublish").await;
    assert_eq!(said(app, "/news").await, None);
    assert!(said(app, "/people").await.unwrap().contains("ann@example.com"));
    assert_eq!(people::delete(&["ann@example.com".to_owned()]).await.unwrap(), 1);
    assert_eq!(said(app, "/people").await, None);
    assert_eq!(count("package_given").await, 0, "it isn't in the database either");

    // A new version may say something else, so what the old one gave doesn't count.
    change(app, Wish::On("garden".into())).await.unwrap();
    install(app, &world.with_elements(&garden("1.1.0"), &elements()))
        .await
        .unwrap();
    assert_eq!(said(app, "/things").await.unwrap(), "1||page in en");

    // Without the element, what is in it is still there, and its page is as it was when the plugin is back.
    change(app, Wish::Remove("garden".into())).await.unwrap();
    assert_eq!(said(app, "/things").await, None);
    change(app, Wish::On("garden".into())).await.unwrap();
    add(app, "Oat").await;
    assert!(said(app, "/things").await.unwrap().starts_with("2|"));
    // What a version without elements changes counts too, when the one before is back.
    let mut without = garden("1.2.0");
    without.as_object_mut().unwrap().remove("elements");
    install(app, &world.ours(&without, asking())).await.unwrap();
    add(app, "Barley").await;
    change(app, Wish::Back("garden".into())).await.unwrap();
    assert!(said(app, "/things").await.unwrap().starts_with("3|"));
}

async fn until(is_so: impl AsyncFn() -> bool) {
    for _ in 0..100 {
        if is_so().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("it never was");
}

/// Everything is tried before anybody's page has it.
#[laravel::test]
async fn an_element_that_cannot_be_used_is_refused(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let bad = |change: &dyn Fn(&mut Value, &mut Vec<Folder>)| {
        let mut about = garden("1.0.0");
        about["tables"] = json!({});
        let mut elements = elements();
        change(&mut about, &mut elements);
        world.with_elements(&about, &elements)
    };
    for (package, kind, says) in [
        (
            bad(&|_, all| all[3].1["type"] = json!("core/paragraph")),
            "elements",
            "must begin with `garden/`",
        ),
        (bad(&|_, all| all[3].2 = "<script>x</script>"), "elements", "script"),
        (
            bad(&|_, all| all[3].1["outside"] = json!(["https://example.com"])),
            "elements",
            "another website",
        ),
        (
            bad(&|about, _| about["elements"]["shows"] = json!({})),
            "elements",
            "no function",
        ),
        (
            bad(&|about, _| drop(about["elements"].as_object_mut().unwrap().remove("plain"))),
            "elements",
            "says nothing",
        ),
        (bad(&|_, all| drop(all.remove(3))), "elements", "no element.json"),
        (
            bad(&|_, all| all[3].2 = "<form to=\"send\">{{ inside }}</form>"),
            "elements",
            "takes no form",
        ),
        (
            bad(&|_, all| all[0].1["example"]["props"]["question"] = json!("{}")),
            "example",
            "garden/shows",
        ),
        (
            bad(&|_, all| all[0].1["given"] = json!({ "said": "text" })),
            "elements",
            "",
        ),
    ] {
        match install(&app, &package).await {
            Err(No::Failed(why)) => assert!(why.what == kind && why.detail.contains(says), "{why:?}"),
            other => panic!("{says}: {other:?}"),
        }
        assert!(now(&app).await.elements().is_none());
    }
    install(&app, &bad(&|_, _| {})).await.unwrap();
}

/// All that they say on a page, in order.
fn all_said(html: &str) -> Vec<String> {
    let parts = html.split("<p class=\"said\">").skip(1);
    let said = parts.map(|part| part.split_once('|').unwrap().0);
    said.map(|said| said.replace("&quot;", "").replace("&#x2f;", "/"))
        .collect()
}

/// Around every page, around a post, and once for each entry of a list.
#[laravel::test]
async fn they_know_where_they_are_in_templates_and_lists(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let mut plugin = garden("1.0.0");
    plugin.as_object_mut().unwrap().remove("tables");
    install(&app, &world.with_elements(&plugin, &elements())).await.unwrap();
    let mut ann = ann(&app).await;
    for title in ["Rye", "Oats"] {
        let post = ann.write("post", title, "Bread").await;
        ann.act(&post, "publish").await;
    }
    ann.write("post", "Secret", "Not yet").await;
    let asks = |question: &str| json!({ "type": "garden/shows", "props": { "question": question } });
    let with_title = json!({ "type": "garden/shows", "style": { "from": { "question": "about {entry.title}" } } });
    let section = |inside: Value| json!([{ "type": "core/section", "slots": { "default": inside } }]);
    let list = json!({ "type": "core/entries", "props": { "type": "post", "hide-section": true },
        "slots": { "default": [with_title] } });
    let template = async |ann: &mut Browser<'_>, fields: Value, root: Value| {
        let entry = json!({ "title": "Ours", "fields": fields, "content": { "root": root } });
        let entry = ann.api("/content/_template", entry).await;
        ann.act(&entry, "publish").await
    };
    template(
        &mut ann,
        json!({ "part": "footer" }),
        section(json!([asks("about footer")])),
    )
    .await;
    let around = json!({ "part": "single", "where": [{ "does": "show", "what": "type", "of": "post" }] });
    let root = json!([section(json!([with_title]))[0], { "type": "core/content" }]);
    template(&mut ann, around, root).await;
    publish(
        &mut ann,
        "page",
        "Bread",
        json!({ "root": section(json!([asks("about list"), list])) }),
    )
    .await;

    let html = app.get("/bread").await.text();
    let all = [
        "list at /bread",
        "Oats at /post/oats",
        "Rye at /post/rye",
        "footer at no page",
    ];
    assert_eq!(all_said(&html), all, "{html}");
    for (path, title) in [("/post/rye", "Rye at /post/rye"), ("/post/oats", "Oats at /post/oats")] {
        assert_eq!(all_said(&app.get(path).await.text()), [title, "footer at no page"]);
    }
    // One answer for the footer of every page, and one about each post, in the list and around it.
    assert_eq!(count("package_given").await, 4);

    // The list has nothing left, so its section goes, and nobody is asked for it.
    db::table("package_given").delete().await.unwrap();
    for entry in ann.get_api("/content/post").await["entries"].as_array().unwrap() {
        if entry["status"] == "publish" {
            ann.act(entry, "unpublish").await;
        }
    }
    let html = app.get("/bread").await.text();
    assert!(
        !html.contains("Rye") && all_said(&html).ends_with(&["footer at no page".to_owned()]),
        "{html}"
    );
    // Off, the pages and what is around them are still there.
    change(&app, Wish::Off("garden".into())).await.unwrap();
    app.get("/bread").await.assert_ok();
}

/// The fields of a content type reach them too, one row at a time.
#[laravel::test]
async fn they_get_what_is_in_the_fields_of_a_type(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let mut plugin = garden("1.0.0");
    plugin.as_object_mut().unwrap().remove("tables");
    install(&app, &world.with_elements(&plugin, &elements())).await.unwrap();
    let mut ann = ann(&app).await;
    let stops = json!({ "type": "repeater", "label": "Stops", "fields": [{ "type": "text", "label": "Stop" }] });
    let edits = [json!({ "type": "text", "label": "Place" }), stops];
    let edits: Vec<_> = edits
        .iter()
        .map(|field| json!({ "do": "add_field", "field": field }))
        .collect();
    let made = ann
        .api("/content-types", json!({ "label": "Trips", "edits": edits }))
        .await;
    ann.api("/content-types/trips/publish", json!({ "version": made["version"] }))
        .await;
    let fields = json!({ "place": "Voss", "stops": [{ "stop": "Falls" }, { "stop": "Bridge" }] });
    let trip = ann
        .api("/content/trips", json!({ "title": "One", "fields": fields }))
        .await;
    ann.act(&trip, "publish").await;
    let shows = |question: &str| json!({ "type": "garden/shows", "style": { "from": { "question": question } } });
    let rows = json!({ "type": "core/rows", "props": { "field": "field.stops" }, "slots": { "default": [shows("about {row.stop}")] } });
    let root = json!([{ "type": "core/section", "slots": { "default": [shows("about {field.place}"), rows] } }]);
    let fields = json!({ "part": "single", "where": [{ "does": "show", "what": "type", "of": "trips" }] });
    let entry = json!({ "title": "Ours", "fields": fields, "content": { "root": root } });
    let entry = ann.api("/content/_template", entry).await;
    ann.act(&entry, "publish").await;
    let html = app.get("/trips/one").await.text();
    assert_eq!(
        all_said(&html),
        ["Voss at /trips/one", "Falls at /trips/one", "Bridge at /trips/one"],
        "{html}"
    );
}

#[laravel::test]
async fn the_builder_shows_what_they_really_get(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let mut plugin = garden("1.0.0");
    plugin.as_object_mut().unwrap().remove("tables");
    install(&app, &world.with_elements(&plugin, &elements())).await.unwrap();
    let mut ann = ann(&app).await;
    let content = with("shows", &json!({ "ask": "now" }));
    let entry = ann
        .api("/content/page", json!({ "title": "Things", "content": content }))
        .await;
    let id = entry["id"].as_str().unwrap();
    let rye = ann.write("post", "Rye", "Bread").await;
    ann.act(&rye, "publish").await;
    let oats = ann.write("post", "Oats", "Not yet").await;
    let build = format!("/dashboard/entries/{id}/build");
    let page = ann.get(&build).await.text();
    let (_, data) = page.split_once("type=\"application/json\"").unwrap();
    let data = data.split_once('>').unwrap().1.split_once("</script>").unwrap().0;
    let data: Value = serde_json::from_str(data).unwrap();
    let packs = data["packs"].as_array().unwrap();
    assert_eq!(packs.len(), 4);
    assert!(packs.iter().all(|one| one["from"]["is_off"] == false));
    assert_eq!(data["askPlugins"], format!("{build}/from-plugins"));
    // The page in the frame has an example until it's told more.
    let canvas = ann.get(&format!("{build}/page")).await.text();
    assert!(canvas.contains("An example"), "{canvas}");

    let me = data["me"].as_str().unwrap().to_owned();
    let wanted = json!([
        { "type": "garden/shows", "version": 1, "props": { "question": "{\"ask\":\"settings\"}" }, "entry": null },
        { "type": "garden/shows", "version": 1, "props": { "question": "nonsense" }, "entry": null },
        { "type": "garden/shows", "version": 1, "props": { "question": "about Rye" }, "entry": rye["id"] },
        { "type": "garden/shows", "version": 1, "props": { "question": "about Oats" }, "entry": oats["id"] },
    ]);
    let ask = |person: &str, body: &Value, from: &'static str| {
        let request = app.post(format!("{build}/from-plugins")).json(body.clone());
        request.header("x-person", person).header("sec-fetch-site", from)
    };
    let answer = ann.send(ask(&me, &wanted, "same-origin")).await;
    answer.assert_ok();
    let given: Value = answer.json();
    assert!(given["given"][0]["said"].as_str().unwrap().contains("size"), "{given}");
    assert_eq!(given["given"][1], Value::Null);
    // In a list, it's about that entry, and never about one that visitors can't see.
    assert_eq!(given["given"][2]["said"], "\"Rye at /post/rye\"");
    assert_eq!(given["given"][3]["said"], "\"Oats at no page\"");
    assert_eq!(count("package_given").await, 0, "what isn't published isn't kept");

    // Whoever builds can try what they like as often as they like, and the plugin goes on.
    let nonsense = |number: u32| {
        let props = json!({ "question": format!("nonsense {number}") });
        json!({ "type": "garden/shows", "version": 1, "props": props, "entry": null })
    };
    let tries: Value = (0..30).map(nonsense).collect();
    ann.send(ask(&me, &tries, "same-origin")).await.assert_ok();
    let answer: Value = ann.send(ask(&me, &wanted, "same-origin")).await.json();
    assert_eq!(answer["given"][2]["said"], "\"Rye at /post/rye\"");

    // Only from our own page, and for whoever has it open.
    for (person, body, from, status) in [
        (me.as_str(), &wanted, "cross-site", 403),
        ("somebody", &wanted, "same-origin", 409),
        (me.as_str(), &json!({ "root": [] }), "same-origin", 422),
        (me.as_str(), &json!([{ "type": 5 }]), "same-origin", 422),
    ] {
        assert_eq!(
            ann.send(ask(person, body, from)).await.status().as_u16(),
            status,
            "{person} {from}"
        );
    }
    let mut bo = invited(&mut ann, BO, "author").await;
    let his = id_of(&app, BO.1).await.to_string();
    assert_ne!(bo.send(ask(&his, &wanted, "same-origin")).await.status().as_u16(), 200);

    // Off, they're still there for the pages that have them.
    change(&app, Wish::Off("garden".into())).await.unwrap();
    let page = ann.get(&build).await.text();
    assert!(
        page.contains("\"is_off\":true") && !page.contains("\"is_off\":false"),
        "{page}"
    );
}
