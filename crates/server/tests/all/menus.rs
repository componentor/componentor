//! Menus: the pages of the dashboard, what visitors see, and what a connected AI tool can do (record 0013).

use componentor_core::content::language::{self, Language};
use componentor_storage_conformance::{World, apply};
use componentor_store_laravel::LaravelStore;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value as Json, json};

use crate::mcp::let_ai_publish;
use crate::support::*;
use crate::tool::*;

/// A published page, by its title.
async fn page(ann: &mut Browser<'_>, title: &str) -> Json {
    let page = ann.write("page", title, "Text").await;
    ann.act(&page, "publish").await
}

fn text(json: &Json) -> &str {
    json.as_str().unwrap()
}

/// What an item of one's own is, in a request.
fn own(name: &str, address: &str) -> Json {
    json!({ "address": address, "names": { "en": name } })
}

/// A menu that visitors see in a place.
async fn shown(ann: &mut Browser<'_>, location: &str, items: Json) -> Json {
    let menu = ann.api("/menus", json!({ "name": "Main", "items": items })).await;
    let id = text(&menu["id"]);
    let live = ann
        .api(&format!("/menus/{id}/publish"), json!({ "version": menu["version"] }))
        .await;
    ann.api("/menus/places", json!({ "location": location, "shows": id }))
        .await;
    live
}

/// The links of a page between two marks, as `name address`.
fn links(page: &TestResponse, from: &str, to: &str) -> Vec<String> {
    let html = page.text().replace("&#x2f;", "/");
    let Some((_, rest)) = html.split_once(from) else {
        return Vec::new();
    };
    let part = rest.split_once(to).unwrap().0;
    let one = |link: &str| {
        let (tag, rest) = link.split_once('>').unwrap();
        let address = tag.split('"').next().unwrap();
        format!("{} {address}", rest.split('<').next().unwrap())
    };
    part.split("<a href=\"").skip(1).map(one).collect()
}

fn header(page: &TestResponse) -> Vec<String> {
    links(page, "<nav id=\"menu\"", "</nav>")
}

fn footer(page: &TestResponse) -> Vec<String> {
    links(page, "<footer>", "</footer>")
}

/// The version that a page of the dashboard sends along.
fn version(page: &TestResponse) -> String {
    let html = page.text();
    let after = html.split("name=\"version\" value=\"").nth(1).unwrap();
    after.split('"').next().unwrap().to_owned()
}

#[laravel::test]
async fn visitors_get_the_menus_of_the_site(app: Application) {
    let mut ann = ann(&app).await;
    let bread = ann.write("post", "Bread", "Text").await;
    ann.act(&bread, "publish").await;
    // A site without pages has no menu, and no empty button either.
    app.get("/").await.assert_dont_see("open-menu");
    let about = page(&mut ann, "About").await;
    let history = page(&mut ann, "Our history").await;
    assert_eq!(
        header(&app.get("/").await),
        ["About /about", "Our history /our-history"]
    );

    let items = json!([
        { "front": true },
        { "entry": about["id"], "items": [{ "entry": history["id"], "names": { "en": "History" } }] },
        own("Write <us>", "ann@example.com"),
    ]);
    let menu = shown(&mut ann, "header", items.clone()).await;
    let seen = app.get("/our-history").await;
    assert_eq!(
        header(&seen),
        [
            "Home /",
            "About /about",
            "History /our-history",
            "Write &lt;us&gt; mailto:ann@example.com"
        ]
    );
    // Where someone is, and what is around it.
    let html = seen.text().replace("&#x2f;", "/");
    assert!(
        html.contains("<a href=\"/our-history\" aria-current=\"page\">"),
        "{html}"
    );
    assert!(html.contains("<a href=\"/about\" class=\"is-around\">"), "{html}");
    assert_eq!(html.matches("aria-current").count(), 1);
    seen.assert_see("aria-label=\"More under About\"");

    // It follows the page, and drops what visitors can't open.
    let id = text(&about["id"]).to_owned();
    ann.act(&about, "unpublish").await;
    assert_eq!(
        header(&app.get("/").await),
        [
            "Home /",
            "History /our-history",
            "Write &lt;us&gt; mailto:ann@example.com"
        ]
    );
    app.get("/about").await.assert_status(404);
    let there = ann.get(&format!("/dashboard/menus/{}", text(&menu["id"]))).await;
    there.assert_see("It isn’t published, so visitors don’t see it here.");
    ann.api(&format!("/entries/{id}/trash"), json!({})).await;
    let there = ann.get(&format!("/dashboard/menus/{}", text(&menu["id"]))).await;
    there.assert_see("It’s in the trash, so visitors don’t see it here.");

    assert_eq!(footer(&app.get("/").await), [""; 0]);
    let second = shown(&mut ann, "footer", json!([own("Terms", "/terms")])).await;
    assert_eq!(footer(&app.get("/").await), ["Terms /terms"]);
    // Unplaced, trashed and emptied, there's nothing left of it.
    ann.api(&format!("/menus/{}/trash", text(&second["id"])), json!({}))
        .await;
    app.get("/").await.assert_dont_see("<footer>");
    ann.api("/menus/places", json!({ "location": "header", "shows": "nothing" }))
        .await;
    app.get("/").await.assert_dont_see("open-menu");
}

