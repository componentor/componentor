//! A page as the front page of the site (record 0017): what visitors get, and where people choose it.

use componentor_core::content::language::{self, Language};
use componentor_storage_conformance::{World, apply};
use componentor_store_laravel::LaravelStore;
use laravel::testing::prelude::*;
use serde_json::{Value as Json, json};

use crate::support::*;

const SETTINGS: &str = "/dashboard/settings/front-page";

async fn speak_norwegian() {
    let (storage, world) = (LaravelStore::new(), World::default());
    let mut nb = Language::new(world.id(), "nb".parse().unwrap(), "Norsk");
    nb.visible = true;
    let mut builder = world.builder();
    language::add(&storage, &mut builder, &nb).await.unwrap();
    apply(&storage, &builder.build()).await;
}

fn id(entry: &Json) -> &str {
    entry["id"].as_str().unwrap()
}

/// From an empty site to one with a front page in two languages, and until it's in the trash.
#[laravel::test]
async fn a_page_becomes_the_front_page(app: Application) {
    let mut ann = ann(&app).await;
    speak_norwegian().await;
    for number in 1..=11 {
        let post = ann.write("post", &format!("Loaf {number}"), "Rye").await;
        ann.act(&post, "publish").await;
    }
    let older = {
        let text = app.get("/").await.text().replace("&#x2f;", "/");
        let link = text.split("/?older=").nth(1).unwrap();
        link.split('"').next().unwrap().to_owned()
    };

    // The first page that is published is offered, where it's built and in the list, and only until somebody has answered.
    let page = ann.write("page", "Welcome", "Come in").await;
    let (build, entry) = (
        format!("/dashboard/entries/{}/build", id(&page)),
        format!("/dashboard/entries/{}", id(&page)),
    );
    ann.get(&build)
        .await
        .assert_dont_see("be the front page?")
        .assert_see("Once it’s published");
    let page = ann.act(&page, "publish").await;
    ann.get(&build).await.assert_see("Should “Welcome” be the front page?");
    ann.get("/dashboard/content/page")
        .await
        .assert_see("Should “Welcome” be the front page?");
    ann.get(SETTINGS).await.assert_ok().assert_see("Welcome");
    ann.post(&format!("{entry}/front-posts"), &[])
        .await
        .assert_redirect_to(&entry);
    ann.get("/dashboard/content/page")
        .await
        .assert_see("The front page shows the newest posts now.")
        .assert_dont_see("be the front page?")
        .assert_see("Use as the front page");

    ann.post(
        "/dashboard/content/page",
        &[("one", &format!("front-page:{}:1", id(&page)))],
    )
    .await
    .assert_redirect_to("/dashboard/content/page");
    ann.get("/dashboard/content/page")
        .await
        .assert_see("This is the front page now.")
        .assert_see("front-tag")
        .assert_see("Show the newest posts instead");
    ann.get(&build)
        .await
        .assert_see("This is the front page")
        .assert_see("Show the newest posts instead");

    let front = app.get("/").await;
    front
        .assert_ok()
        .assert_see("Come in")
        .assert_see("<link rel=\"canonical\" href=\"http://localhost/\">")
        .assert_see("<a href=\"/\" aria-current=\"page\">Welcome</a>")
        .assert_see("<a href=\"/post\">Posts</a>");
    let moved = app.get("/welcome").await;
    moved
        .assert_status(301)
        .assert_header("cache-control", "no-cache")
        .assert_header("location", "/");
    app.get("/post")
        .await
        .assert_ok()
        .assert_see("<title>Posts · The Shop</title>")
        .assert_see("Loaf 11");
    links_lead_to_the_front(&app, &mut ann).await;
    let later = format!("/post?older={older}");
    app.get(format!("/?older={older}"))
        .await
        .assert_status(301)
        .assert_header("location", &later);
    app.get(&later)
        .await
        .assert_ok()
        .assert_see("Loaf 1<")
        .assert_dont_see("Loaf 11<");
    app.get("/nb").await.assert_ok().assert_dont_see("Come in");
    app.get("/nb/post")
        .await
        .assert_status(301)
        .assert_header("location", "/nb");

    let content = json!({ "root": [{ "type": "core/paragraph", "props": { "text": "Kom inn" } }] });
    let new = json!({ "title": "Velkommen", "language": "nb", "translation_of": id(&page), "content": content });
    let velkommen = ann.api("/content/page", new).await;
    ann.act(&velkommen, "publish").await;
    app.get("/nb")
        .await
        .assert_see("Kom inn")
        .assert_see("hreflang=\"en\" href=\"http://localhost/\"");
    app.get("/")
        .await
        .assert_see("hreflang=\"nb\" href=\"http://localhost/nb\"");
    ann.get("/dashboard/log")
        .await
        .assert_see("Changed what the front page shows");

    // Nobody loses the front page without being told first, whichever way they go.
    let ids: Vec<String> = [&page, &velkommen]
        .iter()
        .map(|page| format!("{}:1", id(page)))
        .collect();
    let ask = ann.post(&format!("{entry}/unpublish"), &[]).await;
    ask.assert_ok()
        .assert_see("Take the front page off the site?")
        .assert_see("localhost instead");
    let ask = ann.post(&format!("{entry}/trash"), &[]).await;
    ask.assert_ok().assert_see("Move the front page to the trash?");
    let both = [("do", "trash"), ("entry", ids[0].as_str()), ("entry", ids[1].as_str())];
    let ask = ann.post("/dashboard/content/page", &both).await;
    ask.assert_ok()
        .assert_see("“Welcome” is the front page")
        .assert_see("“Velkommen” is the front page");
    app.get("/").await.assert_see("Come in");

    ann.post(&format!("{entry}/unpublish"), &[("sure", "yes")])
        .await
        .assert_redirect_to(&entry);
    app.get("/")
        .await
        .assert_ok()
        .assert_see("Loaf 11")
        .assert_dont_see("Come in");
    app.get("/post").await.assert_status(301).assert_header("location", "/");
    ann.get(&build).await.assert_see("The front page isn’t published");
    app.get("/nb").await.assert_see("Kom inn");
    let sent = [both[0], both[1], both[2], ("sure", "yes")];
    ann.post("/dashboard/content/page", &sent)
        .await
        .assert_redirect_to("/dashboard/content/page");
    app.get("/nb").await.assert_ok().assert_dont_see("Kom inn");
    ann.get(SETTINGS)
        .await
        .assert_see("The front page isn’t published")
        .assert_see("(not published)");
    let gone = [("do", "delete"), ("entry", ids[0].as_str())];
    ann.post("/dashboard/content/page", &gone)
        .await
        .assert_see("“Welcome” is chosen as the front page");
}

