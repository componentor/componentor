//! Icon sets of the site's own: bringing them from files that nobody trusts, choosing one, and deleting it (record 0014).

use componentor_storage_conformance::World;
use componentor_store_laravel::LaravelStore;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value as Json, json};

use crate::support::*;
use crate::tool::*;

const PAGE: &str = "/dashboard/icons";

pub fn svg(inside: &str) -> String {
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">{inside}</svg>"#)
}

pub fn line() -> String {
    svg(r#"<path fill="none" stroke="black" d="M5 12h14"/>"#)
}

/// Two colors that run into each other, so it has a name inside.
pub fn gradient() -> String {
    svg(
        r##"<linearGradient id="a"><stop stop-color="red"/><stop offset="1" stop-color="blue"/></linearGradient><path fill="url(#a)" d="M1 1h9v9z"/>"##,
    )
}

/// A ZIP file with these files, not packed.
fn zip(files: &[(&str, &str)]) -> Vec<u8> {
    let (mut zip, mut list) = (Vec::new(), Vec::new());
    for (name, file) in files {
        let begins = u32::try_from(zip.len()).unwrap();
        let size = u32::try_from(file.len()).unwrap().to_le_bytes();
        for (mark, into) in [(&b"PK\x03\x04"[..], &mut zip), (&b"PK\x01\x02\x14\x00"[..], &mut list)] {
            into.extend_from_slice(mark);
            into.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            into.extend_from_slice(&[size, size].concat());
            into.extend_from_slice(&u16::try_from(name.len()).unwrap().to_le_bytes());
            into.extend_from_slice(&[0, 0]);
        }
        list.extend_from_slice(&[0; 10]);
        list.extend_from_slice(&begins.to_le_bytes());
        list.extend_from_slice(name.as_bytes());
        zip.extend_from_slice(name.as_bytes());
        zip.extend_from_slice(file.as_bytes());
    }
    let (count, begins) = (u16::try_from(files.len()).unwrap().to_le_bytes(), zip.len());
    zip.extend_from_slice(&list);
    zip.extend_from_slice(b"PK\x05\x06\0\0\0\0");
    zip.extend_from_slice(&[count, count].concat());
    zip.extend_from_slice(&u32::try_from(list.len()).unwrap().to_le_bytes());
    zip.extend_from_slice(&u32::try_from(begins).unwrap().to_le_bytes());
    zip.extend_from_slice(&[0, 0]);
    zip
}

impl Browser<'_> {
    /// Send files with icons, as a page does without scripts, or as its script does with `accept`.
    async fn bring(&mut self, set: &str, files: &[(&str, &[u8])], accept: &str) -> TestResponse {
        let mut form = format!("--x\r\ncontent-disposition: form-data; name=\"set\"\r\n\r\n{set}\r\n").into_bytes();
        for (name, file) in files {
            let head = format!(
                "--x\r\ncontent-disposition: form-data; name=\"files[]\"; filename=\"{name}\"\r\ncontent-type: \
                 image/svg+xml\r\n\r\n"
            );
            form.extend_from_slice(head.as_bytes());
            form.extend_from_slice(file);
            form.extend_from_slice(b"\r\n");
        }
        form.extend_from_slice(b"--x--\r\n");
        let request = self.app.post(format!("{PAGE}/add"));
        let request = request
            .header("content-type", "multipart/form-data; boundary=x")
            .header("accept", accept)
            .header("sec-fetch-site", "same-origin");
        self.send(request.body(form)).await
    }

    async fn sets(&mut self) -> Vec<Json> {
        let answer = self.get("/api/v1/icon-sets").await;
        answer.assert_ok();
        answer.json()["sets"].as_array().unwrap().clone()
    }

    async fn set(&mut self, id: &Json) -> Json {
        let answer = self.get(&format!("/api/v1/icon-sets/{}", id.as_str().unwrap())).await;
        answer.assert_ok();
        answer.json()
    }

    /// A new set with these icons, over the API. Gives the ids in the order of the names.
    async fn new_set(&mut self, name: &str, icons: &[(&str, String)]) -> (String, Vec<String>) {
        let icons: Vec<_> = icons
            .iter()
            .map(|(name, svg)| json!({ "name": name, "svg": svg }))
            .collect();
        let made = self.api("/icon-sets", json!({ "name": name, "icons": icons })).await;
        let id = made["set"]["id"].as_str().unwrap().to_owned();
        let all = self.set(&made["set"]["id"]).await;
        let ids = all["icons"].as_array().unwrap().iter();
        (id, ids.map(|icon| icon["id"].as_str().unwrap().to_owned()).collect())
    }

    /// A menu in the header with these items, for everybody to see.
    async fn header_with(&mut self, items: Json) -> String {
        let menu = self.api("/menus", json!({ "name": "Main", "items": items })).await;
        let id = menu["id"].as_str().unwrap().to_owned();
        let version = json!({ "version": menu["version"] });
        self.api(&format!("/menus/{id}/publish"), version).await;
        self.api("/menus/places", json!({ "location": "header", "shows": id }))
            .await;
        id
    }
}