/// The server decides when a menu is too long for a line.
#[laravel::test]
async fn a_long_menu_is_a_button_everywhere(app: Application) {
    let mut ann = ann(&app).await;
    page(&mut ann, "Bread").await;
    let few: Vec<_> = (1..=3).map(|number| own(&format!("Page {number}"), "/x")).collect();
    let menu = shown(&mut ann, "header", few.into()).await;
    app.get("/").await.assert_dont_see("is-long");
    let many: Vec<_> = (1..=20).map(|number| own(&format!("Page {number}"), "/x")).collect();
    let at = format!("/menus/{}", text(&menu["id"]));
    let edit = json!({ "version": menu["version"], "items": many });
    let menu = ann.api(&format!("{at}/change"), edit).await;
    app.get("/").await.assert_dont_see("is-long");
    ann.api(&format!("{at}/publish"), json!({ "version": menu["version"] }))
        .await;
    let seen = app.get("/").await;
    seen.assert_see("<header class=\"is-long\">");
    assert_eq!(header(&seen).len(), 20);
}

/// Everything on the page Menus is a plain form.
#[laravel::test]
async fn a_menu_is_made_without_scripts(app: Application) {
    let mut ann = ann(&app).await;
    ann.get("/dashboard/menus").await.assert_see("No menus yet");
    let about = page(&mut ann, "About").await;
    let contact = page(&mut ann, "Contact").await;
    let made = ann
        .post("/dashboard/menus", &[("name", "Main"), ("from_pages", "yes")])
        .await;
    let at = made.header("location").unwrap().to_owned();
    let id = at.rsplit('/').next().unwrap().to_owned();
    let api = format!("/api/v1/menus/{id}");
    let there = ann.follow(&made).await;
    there.assert_see("Choose where it shows, and then publish it.");
    assert_eq!(
        there
            .text()
            .split("<template")
            .next()
            .unwrap()
            .matches("class=\"notice\"")
            .count(),
        1
    );
    // Placed before it's published, it waits, and the page says what is left.
    let shows = [("location", "footer"), ("shows", id.as_str()), ("back", id.as_str())];
    let placed = ann.post("/dashboard/menus/place", &shows).await;
    ann.follow(&placed)
        .await
        .assert_see("Visitors see it there when the menu is published.")
        .assert_see("Publish it when it’s ready.");
    let usual = [("location", "footer"), ("shows", "usual"), ("back", id.as_str())];
    ann.post("/dashboard/menus/place", &usual).await;
    let items = ann.get(&api).await.json()["items"].clone();
    assert_eq!((&items[0]["entry"], &items[1]["entry"]), (&about["id"], &contact["id"]));
    let (first, second) = (text(&items[0]["id"]).to_owned(), text(&items[1]["id"]).to_owned());

    let step = |to: &str, item: &str| format!("{to}:{item}");
    ann.post(&format!("{at}/step"), &[("do", &step("in", &second))])
        .await
        .assert_redirect_to(&at);
    let items = ann.get(&api).await.json()["items"].clone();
    assert_eq!(items[0]["items"][0]["id"], second.as_str());
    ann.get(&at).await.assert_see("Number 1 of 1 under About");
    ann.post(&format!("{at}/step"), &[("do", &step("out", &second))]).await;
    // Dropped before the first one.
    let to = [("item", second.as_str()), ("parent", ""), ("before", first.as_str())];
    ann.post(&format!("{at}/move"), &to).await.assert_redirect_to(&at);
    let items = ann.get(&api).await.json()["items"].clone();
    assert_eq!(items[0]["id"], second.as_str());

    ann.post(&format!("{at}/add"), &[("front", "yes")]).await;
    let own = [("address", "example.com/shop"), ("name:en", " The  shop ")];
    ann.post(&format!("{at}/add"), &own).await;
    let menu = ann.get(&api).await.json();
    assert_eq!(menu["items"][3]["address"], "https://example.com/shop");
    assert_eq!(menu["items"][3]["names"]["en"], "The shop");
    // What can't be is explained, and changes nothing.
    for (address, name, says) in [
        ("javascript:alert(1)", "Bad", "That address can’t be used."),
        ("//example.com", "Bad", "That address can’t be used."),
        ("example.com", " ", "Write a name too"),
    ] {
        let form = [("address", address), ("name:en", name)];
        let answer = ann.post(&format!("{at}/add"), &form).await;
        ann.follow(&answer).await.assert_see(says);
    }
    assert_eq!(ann.get(&api).await.json()["version"], menu["version"]);

    let seen = version(&ann.get(&at).await);
    let form = [
        ("version", seen.as_str()),
        ("item", first.as_str()),
        ("name:en", "Who we are"),
    ];
    ann.post(&format!("{at}/item"), &form).await;
    ann.get(&at)
        .await
        .assert_see("Who we are")
        .assert_see("Page · <bdi>About</bdi>");
    // Empty is the title again.
    let seen = version(&ann.get(&at).await);
    let form = [("version", seen.as_str()), ("item", first.as_str()), ("name:en", "")];
    ann.post(&format!("{at}/item"), &form).await;
    ann.get(&at).await.assert_dont_see("Page · <bdi>About</bdi>");
    ann.post(&format!("{at}/step"), &[("do", &step("remove", &second))])
        .await;
    assert_eq!(ann.get(&api).await.json()["items"].as_array().unwrap().len(), 3);

    let seen = version(&ann.get(&at).await);
    ann.post(&format!("{at}/rename"), &[("version", &seen), ("name", "Top")])
        .await;
    let seen = version(&ann.get(&at).await);
    let published = ann.post(&format!("{at}/publish"), &[("version", &seen)]).await;
    ann.follow(&published)
        .await
        .assert_see("Published.")
        .assert_see("Choose where it shows.");
    let shows = [("location", "header"), ("shows", id.as_str()), ("back", id.as_str())];
    ann.post("/dashboard/menus/place", &shows).await.assert_redirect_to(&at);
    ann.get(&at).await.assert_see("Shows in: Header");
    let expected = ["About /about", "Home /", "The shop https://example.com/shop"];
    assert_eq!(header(&app.get("/").await), expected);

    // The draft shows in the preview, and only there.
    ann.post(&format!("{at}/step"), &[("do", &step("remove", &first))])
        .await;
    let preview = ann.get(&format!("{at}/preview")).await;
    preview.assert_ok().assert_see("Visitors don’t see it yet.");
    assert_eq!(header(&preview), expected[1..]);
    assert_eq!(header(&app.get("/").await), expected);
    let seen = version(&ann.get(&at).await);
    ann.post(&format!("{at}/discard"), &[("version", &seen)]).await;
    assert_eq!(ann.get(&api).await.json()["state"], "published");

    let history = ann.get(&format!("{at}/history")).await;
    history
        .assert_see("Discarded the changes")
        .assert_see("Changed the menu: 1 removed");
    let html = history.text();
    let change = html.split("name=\"change\" value=\"").nth(1).unwrap();
    let change = change.split('"').next().unwrap();
    ann.post(&format!("{at}/undo"), &[("change", change), ("from", "history")])
        .await
        .assert_redirect_to(format!("{at}/history"));
    assert_eq!(ann.get(&api).await.json()["state"], "changed");

    ann.post(&format!("{at}/trash"), &[])
        .await
        .assert_redirect_to("/dashboard/menus");
    ann.get(&at).await.assert_see("This menu is in the trash.");
    ann.post(&format!("{at}/restore"), &[]).await.assert_redirect_to(&at);
    ann.post(&format!("{at}/trash"), &[]).await;
    ann.post(&format!("{at}/delete"), &[]).await;
    ann.get(&at).await.assert_status(404);
    let log = ann.get("/dashboard/log").await;
    log.assert_ok()
        .assert_see("Made a menu:")
        .assert_see("Published a menu:")
        .assert_see("Chose the menu for:")
        .assert_see("Deleted a menu for good:");
}

