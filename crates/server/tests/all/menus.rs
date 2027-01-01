//! Menus: the pages of the dashboard, what visitors see, and what a connected AI tool can do (record 0013).

use std::sync::{Arc, Mutex};

use componentor_core::content::language::{self, Language};
use componentor_storage_conformance::{World, apply};
use componentor_store_laravel::LaravelStore;
use laravel::db::{self, col, values};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value as Json, json};

use crate::mcp::let_ai_publish;
use crate::media::keep_files_apart;
use crate::photos::photo;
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
    app.get("/").await.assert_dont_see("class=\"open-menu\"");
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
    assert_eq!(html.matches("aria-current=").count(), 1);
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
    app.get("/").await.assert_dont_see("class=\"open-menu\"");
}

/// The server decides when a menu is too long for a line.
#[laravel::test]
async fn a_long_menu_is_a_button_everywhere(app: Application) {
    let mut ann = ann(&app).await;
    page(&mut ann, "Bread").await;
    let few: Vec<_> = (1..=3).map(|number| own(&format!("Page {number}"), "/x")).collect();
    let menu = shown(&mut ann, "header", few.into()).await;
    app.get("/").await.assert_dont_see("class=\"is-long\"");
    let many: Vec<_> = (1..=20).map(|number| own(&format!("Page {number}"), "/x")).collect();
    let at = format!("/menus/{}", text(&menu["id"]));
    let edit = json!({ "version": menu["version"], "items": many });
    let menu = ann.api(&format!("{at}/change"), edit).await;
    app.get("/").await.assert_dont_see("class=\"is-long\"");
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
    let nothing = ann.get("/dashboard/menus").await;
    nothing.assert_see("No menus yet");
    // The form is right there, once.
    let html = nothing.text();
    let (_, inside) = html.split_once("No menus yet").unwrap();
    let forms = html.matches("action=\"/dashboard/menus\"").count();
    assert_eq!((forms, inside.matches("name=\"from_pages\"").count()), (1, 1));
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

    let own = [
        ("to", "last"),
        ("leads", "address"),
        ("address", "example.com/shop"),
        ("name:en", " The  shop "),
    ];
    for form in [&[("to", "last"), ("leads", "front")][..], &own] {
        // One goes on choosing, and can take it back.
        let added = ann.post(&format!("{at}/add"), form).await;
        added.assert_redirect_to(format!("{at}/pick?to=last&find="));
        ann.follow(&added)
            .await
            .assert_see("is in the menu.")
            .assert_see("Undo");
    }
    let menu = ann.get(&api).await.json();
    assert_eq!(menu["items"][3]["address"], "https://example.com/shop");
    assert_eq!(menu["items"][3]["names"]["en"], "The shop");
    // What can't be is explained, and changes nothing.
    for (address, name, says) in [
        ("javascript:alert(1)", "Bad", "That address can’t be used."),
        ("//example.com", "Bad", "That address can’t be used."),
        ("example.com", " ", "Write a name too"),
    ] {
        let form = [
            ("to", "last"),
            ("leads", "address"),
            ("address", address),
            ("name:en", name),
        ];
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
    let removed = ann
        .post(&format!("{at}/step"), &[("do", &step("remove", &second))])
        .await;
    ann.follow(&removed)
        .await
        .assert_see("Contact is removed from the menu.");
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
    its_look(&preview);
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

/// The items of a menu as someone reads them, such as `Bread(Rye) Contact`.
fn shape(items: &Json) -> String {
    let one = |item: &Json| {
        let name = item["names"]["en"]
            .as_str()
            .or(item["title"].as_str())
            .unwrap_or("Home");
        match shape(&item["items"]).as_str() {
            "" => name.to_owned(),
            under => format!("{name}({under})"),
        }
    };
    items.as_array().unwrap().iter().map(one).collect::<Vec<_>>().join(" ")
}

/// How a page offers to take back what was just done: the fields of the form at its top.
fn undo_of(page: &TestResponse) -> Vec<(String, String)> {
    let html = page.text();
    let form = html.split("<form class=\"buttons\"").nth(1).unwrap();
    let form = form.split("</form>").next().unwrap();
    let attribute = |tag: &str, name: &str| {
        let value = tag.split(&format!("{name}=\"")).nth(1)?.split('"').next();
        value.map(str::to_owned)
    };
    form.split("<input ")
        .skip(1)
        .filter_map(|tag| Some((attribute(tag, "name")?, attribute(tag, "value")?)))
        .collect()
}

/// Something new comes where one asked for it, and the next after it.
#[laravel::test]
async fn something_is_added_in_its_place(app: Application) {
    let mut ann = ann(&app).await;
    let about = page(&mut ann, "About").await;
    let jobs = ann.write("page", "Jobs", "Text").await;
    let bread = json!({ "address": "/bread", "names": { "en": "Bread" }, "items": [own("Rye", "/rye")] });
    let items = json!([bread, own("Cakes", "/cakes")]);
    let menu = ann.api("/menus", json!({ "name": "Main", "items": items })).await;
    let at = format!("/dashboard/menus/{}", text(&menu["id"]));
    let api = format!("/api/v1/menus/{}", text(&menu["id"]));
    let [bread, cakes] = [0, 1].map(|index| text(&menu["items"][index]["id"]).to_owned());
    let entry = |entry: &Json| format!("entry:{}", text(&entry["id"]));

    let there = ann.get(&at).await;
    there
        .assert_see("Add below")
        .assert_see("Add under")
        .assert_see("Duplicate");
    let picking = ann.get(&format!("{at}/pick?to=under:{bread}")).await;
    picking
        .assert_see("Under Bread")
        .assert_see("About")
        .assert_see("status-draft")
        .assert_dont_see("In the menu");
    ann.get(&format!("{at}/pick?to=first&find=abo"))
        .await
        .assert_see("About")
        .assert_dont_see("Jobs");
    // What looks like an address is offered as one, with a name.
    ann.get(&format!("{at}/pick?to=first&find=%2Fshop%2Four-bread%3Fa"))
        .await
        .assert_see("Our bread")
        .assert_see("Add the address");
    ann.get(&format!("{at}/pick?find=javascript%3Aalert(1)"))
        .await
        .assert_see("That address can’t be used.");

    let leads = entry(&about);
    let add = [("to", "first"), ("leads", leads.as_str()), ("find", "o")];
    let added = ann.post(&format!("{at}/add"), &add).await;
    let next = added.header("location").unwrap().to_owned();
    assert!(next.contains("to=below%3A") && next.ends_with("&find=o"), "{next}");
    let picking = ann.follow(&added).await;
    picking
        .assert_see("About is in the menu.")
        .assert_see("After About")
        .assert_see("In the menu");
    let undo = undo_of(&picking);
    let to = next.split("to=").nth(1).unwrap().split('&').next().unwrap();
    let (to, under) = (to.replace("%3A", ":"), format!("under:{bread}"));
    ann.post(&format!("{at}/add"), &[("to", &to), ("leads", &entry(&jobs))])
        .await;
    ann.post(&format!("{at}/add"), &[("to", &under), ("leads", "front")])
        .await;
    let now = async |ann: &mut Browser<'_>| shape(&ann.get(&api).await.json()["items"]);
    assert_eq!(now(&mut ann).await, "About Jobs Bread(Rye Home) Cakes");
    // Taking it back is about that one, whatever came after it, and one goes on choosing where it was.
    let undo: Vec<_> = undo
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let undone = ann.post(&format!("{at}/undo"), &undo).await;
    undone.assert_redirect_to(format!("{at}/pick?to=first&find=o"));
    assert_eq!(now(&mut ann).await, "Jobs Bread(Rye Home) Cakes");

    // A copy has everything under it, and ids of its own.
    let copied = ann
        .post(&format!("{at}/step"), &[("do", &format!("copy:{bread}"))])
        .await;
    ann.follow(&copied).await.assert_see("Bread is duplicated.");
    assert_eq!(now(&mut ann).await, "Jobs Bread(Rye Home) Bread(Rye Home) Cakes");
    // What it should be beside is gone.
    ann.post(&format!("{at}/step"), &[("do", &format!("remove:{cakes}"))])
        .await;
    let below = format!("below:{cakes}");
    let gone = ann
        .post(&format!("{at}/add"), &[("to", &below), ("leads", "front")])
        .await;
    ann.follow(&gone).await.assert_see("Last in the menu");
    assert_eq!(now(&mut ann).await, "Jobs Bread(Rye Home) Bread(Rye Home)");
    // Nothing is under an item on the third level.
    let b = json!({ "address": "/b", "names": { "en": "B" }, "items": [own("C", "/c")] });
    let a = json!({ "address": "/a", "names": { "en": "A" }, "items": [b] });
    let deep = ann.api("/menus", json!({ "name": "Deep", "items": [a] })).await;
    let c = text(&deep["items"][0]["items"][0]["items"][0]["id"]).to_owned();
    let (at, under) = (format!("/dashboard/menus/{}", text(&deep["id"])), format!("under:{c}"));
    ann.get(&at).await.assert_dont_see(&under);
    ann.post(&format!("{at}/add"), &[("to", &under), ("leads", "front")])
        .await;
    let api = format!("/api/v1/menus/{}", text(&deep["id"]));
    assert_eq!(shape(&ann.get(&api).await.json()["items"]), "A(B(C))");
}

/// An item leads to something else, and is the same item.
#[laravel::test]
async fn an_item_leads_to_something_else(app: Application) {
    let mut ann = ann(&app).await;
    let about = page(&mut ann, "About").await;
    let contact = page(&mut ann, "Contact").await;
    let items = json!([{ "entry": about["id"], "items": [own("Rye", "/rye")] }, own("Shop", "/shop")]);
    let menu = ann.api("/menus", json!({ "name": "Main", "items": items })).await;
    let at = format!("/dashboard/menus/{}", text(&menu["id"]));
    let api = format!("/api/v1/menus/{}", text(&menu["id"]));
    let [first, shop] = [0, 1].map(|index| text(&menu["items"][index]["id"]).to_owned());
    let [to_about, to_contact] = [&about, &contact].map(|entry| format!("entry:{}", text(&entry["id"])));
    ann.get(&format!("{at}/pick?to=item:{first}"))
        .await
        .assert_see("Choose what About leads to.")
        .assert_see("Leads here now");
    let mut version = menu["version"].to_string();
    // Without a name of its own it follows what it leads to, and an address gets the name that it showed until then.
    for (item, leads, address, names) in [
        (&first, to_contact.as_str(), "", json!({})),
        (&first, "front", "", json!({})),
        (&first, &to_about, "", json!({})),
        (&first, "address", "example.com", json!({ "en": "About" })),
        (&first, &to_contact, "", json!({ "en": "About" })),
        (&shop, &to_about, "", json!({ "en": "Shop" })),
    ] {
        let to = format!("item:{item}");
        let mut form = vec![
            ("to", to.as_str()),
            ("item", item),
            ("version", &version),
            ("leads", leads),
        ];
        if !address.is_empty() {
            form.push(("address", address));
        }
        let led = ann.post(&format!("{at}/lead"), &form).await;
        ann.follow(&led).await.assert_see("leads somewhere else now.");
        let now = ann.get(&api).await.json();
        let there = &now["items"][usize::from(item == &shop)];
        assert_eq!((&there["id"], &there["names"]), (&json!(item), &names), "{leads}");
        assert_eq!(now["items"][0]["items"][0]["names"]["en"], "Rye");
        version = now["version"].to_string();
    }
    // The window with everything about an item does it too, as one change that is undone as one.
    let form = [
        ("version", version.as_str()),
        ("item", &shop),
        ("leads", "address"),
        ("address", "/shop"),
        ("name:en", "Our shop"),
    ];
    ann.post(&format!("{at}/item"), &form).await.assert_redirect_to(&at);
    assert_eq!(ann.get(&api).await.json()["items"][1]["address"], "/shop");
    let history = ann.get(&format!("{api}/history")).await.json();
    let change = text(&history["changes"][0]["change"]).to_owned();
    ann.post(&format!("{at}/undo"), &[("change", &change)]).await;
    let before = ann.get(&api).await.json()["items"][1].clone();
    assert_eq!(
        (&before["entry"], &before["names"]["en"]),
        (&about["id"], &json!("Shop"))
    );
    let bad = [
        ("item", shop.as_str()),
        ("version", &version),
        ("leads", "address"),
        ("address", "javascript:alert(1)"),
    ];
    let bad = ann.post(&format!("{at}/lead"), &bad).await;
    ann.follow(&bad).await.assert_see("That address can’t be used.");
}

/// A copy of a menu is a draft with a name of its own, and shows nowhere.
#[laravel::test]
async fn a_menu_is_duplicated(app: Application) {
    let mut ann = ann(&app).await;
    // Visitors get a header once there is something to read.
    page(&mut ann, "Bread").await;
    let items = json!([{ "address": "/bread", "names": { "en": "Bread" }, "items": [own("Rye", "/rye")] }]);
    let menu = shown(&mut ann, "header", items).await;
    let at = format!("/dashboard/menus/{}", text(&menu["id"]));
    ann.get("/dashboard/menus").await.assert_see("Duplicate");
    for name in ["Copy of Main", "Copy of Main (2)"] {
        let copied = ann.post(&format!("{at}/copy"), &[]).await;
        ann.follow(&copied)
            .await
            .assert_see("This is a copy of Main.")
            .assert_see(&format!(">{name}</h1>"));
        let id = copied.header("location").unwrap().rsplit('/').next().unwrap();
        let copy = ann.get(&format!("/api/v1/menus/{id}")).await.json();
        assert_eq!((&copy["state"], &copy["shown_in"]), (&json!("draft"), &json!([])));
        assert_eq!(shape(&copy["items"]), "Bread(Rye)");
        assert_ne!(copy["items"][0]["id"], menu["items"][0]["id"]);
    }
    assert_eq!(header(&app.get("/").await).len(), 2);
    let mut bo = invited(&mut ann, BO, "author").await;
    bo.post(&format!("{at}/copy"), &[]).await.assert_status(403);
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

    // A copy is the same items without their ids, and something new is put in its place in the list.
    let us = json!({ "entry": about["id"], "names": { "en": "Us" } });
    let food = json!({ "name": "Food", "items": [own("Bread", "/bread"), us] });
    let food = claude.call("save_menu", food).await;
    let [bread, us] = [0, 1].map(|index| food["items"][index].clone());
    let copy = json!({ "entry": us["entry"], "names": us["names"] });
    let items = json!([{ "id": bread["id"] }, own("New", "/new"), { "id": us["id"] }, copy]);
    let edit = json!({ "id": food["id"], "version": food["version"], "items": items });
    let saved = claude.call("save_menu", edit).await;
    assert_eq!(shape(&saved["items"]), "Bread New Us Us");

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
        ("leads", "address"),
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
        ("leads", "address"),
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
        ("leads", "address"),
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
        ("leads", "address"),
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

/// What a header is made of, with everything that an item can have. Only a site that uses it sends anything for it.
#[laravel::test]
async fn an_item_opens_a_wide_panel(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    page(&mut ann, "Bread").await;
    let plain = app.get("/").await.text();
    let style = |html: &str| -> usize {
        html.split("<style>")
            .skip(1)
            .map(|rest| rest.find("</style>").unwrap())
            .sum()
    };

    let picture = ann.upload("rye.png", photo(1300, 900, 1)).await;
    let with = |mut item: Json, more: Json| {
        item.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        item
    };
    let rye = with(own("Rye", "/rye"), json!({ "about": { "en": "Dark & dense" } }));
    let loaves = with(
        own("Loaves", "/loaves"),
        json!({ "picture": picture["id"], "items": [rye] }),
    );
    let gifts = with(
        own("Gifts", "https://example.com/gifts?a=b#c"),
        json!({ "new_tab": true }),
    );
    let shop = json!({ "heading": true, "names": { "en": "Shop" }, "opens": "panel", "items": [loaves, gifts] });
    let cart = with(own("Cart", "/cart"), json!({ "icon": "cart", "icon_only": true }));
    let empty = json!({ "heading": true, "names": { "en": "Empty shelf" } });
    let menu = shown(&mut ann, "header", json!([shop, cart, empty])).await;

    let seen = app.get("/").await;
    let links = [
        "Loaves /loaves",
        "Rye /rye",
        "Gifts https://example.com/gifts?a=b#c",
        " /cart",
    ];
    assert_eq!(header(&seen), links);
    let html = seen.text().replace("&#x2f;", "/");
    assert_eq!(html.matches("class=\"panel\"").count(), 1);
    assert!(
        html.contains("<button class=\"is-label\" type=\"button\" popovertarget=\"menu-1\">Shop"),
        "{html}"
    );
    assert!(html.contains("target=\"_blank\" rel=\"noopener\""), "{html}");
    let [shape, other] = ["cart", "gift"].map(|icon| &*componentor_core::icons::find(icon).unwrap().path);
    assert!(
        html.contains(shape) && !html.contains(other),
        "only the icons that the page shows"
    );
    assert!(
        html.contains("title=\"Cart\"") && html.contains("<span class=\"only-heard\">Cart</span>"),
        "{html}"
    );
    let image = html.split("<img ").nth(1).unwrap().split('>').next().unwrap();
    for says in ["width=\"", "height=\"", "loading=\"lazy\"", "alt=\"\""] {
        assert!(image.contains(says), "{image}");
    }
    seen.assert_see("Dark &amp; dense")
        .assert_see("opens in a new tab")
        .assert_dont_see("Empty shelf")
        .assert_dont_see("href=\"\"");
    assert!(
        style(&html) > style(&plain) + 1000,
        "a site without any of it gets no more than before"
    );

    // The dashboard says which one opens so, and what is a column of it.
    let at = format!("/dashboard/menus/{}", text(&menu["id"]));
    let tree = ann.get(&at).await;
    for says in ["Wide panel", "Only a heading", "Open in a new tab"] {
        tree.assert_see(says);
    }
    // A picture that is in use here isn't taken for one that nobody uses.
    let picture = ann.get(&format!("/dashboard/media/{}", text(&picture["id"]))).await;
    picture.assert_see("Main");
    // The footer has room for lists only.
    ann.api("/menus/places", json!({ "location": "header", "shows": "nothing" }))
        .await;
    ann.api("/menus/places", json!({ "location": "footer", "shows": menu["id"] }))
        .await;
    let html = app.get("/").await.text();
    let html = html.split("</style>").last().unwrap();
    assert!(
        !html.contains("panel") && !html.contains("popovertarget") && !html.contains("<img"),
        "{html}"
    );
}

/// What is said about a menu that is published is true: without a published page visitors only see the start page.
#[laravel::test]
async fn a_menu_waits_for_a_page_to_be_seen(app: Application) {
    let mut ann = ann(&app).await;
    let menu = ann
        .api("/menus", json!({ "name": "Main", "items": [own("Shop", "/shop")] }))
        .await;
    let id = text(&menu["id"]);
    let at = format!("/dashboard/menus/{id}");
    let mut publish = async |place: &str| {
        let shows = [("location", "header"), ("shows", place), ("back", id)];
        let placed = ann.post("/dashboard/menus/place", &shows).await;
        let placed = ann.follow(&placed).await;
        let seen = version(&placed);
        let live = ann.post(&format!("{at}/publish"), &[("version", &seen)]).await;
        let live = ann.follow(&live).await;
        let again = ann.post("/dashboard/menus/place", &shows).await;
        (live, ann.follow(&again).await)
    };
    let later = "Visitors see it when the site has a published page or post.";
    let (live, placed) = publish(id).await;
    live.assert_see(&format!("Published. {later}"));
    placed.assert_see(&format!("Saved. {later}"));
    page(&mut ann, "About").await;
    let shows = [("location", "header"), ("shows", id), ("back", id)];
    let placed = ann.post("/dashboard/menus/place", &shows).await;
    ann.follow(&placed).await.assert_see("Saved. Visitors see it now.");
}

/// Choosing what an item or a link leads to is as many questions for eight types as for two.
#[laravel::test]
async fn choosing_asks_no_more_when_there_are_many_types(app: Application) {
    // What is kept for a while stays for as long as this takes.
    app.freeze_second();
    let mut ann = ann(&app).await;
    let menu = ann.api("/menus", json!({ "name": "Main", "items": [] })).await;
    let pages = [
        format!("/dashboard/menus/{}/pick?to=last&find=", text(&menu["id"])),
        format!("/dashboard/menus/{}/pick?to=last&find=bread", text(&menu["id"])),
        "/dashboard/leads?find=".to_owned(),
        "/dashboard/leads?find=bread".to_owned(),
        "/dashboard/leads?to=posts&find=bread".to_owned(),
    ];
    let asked = Arc::new(Mutex::new(Vec::new()));
    let hearing = asked.clone();
    // Only what is read. Nobody waits for some of what is written, such as how much a person has asked for, and it can come later.
    db::listen(move |query| {
        if query.sql.starts_with("select ") {
            hearing.lock().unwrap().push(query.sql.clone());
        }
    });
    let (mut number, mut counts) = (0, Vec::new());
    for more in [2, 6] {
        for _ in 0..more {
            number += 1;
            let name = format!("kind-{number}");
            own_type(&LaravelStore::new(), &name, json!({ "plural": name }), json!({})).await;
            for title in ["Rye bread", "Wheat bread"] {
                let entry = ann.write(&name, title, "Text").await;
                if title.starts_with("Rye") {
                    ann.act(&entry, "publish").await;
                }
            }
        }
        let mut each = Vec::new();
        for page in &pages {
            // Once for what is read only the first time.
            ann.get(page).await;
            asked.lock().unwrap().clear();
            let found = ann.get(page).await;
            each.push(std::mem::take(&mut *asked.lock().unwrap()));
            found.assert_ok();
            // A menu shows some of every type, and a link the first ones of all of them.
            let least = if page.contains("/pick") { number } else { 1 };
            assert!(found.text().matches("bread").count() >= least, "{page}");
        }
        counts.push(each);
    }
    for (page, (few, many)) in pages.iter().zip(counts[0].iter().zip(&counts[1])) {
        assert_eq!(
            few.len(),
            many.len(),
            "{page}\n{}\n\n{}",
            few.join("\n"),
            many.join("\n")
        );
    }
}

/// Whoever writes a link finds the pages of the site by their titles, with the address that each of them has.
#[laravel::test]
async fn a_link_finds_the_pages_of_the_site(app: Application) {
    let mut ann = ann(&app).await;
    page(&mut ann, "Opening hours").await;
    let post = ann.write("post", "Our hours in May", "Text").await;
    ann.act(&post, "publish").await;
    ann.api("/content/page", json!({ "title": "Hours at night", "slug": "night" }))
        .await;
    ann.write("page", "Hours without an address", "Text").await;
    let mut find = async |query: &str| ann.get(&format!("/dashboard/leads?{query}")).await.json();
    let all = |json: &Json| -> Vec<String> {
        let found = json["found"].as_array().unwrap();
        found
            .iter()
            .map(|one| {
                let state = one["state"][1].as_str().unwrap_or("-");
                format!(
                    "{} {} {} {state}",
                    text(&one["name"]),
                    text(&one["kind"]),
                    text(&one["address"])
                )
            })
            .collect()
    };
    let hours = find("find=hours").await;
    let mut found = all(&hours);
    found.sort();
    assert_eq!(
        found,
        [
            "Hours at night Page /night Draft",
            "Opening hours Page /opening-hours -",
            "Our hours in May Post /post/our-hours-in-may -",
        ]
    );
    assert!(text(&hours["says"]).starts_with("What has no address yet"), "{hours}");
    // The front page has two names, and both find it.
    for words in ["home", "front"] {
        assert_eq!(all(&find(&format!("find={words}")).await), ["Home Front page / -"]);
    }
    // A page in another language isn't one of these.
    let other = find("find=hours&language=nb").await;
    assert_eq!(all(&other), Vec::<String>::new());
    let nothing = find("find=qqq").await;
    assert!(
        all(&nothing).is_empty() && !text(&nothing["says"]).is_empty(),
        "{nothing}"
    );

    // What an address leads to.
    for (at, name) in [
        ("/", Some("Home")),
        ("/opening-hours", Some("Opening hours")),
        ("/opening-hours?a=b%23top", Some("Opening hours")),
        ("/night", None),
        ("/nowhere", None),
        ("//example.com", None),
        ("https://example.com/opening-hours", None),
    ] {
        assert_eq!(find(&format!("at={at}")).await["at"]["name"].as_str(), name, "{at}");
    }
    let mut stranger = Browser::new(&app).await;
    stranger.get("/dashboard/leads?find=hours").await.assert_status(401);
}

/// Everything about an item without scripts: its form, and a page for its icon and one for its picture.
#[laravel::test]
async fn more_choices_for_an_item_are_forms(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let bread = ann.upload("bread.png", photo(400, 300, 1)).await;
    let menu = ann
        .api("/menus", json!({ "name": "Main", "items": [own("Shop", "/shop")] }))
        .await;
    let at = format!("/dashboard/menus/{}", text(&menu["id"]));
    let api = format!("/api/v1/menus/{}", text(&menu["id"]));
    let item = text(&menu["items"][0]["id"]).to_owned();
    // All of it is in sight at once.
    let window = ann.get(&at).await;
    for choice in ["How it opens", "Icon", "Open in a new tab", "Who sees it"] {
        window.assert_see(choice);
    }
    assert!(!window.text().contains("<details class=\"item-more"));

    let icons = ann.get(&format!("{at}/icon?to=item:{item}")).await;
    icons
        .assert_see("The icon of Shop")
        .assert_see("No icon")
        .assert_see("Cart");
    let found = ann.get(&format!("{at}/icon?to=item:{item}&find=trolley")).await;
    found.assert_see("Cart").assert_dont_see("Calendar");
    ann.get(&format!("{at}/icon?to=item:{item}&find=qqq"))
        .await
        .assert_dont_see("Cart");
    let to = format!("item:{item}");
    let mut seen = menu["version"].to_string();
    for (name, value) in [("icon", "cart"), ("picture", text(&bread["id"]))] {
        let form = [("to", to.as_str()), ("item", &item), ("version", &seen), (name, value)];
        ann.post(&format!("{at}/lead"), &form).await.assert_redirect_to(&at);
        let now = ann.get(&api).await.json();
        assert_eq!(now["items"][0][name], value);
        seen = now["version"].to_string();
    }
    ann.get(&format!("{at}/picture?to=item:{item}"))
        .await
        .assert_see("bread.png")
        .assert_see("Chosen");

    let form = [
        ("version", seen.as_str()),
        ("item", &item),
        ("leads", "heading"),
        ("name:en", "Shop"),
        ("more", "yes"),
        ("about:en", "Everything we bake"),
        ("icon", "cart"),
        ("picture", ""),
        ("opens", "panel"),
        ("seen_by", "everyone"),
    ];
    ann.post(&format!("{at}/item"), &form).await.assert_redirect_to(&at);
    let now = ann.get(&api).await.json()["items"][0].clone();
    assert_eq!(
        now,
        json!({ "id": item, "heading": true, "names": { "en": "Shop" }, "about": { "en": "Everything we bake" },
            "icon": "cart", "opens": "panel", "items": [] })
    );
    ann.get(&at)
        .await
        .assert_see("Nothing is under it, so visitors don’t see it.");
}

/// A tool makes the same as a person, and hears what is wrong.
#[laravel::test]
async fn a_tool_makes_a_panel(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    let claude = Tool::connect(&mut ann, &EVERYTHING).await;
    let under = json!([{ "address": "/rye", "names": { "en": "Rye" }, "icon": "leaf", "new_tab": true }]);
    let shop = json!({ "heading": true, "names": { "en": "Shop" }, "about": { "en": "Fresh" }, "opens": "panel",
        "seen_by": { "roles": ["editor"] }, "items": under });
    let made = claude
        .call("save_menu", json!({ "name": "Main", "items": [shop] }))
        .await;
    let shop = &made["items"][0];
    assert_eq!((&shop["heading"], &shop["opens"]), (&json!(true), &json!("panel")));
    assert_eq!(shop["seen_by"], json!({ "roles": ["editor"] }));
    // What it leaves out stays.
    let items = json!([{ "id": shop["id"], "opens": "list" }]);
    let edit = json!({ "id": made["id"], "version": made["version"], "items": items });
    let saved = claude.call("save_menu", edit).await;
    let shop = &saved["items"][0];
    assert_eq!((&shop["about"]["en"], &shop["opens"]), (&json!("Fresh"), &Json::Null));
    assert_eq!(shop["items"][0]["icon"], "leaf");
    for (wrong, says) in [
        (json!({ "icon": "no-such-icon" }), "`icon`"),
        (json!({ "seen_by": { "roles": ["no-such-role"] } }), "editor"),
        (json!({ "picture": made["id"] }), "picture"),
        (json!({ "opens": "sideways" }), "`panel`"),
        (json!({ "address": "javascript:alert(1)" }), "https://"),
    ] {
        let mut item = own("x", "/x");
        item.as_object_mut().unwrap().extend(wrong.as_object().unwrap().clone());
        let error = claude
            .try_call("save_menu", json!({ "name": "Bad", "items": [item] }))
            .await;
        let error = error.unwrap_err();
        assert!(text(&error["message"]).contains(says), "{says}: {error}");
    }
}

/// A page that a cache may keep for everyone who gets the same.
fn may_be_kept(page: &TestResponse) -> String {
    assert_eq!(page.header("cache-control"), Some("public, no-cache"));
    page.assert_header_missing("set-cookie");
    page.header("etag").unwrap().to_owned()
}

/// Whether a cache keeps this page apart for those with another cookie.
fn asks_for_cookies(page: &TestResponse) -> bool {
    let all = page.headers().get_all("vary").iter();
    all.map(|vary| vary.to_str().unwrap())
        .any(|vary| vary.contains("Cookie"))
}

/// A page for one person, which no cache may keep or take for another.
fn is_for_one(page: &TestResponse) {
    assert_eq!(page.header("cache-control"), Some("private, no-store"));
    assert!(asks_for_cookies(page));
    page.assert_header_missing("etag").assert_header_missing("set-cookie");
}

/// Who sees an item is decided on the server, and nothing that is made for one person gets to another through a cache.
#[laravel::test]
async fn who_sees_an_item_is_decided_for_each_visitor(app: Application) {
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, ("Bo Editor", "bo@example.com"), "editor").await;
    page(&mut ann, "About").await;
    let menu = shown(&mut ann, "header", json!([own("Everyone", "/all")])).await;

    // Where everyone sees the same, nobody's cookie changes anything.
    let seen = app.get("/about").await;
    let tag = may_be_kept(&seen);
    assert!(!asks_for_cookies(&seen));
    let hers = ann.get("/about").await;
    assert_eq!(
        (may_be_kept(&hers), asks_for_cookies(&hers), hers.text()),
        (tag.clone(), false, seen.text())
    );
    let request = app.get("/about").header("if-none-match", &tag);
    assert_eq!(ann.send(request).await.status().as_u16(), 304);

    let only = |name: &str, address: &str, seen_by: Json| {
        let mut item = own(name, address);
        item["seen_by"] = seen_by;
        item
    };
    let mut members = only("Members", "/members", json!("signed_in"));
    members["items"] = json!([own("Secret plans", "/members/plans")]);
    let items = json!([
        own("Everyone", "/all"),
        members,
        only("Join", "/join", json!("signed_out")),
        only("Editors", "/editors", json!({ "roles": ["editor"] })),
    ]);
    let id = text(&menu["id"]);
    let edit = json!({ "version": menu["version"], "items": items });
    let menu = ann.api(&format!("/menus/{id}/change"), edit).await;
    ann.api(&format!("/menus/{id}/publish"), json!({ "version": menu["version"] }))
        .await;

    let (visitors, members, editors) = (
        ["Everyone /all", "Join /join"],
        ["Everyone /all", "Members /members", "Secret plans /members/plans"],
        [
            "Everyone /all",
            "Members /members",
            "Secret plans /members/plans",
            "Editors /editors",
        ],
    );
    for path in ["/", "/about"] {
        let seen = app.get(path).await;
        let tag = may_be_kept(&seen);
        assert_eq!(
            (header(&seen), asks_for_cookies(&seen)),
            (visitors.map(str::to_owned).to_vec(), true)
        );
        for hidden in ["Members", "Secret", "Editors", "/editors"] {
            seen.assert_dont_see(hidden);
        }
        let again = app.get(path).header("if-none-match", &tag).await;
        assert_eq!((again.status().as_u16(), asks_for_cookies(&again)), (304, true));
        for (who, sees) in [(&mut ann, &members[..]), (&mut bo, &editors[..])] {
            let seen = who.get(path).await;
            is_for_one(&seen);
            assert_eq!(header(&seen), sees);
            // The copy that a cache has of the page for visitors is never "still right" for somebody who is signed in.
            let asked = who.send(app.get(path).header("if-none-match", &tag)).await;
            is_for_one(&asked);
            assert_eq!((asked.status().as_u16(), header(&asked)), (200, header(&seen)));
        }
    }
    // The page that says that something isn't there has the menu too.
    let missing = app.get("/no-such-page").await;
    assert_eq!((missing.status().as_u16(), asks_for_cookies(&missing)), (404, true));
    missing
        .assert_header("cache-control", "public, no-cache")
        .assert_dont_see("Members");
    let hers = ann.get("/no-such-page").await;
    assert_eq!(hers.status().as_u16(), 404);
    is_for_one(&hers);
    assert_eq!(header(&hers), members);

    // Looking at the site is no use of a session, which would keep somebody signed in.
    let used = || {
        app.scope(async || {
            db::table("sessions")
                .order_by(col("id").asc())
                .pluck::<Timestamp>("last_used_at")
                .await
        })
    };
    let before = Timestamp::from_second(laravel::now().timestamp().as_second() - 7200).unwrap();
    app.scope(async || db::table("sessions").update(values! { last_used_at: before }).await)
        .await
        .unwrap();
    ann.get("/").await.assert_see("Members");
    assert!(used().await.unwrap().iter().all(|at| *at == before));

    // A cookie that means nothing, and one of a session that is over, are a visitor's.
    let visitor = app.get("/").await.text();
    let name = ann.cookie.as_ref().unwrap().split('=').next().unwrap().to_owned();
    let wrong = app.get("/").header("cookie", format!("{name}=nothing")).await;
    may_be_kept(&wrong);
    assert_eq!(wrong.text(), visitor);
    let old = bo.cookie.clone().unwrap();
    app.scope(async || db::table("people").update(values! { session_round: 99 }).await)
        .await
        .unwrap();
    let over = app.get("/").header("cookie", old).await;
    may_be_kept(&over);
    assert_eq!(over.text(), visitor);
}

/// The preview shows a menu as those see it who see something else.
#[laravel::test]
async fn a_menu_is_previewed_as_somebody(app: Application) {
    let mut ann = ann(&app).await;
    let mut item = own("Editors", "/editors");
    item["seen_by"] = json!({ "roles": ["editor"] });
    let items = json!([own("Everyone", "/all"), item]);
    let menu = ann.api("/menus", json!({ "name": "Main", "items": items })).await;
    let at = format!("/dashboard/menus/{}/preview", text(&menu["id"]));
    let seen = ann.get(&at).await;
    assert_eq!(header(&seen), ["Everyone /all"]);
    seen.assert_see("Seen by")
        .assert_see("Signed out")
        .assert_see("?as=role%3Aeditor");
    assert_eq!(header(&ann.get(&format!("{at}?as=user")).await), ["Everyone /all"]);
    let editor = ann.get(&format!("{at}?as=role%3Aeditor")).await;
    assert_eq!(header(&editor), ["Everyone /all", "Editors /editors"]);
    assert_eq!(
        header(&ann.get(&format!("{at}?as=role%3Aadministrator")).await),
        ["Everyone /all"]
    );
    let tree = ann.get(&format!("/dashboard/menus/{}", text(&menu["id"]))).await;
    tree.assert_see("Only Editor")
        .assert_see("The page itself is open to whoever has its address.");
}