/// Whatever leads to the page that was chosen says `/`, also what somebody wrote before.
async fn links_lead_to_the_front(app: &Application, ann: &mut Browser<'_>) {
    let text =
        json!({ "text": "Our hours", "marks": [{ "type": "link", "from": 4, "to": 9, "href": "/welcome?a#hours" }] });
    let content = json!({ "root": [
        { "type": "core/paragraph", "props": text },
        { "type": "core/list", "slots": { "default": [{ "type": "core/list-item", "props": text }] } },
        { "type": "core/button", "props": { "text": "Come in", "link": "/welcome/" } },
        { "type": "core/link", "props": { "text": "The team", "link": "/welcome/team" } },
    ] });
    let about = ann
        .api("/content/page", json!({ "title": "About", "content": content }))
        .await;
    ann.act(&about, "publish").await;
    let items = json!([{ "names": { "en": "Start" }, "address": "/%77elcome" }]);
    let menu = ann.api("/menus", json!({ "name": "Main", "items": items })).await;
    ann.api(
        &format!("/menus/{}/publish", id(&menu)),
        json!({ "version": menu["version"] }),
    )
    .await;
    let shows = [("location", "header"), ("shows", id(&menu)), ("back", id(&menu))];
    let placed = ann.post("/dashboard/menus/place", &shows).await;
    ann.follow(&placed).await.assert_see("Saved. Visitors see it now.");
    let shown = app.get("/about").await.assert_ok().text();
    let count = |what: &str| shown.matches(what).count();
    let counted = (
        count("href=\"/?a#hours\""),
        count("href=\"/\"><span>Come in"),
        count("href=\"/\">Start"),
        count("href=\"/welcome/team\""),
    );
    assert_eq!(counted, (2, 1, 1, 1), "{shown}");

    let mut leads = async |asked: &str| -> Json { ann.get(&format!("/dashboard/leads?{asked}")).await.json() };
    for (find, name, kind, address) in [
        ("welcome", "Welcome", "Front page", "/"),
        ("home", "Welcome", "Front page", "/"),
        ("newest", "Posts", "The newest posts", "/post"),
    ] {
        let found = leads(&format!("find={find}")).await["found"].clone();
        let expected = json!([{ "id": null, "name": name, "kind": kind, "address": address, "state": null }]);
        assert_eq!(found, expected, "{find}");
    }
    for (at, name, kind) in [
        ("/", "Welcome", "Front page"),
        ("/welcome", "Welcome", "Front page"),
        ("/post", "Posts", "The newest posts"),
    ] {
        let found = leads(&format!("at={at}")).await["at"].clone();
        assert_eq!((&found["name"], &found["kind"]), (&json!(name), &json!(kind)), "{at}");
    }
}

/// The settings say it in one form, to those who may change them.
#[laravel::test]
async fn the_front_page_is_chosen_in_the_settings(app: Application) {
    let mut ann = ann(&app).await;
    ann.get(SETTINGS).await.assert_ok().assert_see("Publish a page first.");
    let page = ann.write("page", "Welcome", "Come in").await;
    let page = ann.act(&page, "publish").await;
    let form = |version: &'static str, shows: &'static str, page: &str| {
        [
            ("version", version.to_owned()),
            ("shows", shows.to_owned()),
            ("page", page.to_owned()),
        ]
    };
    for (sent, says) in [
        (form("0", "page", ""), "Choose which page it should be."),
        (form("0", "page", id(&page)), "This is the front page now."),
        (form("0", "posts", ""), "Someone has changed this"),
        (
            form("1", "posts", id(&page)),
            "The front page shows the newest posts now.",
        ),
    ] {
        let sent: Vec<_> = sent.iter().map(|(name, value)| (*name, value.as_str())).collect();
        ann.post(SETTINGS, &sent).await.assert_redirect_to(SETTINGS);
        ann.get(SETTINGS).await.assert_see(says);
    }

    let mut ben = invited(&mut ann, ("Ben", "ben@example.com"), "editor").await;
    ben.get(SETTINGS).await.assert_status(403);
    let entry = format!("/dashboard/entries/{}", id(&page));
    ben.post(&format!("{entry}/front-page"), &[]).await.assert_status(403);
    ben.get(&format!("{entry}/build"))
        .await
        .assert_ok()
        .assert_dont_see("Use as the front page");
    ben.get("/dashboard/content/page")
        .await
        .assert_dont_see("Use as the front page");
    app.get("/").await.assert_dont_see("Come in");
}