/// The same page open twice: what doesn't clash goes together, and what does is said.
#[laravel::test]
async fn two_people_change_one_menu(app: Application) {
    let mut ann = ann(&app).await;
    let menu = json!({ "name": "Main", "items": [own("One", "/one"), own("Two", "/two")] });
    let menu = ann.api("/menus", menu).await;
    let mut bo = invited(&mut ann, BO, "editor").await;
    let at = format!("/dashboard/menus/{}", text(&menu["id"]));
    let seen = version(&bo.get(&at).await);
    let [one, two] = [0, 1].map(|index| text(&menu["items"][index]["id"]).to_owned());
    let rename = |item: &str, name: &str| {
        [("version", seen.as_str()), ("item", item), ("name:en", name)].map(|(key, value)| (key, value.to_owned()))
    };
    let send = async |who: &mut Browser<'_>, form: [(&'static str, String); 3]| {
        let form: Vec<_> = form.iter().map(|(name, value)| (*name, value.as_str())).collect();
        let answer = who.post(&format!("{at}/item"), &form).await;
        if answer.header("location").is_none() {
            return answer;
        }
        who.follow(&answer).await
    };
    send(&mut ann, rename(&one, "First")).await;
    send(&mut bo, rename(&two, "Second"))
        .await
        .assert_see("First")
        .assert_see("Second");
    send(&mut bo, rename(&one, "Another"))
        .await
        .assert_see("Someone else has changed this in the meantime, so nothing is saved yet.")
        .assert_see("value=\"Another\"")
        .assert_see("<bdi>First</bdi>");
    assert_eq!(
        ann.get(&format!("/api/v1/menus/{}", text(&menu["id"]))).await.json()["items"][0]["names"]["en"],
        "First"
    );
}