fn names(set: &Json) -> Vec<&str> {
    let icons = set["icons"].as_array().unwrap();
    icons.iter().map(|icon| icon["name"].as_str().unwrap()).collect()
}

/// Loose files go in one set, a ZIP file becomes one, and what can't be an icon is left out and named.
#[laravel::test]
async fn icons_come_in_as_files(app: Application) {
    let mut ann = ann(&app).await;
    ann.get(PAGE).await.assert_see("No icons of your own yet");
    ann.get("/dashboard/media")
        .await
        .assert_see("href=\"/dashboard/icons\"");
    let hostile = svg(r#"<path d="M1 1h9z"/><script>steal()</script>"#);
    let packed = zip(&[
        ("set/arrow-left.svg", &line()),
        ("set/../../etc/sun_rise.svg", &gradient()),
        ("set/readme.txt", "Hello"),
        ("evil.svg", &hostile),
    ]);
    let heart = line();
    let files = [
        ("Heart.svg", heart.as_bytes()),
        ("bad.svg", hostile.as_bytes()),
        ("Shop signs.zip", &packed[..]),
    ];
    let answer = ann.bring("", &files, "text/html").await;
    let page = ann.follow(&answer).await;
    page.assert_see("One new icon is in “My icons”.")
        .assert_see("2 new icons are in “Shop signs”.")
        .assert_dont_see("notice-danger")
        .assert_see(
            "Left out because they have a script, a link or something else that isn’t safe: bad.svg, evil.svg.",
        );
    let sets = ann.sets().await;
    let called: Vec<_> = sets.iter().map(|set| (&set["name"], &set["count"])).collect();
    assert_eq!(
        called,
        [(&json!("My icons"), &json!(1)), (&json!("Shop signs"), &json!(2))]
    );
    let signs = ann.set(&sets[1]["id"]).await;
    assert_eq!(names(&signs), ["arrow left", "sun rise"]);
    // What came in is nowhere, only what it's made of.
    let all = signs.to_string();
    assert!(!all.contains("steal") && !all.contains("id=\\\"a\\\""), "{all}");

    // The same file once more changes nothing, and another drawing with the same name takes the place of the old one.
    let again = zip(&[("arrow-left.svg", &gradient()), ("sun-rise.svg", &gradient())]);
    let answer = ann.bring("", &[("Shop signs.zip", &again)], "application/json").await;
    answer.assert_ok();
    let came = answer.json();
    assert_eq!((&came["is_problem"], &came["set"]), (&json!(false), &sets[1]["id"]));
    assert_eq!(came["left_out"], Json::Null);
    assert_eq!(
        came["text"],
        "One icon in “Shop signs” is replaced by the new one. One icon was in “Shop signs” already."
    );
    assert_eq!(ann.sets().await.len(), 2);
    let now = ann.set(&sets[1]["id"]).await;
    assert_eq!(now["icons"][0]["id"], signs["icons"][0]["id"]);
    assert_ne!(now["icons"][0]["svg"], signs["icons"][0]["svg"]);

    // Most of it came in, so it went well. What didn't is said beside that.
    let mixed = [("Heart.svg", heart.as_bytes()), ("bad.svg", hostile.as_bytes())];
    let came = ann.bring("", &mixed, "application/json").await.json();
    assert_eq!((&came["is_problem"], &came["set"]), (&json!(false), &sets[0]["id"]));
    assert_eq!(came["text"], "One icon was in “My icons” already.");
    assert!(
        came["left_out"].as_str().unwrap().ends_with("isn’t safe: bad.svg."),
        "{came}"
    );

    // Into a set that is there.
    let into = sets[0]["id"].as_str().unwrap();
    let answer = ann.bring(into, &[("Star.svg", line().as_bytes())], "text/html").await;
    ann.follow(&answer)
        .await
        .assert_see("2 icons")
        .assert_see("Star")
        .assert_see("Heart");
    let found = ann.get(&format!("{PAGE}/{into}?find=sta")).await;
    found
        .assert_see("<span>Star</span>")
        .assert_dont_see("<span>Heart</span>");
}

/// Files that nobody should send leave nothing behind, and the answer says what was wrong.
#[laravel::test]
async fn files_that_are_no_icons_leave_nothing(app: Application) {
    let mut ann = ann(&app).await;
    let bomb = format!(
        "<!DOCTYPE svg [<!ENTITY a \"{}\">]>{}",
        "a".repeat(1000),
        svg("<path d='M1 1h9z'/>&a;")
    );
    for (file, says) in [
        (svg("<path onload='x()' d='M1 1h9z'/>"), "isn’t safe"),
        (svg("<foreignObject><b/></foreignObject>"), "isn’t safe"),
        (svg("<use href='https://example.com/a.svg#b'/>"), "isn’t safe"),
        (
            svg("<image href='data:image/png;base64,iVBORw0KGgo=' width='9' height='9'/>"),
            "another picture inside",
        ),
        (bomb, "isn’t safe"),
        ("<html><script>alert(1)</script></html>".to_owned(), "aren’t SVG files"),
        (String::new(), "aren’t SVG files"),
    ] {
        let answer = ann.bring("", &[("a.svg", file.as_bytes())], "application/json").await;
        answer.assert_ok();
        let came = answer.json();
        assert_eq!(came["is_problem"], true, "{came}");
        assert!(came["text"].as_str().unwrap().contains(says), "{file}: {came}");
    }
    let cut = zip(&[("a.svg", &line())]);
    for (name, file, says) in [
        ("a.zip", &cut[..cut.len() / 2], "This ZIP file can’t be read"),
        ("a.png", &b"\x89PNG\r\n\x1a\n"[..], "only SVG files can be icons"),
    ] {
        let came = ann.bring("", &[(name, file)], "application/json").await.json();
        assert!(came["text"].as_str().unwrap().contains(says), "{name}: {came}");
    }
    let nothing = ann.bring("", &[], "text/html").await;
    ann.follow(&nothing).await.assert_ok();
    assert!(ann.sets().await.is_empty());
}

/// An icon of one's own is chosen like the built-in ones. It has names of its own on the page, and when it's gone the item
/// shows its name.
#[laravel::test]
async fn an_item_shows_an_icon_of_ones_own(app: Application) {
    let mut ann = ann(&app).await;
    let post = ann.write("post", "Bread", "Text").await;
    ann.act(&post, "publish").await;
    let (set, icons) = ann
        .new_set("Signs", &[("bell", gradient()), ("loaf", gradient())])
        .await;
    let [bell, loaf] = &icons[..] else { panic!() };
    let items = json!([
        { "address": "/a", "names": { "en": "Bells" }, "icon": bell },
        { "address": "/b", "names": { "en": "Loaves" }, "icon": loaf, "icon_only": true },
        { "address": "/c", "names": { "en": "Again" }, "icon": loaf },
        { "address": "/d", "names": { "en": "Cart" }, "icon": "cart" },
    ]);
    let menu = ann.header_with(items).await;
    let seen = app.get("/").await.text();
    let ids: Vec<_> = seen
        .split(" id=\"")
        .skip(1)
        .map(|rest| rest.split('"').next().unwrap())
        .collect();
    let mut once = ids.clone();
    once.sort_unstable();
    once.dedup();
    assert_eq!(ids.len(), once.len(), "{ids:?}");
    let painted: Vec<_> = seen
        .split("url(#")
        .skip(1)
        .map(|rest| rest.split(')').next().unwrap())
        .collect();
    assert!(painted.len() >= 3, "{seen}");
    for name in painted {
        assert!(ids.contains(&name), "{name}: {ids:?}");
    }
    assert!(seen.contains("<span class=\"only-heard\">Loaves</span>"), "{seen}");

    // Where one is chosen, the sets are before the built-in icons, and a search finds in all of them.
    let item = ann.get(&format!("/api/v1/menus/{menu}")).await.json()["items"][0]["id"].clone();
    let choose = format!("/dashboard/menus/{menu}/icon?to=item:{}", item.as_str().unwrap());
    let page = ann.get(&choose).await;
    page.assert_ok()
        .assert_see("Built-in")
        .assert_see("Signs")
        .assert_see("bell");
    let text = page.text();
    assert!(text.find("<h2>Signs").unwrap() < text.find("<h2>Built-in").unwrap());
    let page = ann.get(&format!("{choose}&find=loa")).await;
    page.assert_see(loaf).assert_dont_see(bell);

    // Used, so it says where first.
    let ask = ann.get(&format!("{PAGE}/{loaf}/delete")).await;
    ask.assert_see("It’s used here:")
        .assert_see("Main")
        .assert_see("name=\"also_used\"");
    let too_soon = ann.post(&format!("{PAGE}/{loaf}/delete"), &[]).await;
    ann.follow(&too_soon).await.assert_see("Look at where it’s used first.");
    let uses = ann.get(&format!("/api/v1/icon-sets/{set}/uses")).await.json();
    assert_eq!(
        uses,
        json!({ "entries": [], "menus": [{ "id": menu, "name": "Main" }], "design": [], "others": 0 })
    );
    let gone = ann
        .post(&format!("{PAGE}/{loaf}/delete"), &[("also_used", "yes")])
        .await;
    gone.assert_redirect_to(format!("{PAGE}/{set}"));
    ann.follow(&gone).await.assert_see("“loaf” is deleted.");
    let seen = app.get("/").await.text();
    assert!(!seen.contains("only-heard\">Loaves"), "{seen}");
    assert!(seen.contains("Loaves</a>") && seen.contains("Bells"), "{seen}");
    ann.get(&format!("/dashboard/menus/{menu}"))
        .await
        .assert_ok()
        .assert_see("The icon is deleted");

    // The whole set, with the one that is still used.
    let whole = ann.post(&format!("{PAGE}/{set}/delete"), &[("also_used", "yes")]).await;
    whole.assert_redirect_to(PAGE);
    assert!(ann.sets().await.is_empty());
    ann.get("/dashboard/log")
        .await
        .assert_see("Made an icon set:")
        .assert_see("Deleted icons for good:")
        .assert_see("Signs");
}

/// A page that was made in the website builder has the same menus as every other, with the style that they need, and its own
/// style beside it.
#[laravel::test]
async fn a_page_from_the_builder_has_the_menu_with_its_icons(app: Application) {
    let mut ann = ann(&app).await;
    let (_, icons) = ann.new_set("Signs", &[("bell", gradient())]).await;
    let root = json!([{ "type": "core/section", "slots": { "default": [
        { "type": "core/heading", "props": { "text": "Fresh bread", "level": 1 } },
        { "type": "core/icon", "props": { "icon": "wheat" } },
    ] } }]);
    let page = json!({ "title": "Bakery", "slug": "bakery", "content": { "root": root } });
    let page = ann.api("/content/page", page).await;
    ann.act(&page, "publish").await;
    let items = json!([
        { "heading": true, "names": { "en": "Shop" }, "opens": "panel", "icon": icons[0], "items": [
            { "address": "/a", "names": { "en": "Loaves" }, "items": [{ "address": "/b", "names": { "en": "Rye" }, "icon": icons[0] }] },
        ] },
        { "address": "/c", "names": { "en": "Cart" }, "icon": "cart", "icon_only": true },
    ]);
    ann.header_with(items).await;
    let html = app.get("/bakery").await.text();
    let (style, body) = html.split_once("</style>").unwrap();
    assert!(style.contains(".panel"), "{style}");
    let wheat = &*componentor_core::icons::find("wheat").unwrap().path;
    for says in ["Fresh bread", wheat, "class=\"panel\"", ">Rye", "only-heard\">Cart"] {
        assert!(body.contains(says), "{says}: {body}");
    }
    assert_eq!(body.matches("<linearGradient").count(), 3, "{body}");
}

/// An icon of the site's own in the elements of a page: what visitors see, what uses it, and what is left when it's replaced and
/// when it's deleted.
#[laravel::test]
async fn the_elements_of_a_page_show_icons_of_ones_own(app: Application) {
    let mut ann = ann(&app).await;
    let (set, icons) = ann.new_set("Signs", &[("bell", gradient()), ("loaf", line())]).await;
    let [bell, loaf] = &icons[..] else { panic!() };
    let root = json!([{ "type": "core/section", "slots": { "default": [
        { "type": "core/heading", "props": { "text": "Fresh bread", "level": 1 } },
        { "type": "core/icon", "props": { "icon": bell, "description": "Baked today" } },
        { "type": "core/button", "props": { "text": "Order", "link": "/order", "icon": bell } },
        { "type": "core/button", "props": { "label": "To the cart", "link": "/cart", "icon": loaf } },
    ] } }]);
    let page = json!({ "title": "Bakery", "slug": "bakery", "content": { "root": root } });
    let first = ann.api("/content/page", page).await;
    let mut known: Vec<_> = first["icons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|icon| icon["name"].as_str().unwrap())
        .collect();
    known.sort_unstable();
    assert_eq!(known, ["bell", "loaf"]);
    assert!(
        first["icons"][0]["svg"].as_str().unwrap().starts_with("<svg xmlns"),
        "{first}"
    );
    let id = first["id"].as_str().unwrap().to_owned();
    let at = format!("/api/v1/entries/{id}");
    let uses = format!("/api/v1/icon-sets/{set}/uses");

    // A page that nobody has published yet counts too.
    let used = ann.get(&uses).await.json();
    assert_eq!(
        used,
        json!({ "menus": [], "design": [], "others": 0, "entries": [
            { "id": id, "type": "page", "title": "Bakery", "status": "draft", "unpublished_changes": false },
        ] })
    );
    let live = ann.act(&first, "publish").await;
    let html = app.get("/bakery").await.text();
    assert_eq!(
        (
            html.matches("<linearGradient").count(),
            html.matches(" id=\"i-").count()
        ),
        (2, 2),
        "{html}"
    );
    assert!(
        html.contains("aria-label=\"Baked today\"") && !html.contains(bell),
        "{html}"
    );

    // Another drawing is there at once, without anybody touching the page.
    let change = json!({ "set": set, "icons": [{ "name": "bell", "svg": line() }] });
    ann.api("/icon-sets", change).await;
    let html = app.get("/bakery").await.text();
    assert!(!html.contains("<linearGradient") && html.contains("M5 12h14"), "{html}");

    // Taken off the working copy, it's still what visitors see.
    let button = &live["content"]["root"][0]["slots"]["default"][2]["id"];
    let edits = json!([{ "do": "set", "block": button, "settings": { "icon": "" } }]);
    let edited = ann
        .api(
            &format!("/entries/{id}/edits"),
            json!({ "version": live["version"], "edits": edits }),
        )
        .await;
    let used = ann.get(&uses).await.json();
    assert_eq!(used["entries"][0]["unpublished_changes"], true);
    let live = ann.act(&edited["entry"], "publish").await;

    let delete = app.delete(format!("/api/v1/icon-sets/{set}")).json(json!({}));
    let refused = ann.send(delete.header("sec-fetch-site", "same-origin")).await;
    assert_eq!(refused.status(), 422);
    assert!(refused.text().contains("in the page"), "{}", refused.text());
    let ask = ann.get(&format!("{PAGE}/{set}/delete")).await;
    ask.assert_see("It’s used here:")
        .assert_see("Bakery")
        .assert_see(&format!("/dashboard/entries/{id}"));
    ann.post(&format!("{PAGE}/{set}/delete"), &[("also_used", "yes")]).await;
    assert!(ann.sets().await.is_empty());

    // The words are left, and nothing that looks broken.
    let html = app.get("/bakery").await.text();
    for says in [
        "<span>Baked today</span>",
        "<span>Order</span>",
        "<span>To the cart</span>",
    ] {
        assert!(html.contains(says), "{says}: {html}");
    }
    let main = html.split_once("<h1").unwrap().1.split("</main>").next().unwrap();
    assert!(!main.contains("<svg"), "{main}");
    let now = ann.get(&at).await.json();
    let mut gone = [bell, loaf];
    gone.sort_unstable();
    assert_eq!(now["icons"], json!(gone.map(|id| json!({ "id": id, "state": "gone" }))));
    ann.get(&format!("/dashboard/entries/{id}/build")).await.assert_ok();

    // What was taken off comes back as it was, though its icon is gone, and can be published. Nobody loses a button.
    let history = ann.get(&format!("{at}/history")).await.json();
    let changes = history["changes"].as_array().unwrap();
    let edit = changes.iter().find(|change| change["action"] == "edit").unwrap();
    let back = ann
        .api(&format!("/entries/{id}/undo"), json!({ "change": edit["change"] }))
        .await;
    let props = &back["content"]["root"][0]["slots"]["default"][2]["props"];
    assert_eq!((&props["text"], &props["icon"]), (&json!("Order"), &json!(bell)));
    let again = ann.act(&back, "publish").await;
    assert_ne!(again["version"], live["version"]);
    assert!(app.get("/bakery").await.text().contains("<span>Order</span>"));

    // One that never was is a mistake.
    let edits = json!([{ "do": "set", "block": button, "settings": { "icon": set } }]);
    let (status, wrong) = ann
        .try_api(
            &format!("/entries/{id}/edits"),
            json!({ "version": again["version"], "edits": edits }),
        )
        .await;
    assert_eq!(status, 422, "{wrong}");
    assert!(wrong.to_string().contains("which doesn't exist"), "{wrong}");
}

/// The window in the builder where an icon is chosen has the sets of the site, for everybody who writes.
#[laravel::test]
async fn the_builder_finds_the_sets_of_the_site(app: Application) {
    let mut ann = ann(&app).await;
    let (_, icons) = ann.new_set("Signs", &[("bell", gradient()), ("loaf", line())]).await;
    let page = ann.write("page", "Bakery", "Text").await;
    let build = format!("/dashboard/entries/{}/build", page["id"].as_str().unwrap());
    ann.get(&build).await.assert_ok().assert_see("data-bring-icons");
    let found = ann.get(&format!("{PAGE}/found?find=lo")).await.json();
    assert_eq!(
        (&found["sets"][0]["name"], &found["sets"][0]["more"]),
        (&json!("Signs"), &json!(false))
    );
    assert_eq!(found["sets"][0]["icons"].as_array().unwrap().len(), 1);
    assert_eq!(found["sets"][0]["icons"][0]["id"], json!(icons[1]));
    // Those who write their own pages choose icons, and bring none.
    let mut bo = invited(&mut ann, BO, "author").await;
    let sets = bo.get(&format!("{PAGE}/found")).await.json();
    assert_eq!(sets["sets"][0]["icons"].as_array().unwrap().len(), 2);
    let root = json!([{ "type": "core/icon", "props": { "icon": icons[0] } }]);
    let made = bo
        .api("/content/post", json!({ "title": "Mine", "content": { "root": root } }))
        .await;
    assert_eq!(made["icons"][0]["name"], "bell");
    assert_eq!(app.get(format!("{PAGE}/found")).await.status(), 401);
}

/// Those who edit everyone's pages bring icons. The others who write can choose them, and nobody else sees them.
#[laravel::test]
async fn icons_are_for_those_who_edit_everyones_pages(app: Application) {
    let mut ann = ann(&app).await;
    let (set, icons) = ann.new_set("Signs", &[("bell", line())]).await;
    let mut bo = invited(&mut ann, BO, "author").await;
    let page = bo.get(&format!("{PAGE}/{set}")).await;
    page.assert_ok()
        .assert_see("bell")
        .assert_dont_see("data-bring")
        .assert_dont_see("/rename")
        .assert_dont_see("/delete");
    bo.bring("", &[("a.svg", line().as_bytes())], "application/json").await;
    bo.post(&format!("{PAGE}/{set}/rename"), &[("name", "Mine")]).await;
    for id in [&set, &icons[0]] {
        bo.post(&format!("{PAGE}/{id}/delete"), &[("also_used", "yes")]).await;
    }
    let (status, _) = bo
        .try_api(
            "/icon-sets",
            json!({ "name": "Mine", "icons": [{ "name": "a", "svg": line() }] }),
        )
        .await;
    assert_eq!(status, 403);
    let sets = ann.sets().await;
    assert_eq!(
        (sets.len(), &sets[0]["name"], &sets[0]["count"]),
        (1, &json!("Signs"), &json!(1))
    );
    let answer = app.get("/api/v1/icon-sets").await;
    assert_eq!(answer.status(), 401);
    let out = app.get(PAGE).await;
    assert_eq!(out.status(), 303);
}

/// An AI tool adds icons and uses them. It can't replace or delete one that is there.
#[laravel::test]
async fn a_tool_adds_icons(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    let claude = Tool::connect(&mut ann, &EVERYTHING).await;
    let found = claude.call("get_icons", json!({ "find": "shop" })).await;
    assert!(
        found["built_in"].as_array().unwrap().contains(&json!("cart")),
        "{found}"
    );
    let icons = json!([{ "name": "bell", "svg": line() }, { "name": "bad", "svg": "no" }]);
    let made = claude
        .call("save_icon_set", json!({ "name": "Signs", "icons": icons }))
        .await;
    assert_eq!(made["left_out"][0]["name"], "bad");
    let set = made["set"]["id"].clone();
    let more = json!([{ "name": "bell", "svg": gradient() }, { "name": "loaf", "svg": line() }]);
    let saved = claude.call("save_icon_set", json!({ "id": set, "icons": more })).await;
    assert_eq!(saved["left_out"], json!([{ "name": "bell", "why": "is_there" }]));
    assert_eq!(saved["new"][0]["name"], "loaf");
    let renamed = claude.call("save_icon_set", json!({ "id": set, "name": "Shop" })).await;
    assert_eq!(renamed["set"]["name"], "Shop");
    let found = claude.call("get_icons", json!({ "set": set, "find": "lo" })).await;
    assert_eq!(names(&found), ["loaf"]);
    let icon = found["icons"][0]["id"].clone();
    let items = json!([{ "address": "/a", "names": { "en": "A" }, "icon": icon }]);
    let menu = claude
        .call("save_menu", json!({ "name": "Main", "items": items }))
        .await;
    assert_eq!(menu["items"][0]["icon"], icon);
    // On a page it's the same id.
    let content = json!({ "root": [{ "type": "core/icon", "props": { "icon": icon } }] });
    let page = claude
        .call(
            "create_content",
            json!({ "type": "page", "title": "Bakery", "content": content }),
        )
        .await;
    assert_eq!(
        page["icons"],
        json!([{ "id": icon, "state": "there", "name": "loaf" }]),
        "{page}"
    );
    for (tool, wrong) in [
        ("save_icon_set", json!({ "name": "Empty" })),
        ("save_icon_set", json!({ "icons": [{ "name": "x", "svg": line() }] })),
        ("get_icons", json!({ "set": "cart" })),
    ] {
        assert_eq!(claude.try_call(tool, wrong).await.unwrap_err()["code"], "invalid");
    }

    let reads = Tool::connect(&mut ann, &[("read", "on"), ("answer", "allow")]).await;
    reads.call("get_icons", json!({})).await;
    let icons = json!([{ "name": "x", "svg": line() }]);
    reads
        .refused("save_icon_set", json!({ "name": "Mine", "icons": icons }))
        .await;
    ann.get("/dashboard/log")
        .await
        .assert_see("Added icons to a set:")
        .assert_see("Gave an icon set another name:");
}

/// The sets and their history are in a backup, and come back with it.
#[laravel::test]
async fn a_backup_has_the_icons(_app: Application) {
    use componentor_core::content::{IconSet, OwnIcon};

    use crate::backup::{Site, is_another_database};
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    let started = site.start();
    started
        .scope(async || {
            let (storage, world) = (LaravelStore::new(), World::default());
            let set = IconSet {
                id: world.id(),
                name: "Signs".into(),
                count: 1,
            };
            world.insert(&storage, set.to_record()).await;
            let icon = OwnIcon {
                id: world.id(),
                set: set.id,
                name: "bell".into(),
                drawing: app::icons::read(gradient().as_bytes()).ok(),
            };
            assert!(icon.drawing.is_some());
            world.insert(&storage, icon.to_record()).await;
        })
        .await;
    drop(started);
    site.closed().await;
    let before = site.content().await;
    assert_eq!((before.rows["icon_sets"].len(), before.rows["icons"].len()), (1, 1));
    let out = tempfile::tempdir().unwrap();
    let to = out.path().join("site.tar");
    site.run(&format!("backup {}", to.display())).await.assert_successful();
    let new = Site::new();
    new.run(&format!("restore {}", to.display())).await.assert_successful();
    let after = new.content().await;
    for table in ["icon_sets", "icons", "changes", "revisions"] {
        for row in &before.rows[table] {
            assert!(after.rows[table].contains(row), "{table}");
        }
    }
}