#[laravel::test]
async fn menus_are_for_those_who_edit_everyones_pages(app: Application) {
    let mut ann = ann(&app).await;
    let menu = ann.api("/menus", json!({ "name": "Main" })).await;
    let mut bo = invited(&mut ann, BO, "author").await;
    bo.get("/dashboard").await.assert_dont_see("href=\"/dashboard/menus\"");
    let at = format!("/dashboard/menus/{}", text(&menu["id"]));
    for path in [
        "/dashboard/menus",
        &at,
        &format!("{at}/history"),
        &format!("{at}/preview"),
    ] {
        bo.get(path).await.assert_dont_see("Main");
    }
    bo.post(&format!("{at}/trash"), &[]).await;
    bo.post("/dashboard/menus", &[("name", "Mine")]).await;
    let menus = ann.get("/api/v1/menus").await.json();
    assert_eq!(menus["menus"].as_array().unwrap().len(), 1);
    // Another site can't use someone's cookie.
    let request = app.post(format!("{at}/trash")).header("sec-fetch-site", "cross-site");
    ann.send(request.form([("x", "y")])).await.assert_status(403);
    assert_eq!(ann.get("/api/v1/menus").await.json()["menus"][0]["state"], "draft");
}

/// Every screen in both languages, on a site that visitors can read in two.
#[laravel::test]
async fn a_menu_speaks_both_languages_of_a_site(app: Application) {
    let mut ann = ann(&app).await;
    let about = page(&mut ann, "About").await;
    let storage = LaravelStore::new();
    let world = World::default();
    let mut nb = Language::new(world.id(), "nb".parse().unwrap(), "Norsk");
    nb.visible = true;
    let mut builder = world.builder();
    language::add(&storage, &mut builder, &nb).await.unwrap();
    apply(&storage, &builder.build()).await;

    let items = json!([{ "front": true }, { "entry": about["id"] }, own("Shop", "https://example.com")]);
    let menu = shown(&mut ann, "header", items).await;
    let at = format!("/dashboard/menus/{}", text(&menu["id"]));
    for (screens, language) in [
        (
            [
                "Every language",
                "Isn’t there in: Norsk",
                "Preview in Norsk",
                "Made the menu",
            ],
            "en",
        ),
        (
            [
                "Alle språk",
                "Finnes ikke på: Norsk",
                "Forhåndsvis på Norsk",
                "Laget menyen",
            ],
            "nb",
        ),
    ] {
        ann.get("/dashboard/menus").await.assert_ok().assert_see(screens[0]);
        let one = ann.get(&at).await;
        one.assert_ok().assert_see(screens[1]).assert_see(screens[2]);
        ann.get(&format!("{at}/history"))
            .await
            .assert_ok()
            .assert_see(screens[3]);
        if language == "en" {
            ann.speak_norwegian().await;
        }
    }
    // Nothing leads to a page that isn't there in the language, and an address has the name it has.
    let preview = ann.get(&format!("{at}/preview?language=nb")).await;
    assert_eq!(header(&preview), ["Hjem /nb", "Shop https://example.com"]);

    let place = [("location", "header"), ("language", "nb"), ("shows", "nothing")];
    ann.post("/dashboard/menus/place", &place).await;
    let places = ann.get("/api/v1/menus/places").await.json();
    assert_eq!(places["places"][0]["languages"][0]["shows"], "nothing");
    assert_eq!(places["places"][0]["shows"], menu["id"]);
    let none = [("location", "header"), ("language", "de"), ("shows", "nothing")];
    let answer = ann.post("/dashboard/menus/place", &none).await;
    assert!(answer.status().as_u16() < 500);
}

/// "Put our new page in the menu", and then not after all.
#[laravel::test]
async fn a_tool_changes_a_menu_and_undoes_it(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    let about = page(&mut ann, "About").await;
    let_ai_publish(&mut ann).await;
    let claude = Tool::connect(&mut ann, &EVERYTHING).await;
    assert_eq!(
        claude.call("get_site", json!({})).await["menu_places"],
        json!(["header", "footer"])
    );
    let there = claude.call("get_menus", json!({})).await;
    assert_eq!(
        (&there["menus"], &there["places"][0]["location"]),
        (&json!([]), &json!("header"))
    );

    let made = claude
        .call("save_menu", json!({ "name": "Main", "from_pages": true }))
        .await;
    assert_eq!(made["items"][0]["entry"], about["id"]);
    let id = made["id"].clone();
    let items = json!([{ "id": made["items"][0]["id"] }, own("Shop", "https://example.com")]);
    let edit = json!({ "id": id, "version": made["version"], "items": items });
    let saved = claude.call("save_menu", edit).await;
    assert_eq!(saved["items"][1]["names"]["en"], "Shop");
    let preview = claude.call("get_preview", json!({ "id": id })).await;
    assert!(text(&preview["link"]).contains('#') || text(&preview["link"]).contains("/dashboard/"));
    // Nobody sees it before it's published and placed.
    assert_eq!(header(&app.get("/").await), ["About /about"]);
    claude
        .call("publish_content", json!({ "id": id, "version": saved["version"] }))
        .await;
    claude
        .call("place_menu", json!({ "location": "header", "shows": id }))
        .await;
    assert_eq!(
        header(&app.get("/").await),
        ["About /about", "Shop https://example.com"]
    );

    let changes = claude.call("list_changes", json!({ "id": id })).await;
    let change = |action: &str| {
        let all = changes["changes"].as_array().unwrap();
        all.iter().find(|change| change["action"] == action).unwrap()["change"].clone()
    };
    let undone = claude
        .call("undo_changes", json!({ "id": id, "change": change("change") }))
        .await;
    assert_eq!(undone["items"].as_array().unwrap().len(), 1);
    claude.call("trash_content", json!({ "id": id })).await;
    assert_eq!(header(&app.get("/").await), ["About /about"]);

    // A bad address says what works, and people see who did what.
    let bad = json!({ "name": "Bad", "items": [own("x", "javascript:alert(1)")] });
    let error = claude.try_call("save_menu", bad).await.unwrap_err();
    assert!(text(&error["message"]).contains("https://"), "{error}");
    ann.get(&format!("/dashboard/menus/{}/history", text(&id)))
        .await
        .assert_see("Claude");
}

/// A tool does with menus what its connection was given, and no more than its person may.
#[laravel::test]
async fn a_tool_gets_no_further_with_menus(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    let menu = ann.api("/menus", json!({ "name": "Main" })).await;
    let id = menu["id"].clone();
    let calls = [
        ("get_menus", "read", json!({})),
        ("save_menu", "write", json!({ "name": "Another" })),
        ("trash_content", "trash", json!({ "id": id })),
        ("publish_content", "publish", json!({ "id": id, "version": "1" })),
        (
            "place_menu",
            "publish",
            json!({ "location": "header", "shows": "nothing" }),
        ),
    ];
    for given in ["read", "write", "trash", "publish"] {
        let tool = Tool::connect(&mut ann, &[("read", "on"), (given, "on"), ("answer", "allow")]).await;
        for (name, needs, arguments) in &calls {
            if ![given, "read"].contains(needs) {
                tool.refused(name, arguments.clone()).await;
            }
        }
    }
    // What a person made isn't for a tool to undo.
    let all = Tool::connect(&mut ann, &EVERYTHING).await;
    let changes = all.call("list_changes", json!({ "id": id })).await;
    let undo = json!({ "id": id, "change": changes["changes"][0]["change"] });
    all.refused("undo_changes", undo).await;
    let mut bo = invited(&mut ann, BO, "author").await;
    let tool = Tool::connect(&mut bo, &EVERYTHING).await;
    tool.refused("get_menus", json!({})).await;
    assert!(tool.call("get_site", json!({})).await.get("menu_places").is_none());
    assert_eq!(ann.get("/api/v1/menus").await.json()["menus"][0]["state"], "draft");
}

/// A page in Arabic is written from right to left, with its menu, and the others aren't.
#[laravel::test]
async fn a_page_is_written_the_way_its_language_is(app: Application) {
    let mut ann = ann(&app).await;
    let storage = LaravelStore::new();
    let world = World::default();
    let ar = Language::new(world.id(), "ar".parse().unwrap(), "العربية");
    let mut builder = world.builder();
    language::add(&storage, &mut builder, &ar).await.unwrap();
    apply(&storage, &builder.build()).await;
    let item = json!({ "address": "/x", "names": { "en": "Bread", "ar": "خبز" } });
    let menu = shown(&mut ann, "header", json!([item])).await;
    let at = format!("/dashboard/menus/{}/preview", text(&menu["id"]));
    ann.get(&at).await.assert_see(r#"<html lang="en" dir="ltr">"#);
    ann.get(&format!("{at}?language=ar"))
        .await
        .assert_see(r#"<html lang="ar" dir="rtl">"#)
        .assert_see("خبز")
        // The line above it is in the person's own language.
        .assert_see(r#"lang="en" dir="ltr""#);
}

/// Names and addresses are text everywhere, also in attributes.
#[laravel::test]
async fn nothing_in_a_menu_is_html(app: Application) {
    let mut ann = ann(&app).await;
    page(&mut ann, "Bread").await;
    let bad = "\"><img src=x onerror=alert(1)><i a='";
    let item = json!({
        "address": "https://example.com/\"onclick='x'<b>", "names": { "en": bad },
        "items": [own(bad, "/x\"y")],
    });
    let menu = ann.api("/menus", json!({ "name": bad, "items": [item] })).await;
    let id = text(&menu["id"]).to_owned();
    let live = json!({ "version": menu["version"] });
    ann.api(&format!("/menus/{id}/publish"), live).await;
    for place in ["header", "footer"] {
        ann.api("/menus/places", json!({ "location": place, "shows": id }))
            .await;
    }
    let mut pages = vec![app.get("/").await.text()];
    for path in ["", "/history", "/preview"] {
        pages.push(ann.get(&format!("/dashboard/menus/{id}{path}")).await.text());
    }
    pages.push(ann.get("/dashboard/menus").await.text());
    pages.push(ann.get("/dashboard/log").await.text());
    for html in pages {
        assert!(!html.contains("<img src=x"), "{html}");
        assert!(!html.contains("\"onclick"), "{html}");
        assert!(!html.contains("/x\"y"), "{html}");
    }
}

/// Menus, their places and their history are in a backup, and come back with it.
#[laravel::test]
async fn a_backup_has_the_menus(_app: Application) {
    use crate::backup::{Site, is_another_database};
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    let app = site.start();
    let mut ann = Browser::new(&app).await;
    app.scope(async || {
        let storage = LaravelStore::new();
        let world = World::default();
        let menu = componentor_core::content::Menu {
            id: world.id(),
            name: "Main".into(),
            items: Vec::new(),
            live: Vec::new(),
            published_at: None,
            trashed_at: None,
        };
        world.insert(&storage, menu.to_record()).await;
        let placement = componentor_core::content::menu::Placement {
            id: world.id(),
            location: "header".into(),
            language: None,
            shows: componentor_core::content::menu::Shows::Menu(menu.id),
        };
        world.insert(&storage, placement.to_record()).await;
    })
    .await;
    ann.cookie = None;
    drop(ann);
    drop(app);
    site.closed().await;
    let before = site.content().await;
    assert_eq!(
        (before.rows["menus"].len(), before.rows["menu_locations"].len()),
        (1, 1)
    );
    let out = tempfile::tempdir().unwrap();
    let to = out.path().join("site.tar");
    site.run(&format!("backup {}", to.display())).await.assert_successful();
    let new = Site::new();
    new.run(&format!("restore {}", to.display())).await.assert_successful();
    let after = new.content().await;
    for table in ["menus", "menu_locations", "changes", "revisions"] {
        assert!(
            after.rows[table]
                .iter()
                .filter(|row| before.rows[table].contains(row))
                .count()
                >= before.rows[table].len(),
            "{table}"
        );
    }
}

/// Two people change the same item, and one of them has no scripts. Both see both, and nothing that was typed is lost.
#[laravel::test]
async fn a_window_that_can_not_be_saved_comes_back_with_what_was_typed(app: Application) {
    let mut ann = ann(&app).await;
    let items = json!([{ "address": "/bread", "names": { "en": "Bread" } }]);
    let made = ann.api("/menus", json!({ "name": "Main", "items": items })).await;
    let (id, item) = (text(&made["id"]).to_owned(), text(&made["items"][0]["id"]).to_owned());
    let (at, api) = (format!("/dashboard/menus/{id}"), format!("/api/v1/menus/{id}"));
    let first = made["version"].to_string();
    let theirs = json!({ "version": made["version"], "name": "Theirs", "items": [{ "id": item, "names": { "en": "Loaves" }, "address": "/loaves" }] });
    let latest = ann.api(&format!("/menus/{id}/change"), theirs).await["version"].to_string();

    let sent = [
        ("version", first.as_str()),
        ("item", item.as_str()),
        ("address", "/bread"),
        ("name:en", "Rolls & <b>"),
    ];
    let again = ann.post(&format!("{at}/item"), &sent).await;
    again
        .assert_ok()
        .assert_see("Someone else has changed this in the meantime, so nothing is saved yet.")
        .assert_see("value=\"Rolls &amp; &lt;b&gt;\"")
        .assert_see("Someone else wrote:</b> <bdi>Loaves</bdi>")
        .assert_see("value=\"/loaves\"")
        .assert_see(&format!("name=\"version\" value=\"{latest}\""));
    assert_eq!(again.text().matches("Someone else wrote:").count(), 1);
    let sent = [("version", first.as_str()), ("name", "Mine")];
    ann.post(&format!("{at}/rename"), &sent)
        .await
        .assert_ok()
        .assert_see("value=\"Mine\"")
        .assert_see("<bdi>Theirs</bdi>");
    // A script stays where it is, and only asks what went wrong.
    let sent = [("version", first.as_str()), ("name", "Mine"), ("by_script", "yes")];
    ann.post(&format!("{at}/rename"), &sent).await.assert_redirect_to(&at);
    // An address that isn't one is no reason to type it all again either.
    let sent = [
        ("version", latest.as_str()),
        ("item", item.as_str()),
        ("address", "bread rolls"),
        ("name:en", "Rolls"),
    ];
    ann.post(&format!("{at}/item"), &sent)
        .await
        .assert_ok()
        .assert_see("value=\"bread rolls\"");
    // Whoever saves again has seen both.
    let sent = [
        ("version", latest.as_str()),
        ("item", item.as_str()),
        ("address", "/loaves"),
        ("name:en", "Rolls"),
    ];
    ann.post(&format!("{at}/item"), &sent).await.assert_redirect_to(&at);
    let now = ann.get(&api).await.json();
    assert_eq!(
        (&now["items"][0]["names"]["en"], &now["name"]),
        (&json!("Rolls"), &json!("Theirs"))
    );

    // Somebody has removed it. What was typed is there to be copied.
    ann.post(&format!("{at}/step"), &[("do", &format!("remove:{item}"))])
        .await;
    let seen = now["version"].to_string();
    let sent = [
        ("version", seen.as_str()),
        ("item", item.as_str()),
        ("address", "/loaves"),
        ("name:en", "Buns"),
    ];
    let gone = ann.post(&format!("{at}/item"), &sent).await;
    gone.assert_ok()
        .assert_see("What you had open isn’t there any more.")
        .assert_see("value=\"Buns\"")
        .assert_dont_see("name=\"item\" value=\"\"");
    assert!(!gone.text().contains(">Save</button>"));
}
