//! Templates: the page in the dashboard, and what visitors get around every page (record 0005, decisions 22 and 23).

use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use componentor_core::content::template::Part;
use laravel::db;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value as Json, json};

use crate::support::*;

/// Ids for what a test makes, without chance.
struct Dice(Cell<u8>);

impl componentor_core::ports::Rng for Dice {
    fn fill_bytes(&self, into: &mut [u8]) -> componentor_core::Result<()> {
        into.fill(self.0.replace(self.0.get() + 1));
        Ok(())
    }
}

/// A template that visitors see, made of the elements in `root`.
async fn shown(ann: &mut Browser<'_>, part: &str, root: Json) -> Json {
    let entry = json!({ "title": "Ours", "fields": { "part": part }, "content": { "root": root } });
    let entry = ann.api("/content/_template", entry).await;
    ann.act(&entry, "publish").await
}

fn section(inside: Json) -> Json {
    json!([{ "type": "core/section", "slots": { "default": inside } }])
}

fn plain(page: &TestResponse) -> String {
    page.text().replace("&#x2f;", "/")
}

/// The part of a page between two marks.
fn between<'a>(html: &'a str, from: &str, to: &str) -> &'a str {
    let rest = html.split_once(from).unwrap_or_else(|| panic!("no {from} in {html}")).1;
    rest.split_once(to).unwrap().0
}

#[laravel::test]
async fn a_header_and_a_footer_are_around_every_page(app: Application) {
    let mut ann = ann(&app).await;
    let about = ann.write("page", "About", "We bake").await;
    ann.act(&about, "publish").await;
    let bread = ann.write("post", "Bread", "Rye").await;
    ann.act(&bread, "publish").await;
    let before = app.get("/about").await;
    before
        .assert_see("class=\"name\"")
        .assert_dont_see("class=\"has-parts\"");

    let entry = json!({
        "title": "Ours", "fields": { "part": "header" },
        "content": { "root": section(json!([{ "type": "core/logo" }, { "type": "core/menu" }])) },
    });
    let header = ann.api("/content/_template", entry).await;
    assert_eq!(app.get("/about").await.text(), before.text(), "a draft changes nothing");
    let header = ann.act(&header, "publish").await;
    shown(
        &mut ann,
        "footer",
        section(json!([{ "type": "core/paragraph", "props": { "text": "Open 7 to 16" } }])),
    )
    .await;

    // On the front page, a page, a post, and where there's nothing.
    for path in ["/", "/about", "/post/bread", "/nowhere"] {
        let page = app.get(path).await;
        // The only script is data for search engines.
        crate::search::data_of(&page);
        let html = plain(&page);
        let top = between(&html, "<header class=\"part is-built\">", "</header>");
        assert!(
            top.contains("c-logo") && top.contains("href=\"/about\""),
            "{path}: {top}"
        );
        assert_eq!(top.contains("aria-current=\"page\""), path == "/about", "{path}");
        assert!(between(&html, "<footer class=\"part is-built\">", "</footer>").contains("Open 7 to 16"));
        assert_eq!(html.matches("<header").count(), 1, "{path}");
        assert_eq!(html.matches("<h1").count(), 1, "{path}: {html}");
        assert!(!html.contains("data-block"), "{path}");
    }

    // Whoever has the page from before asks again, and gets the new one.
    let tag = before.header("etag").unwrap().to_owned();
    assert_ne!(app.get("/about").await.header("etag").unwrap(), tag);

    ann.act(&header, "unpublish").await;
    let html = plain(&app.get("/about").await);
    assert!(
        html.contains("class=\"name\"") && html.contains("<footer class=\"part is-built\">"),
        "{html}"
    );
}

#[laravel::test]
async fn a_template_is_made_from_its_own_page(app: Application) {
    let mut ann = ann(&app).await;
    let page = ann.get("/dashboard/templates").await;
    page.assert_ok()
        .assert_see("Make your own header")
        .assert_see("Visitors see the one that every site has from the start.");
    let made = ann.post("/dashboard/templates", &[("part", "header")]).await;
    let to = made.header("location").unwrap().to_owned();
    // Somebody who presses twice gets one.
    let again = ann.post("/dashboard/templates", &[("part", "header")]).await;
    assert_eq!(again.header("location").unwrap(), to);
    ann.post("/dashboard/templates", &[("part", "sidebar")])
        .await
        .assert_not_found();

    let build = format!("{to}/build");
    let page = ann.get(&build).await;
    page.assert_ok()
        .assert_see("data-part=\"header\"")
        .assert_see("How should the header begin?")
        .assert_dont_see("data-field=\"slug\"")
        .assert_dont_see("data-field=\"field part\"");
    let canvas = ann.get(&format!("{build}/page")).await;
    let html = canvas.text();
    let top = between(&html, "<header class=\"part is-built\">", "</header>");
    assert!(top.contains("data-page=\"part\""), "{top}");
    ann.get(&build.replace("/build", "/preview"))
        .await
        .assert_ok()
        .assert_see("with something from your site as an example");

    ann.get("/dashboard/templates")
        .await
        .assert_dont_see("Make your own header")
        .assert_see("Visitors see it when you publish it.");
}

#[laravel::test]
async fn only_those_who_change_the_design_have_the_page(app: Application) {
    let mut ann = ann(&app).await;
    let header = shown(&mut ann, "header", json!([])).await;
    let mut bo = invited(&mut ann, BO, "editor").await;
    bo.get("/dashboard").await.assert_dont_see("/dashboard/templates");
    bo.get("/dashboard/templates").await.assert_forbidden();
    bo.post("/dashboard/templates", &[("part", "footer")])
        .await
        .assert_forbidden();
    let id = header["id"].as_str().unwrap();
    bo.get(&format!("/dashboard/entries/{id}/build"))
        .await
        .assert_forbidden();
    let (status, _) = bo
        .try_api(
            "/content/_template",
            json!({ "title": "Mine", "fields": { "part": "footer" } }),
        )
        .await;
    assert_eq!(status, 403);
    app.get("/_template/ours").await.assert_not_found();
}

#[laravel::test]
async fn of_two_the_last_one_that_was_published_counts(app: Application) {
    let mut ann = ann(&app).await;
    let with = |text: &str| section(json!([{ "type": "core/paragraph", "props": { "text": text } }]));
    let bread = ann.write("post", "Bread", "Rye").await;
    ann.act(&bread, "publish").await;
    // They have the same title, and so nearly the same address, which nobody sees.
    shown(&mut ann, "header", with("The first")).await;
    let second = shown(&mut ann, "header", with("The second")).await;
    app.get("/").await.assert_see("The second").assert_dont_see("The first");
    ann.act(&second, "unpublish").await;
    app.get("/").await.assert_see("The first").assert_dont_see("The second");
}

#[laravel::test]
async fn the_draft_of_a_menu_is_seen_in_the_header_that_shows_it(app: Application) {
    let mut ann = ann(&app).await;
    let menu = ann.api("/menus", json!({ "name": "Shop", "items": [{ "address": "https://example.com/new", "names": { "en": "New bread" } }] })).await;
    let id = menu["id"].as_str().unwrap().to_owned();
    let bread = ann.write("post", "Bread", "Rye").await;
    ann.act(&bread, "publish").await;
    shown(
        &mut ann,
        "header",
        section(json!([{ "type": "core/menu", "props": { "menu": id } }])),
    )
    .await;
    app.get("/").await.assert_dont_see("New bread");
    ann.get(&format!("/dashboard/menus/{id}/preview"))
        .await
        .assert_ok()
        .assert_see("New bread");
}

#[laravel::test]
async fn whoever_publishes_a_second_one_is_told_what_it_replaces(app: Application) {
    let mut ann = ann(&app).await;
    let first = shown(&mut ann, "header", section(json!([{ "type": "core/logo" }]))).await;
    let entry = json!({ "title": "Summer", "fields": { "part": "header" }, "content": { "root": [] } });
    let second = ann.api("/content/_template", entry).await;
    let before = |entry: &Json| format!("/dashboard/templates/{}/before", entry["id"].as_str().unwrap());
    let said = ann.get(&before(&second)).await.text();
    assert!(said.contains("It takes the place of “Ours”"), "{said}");
    // The one that is there replaces nothing, and neither does a footer.
    let none = json!({ "says": [] }).to_string();
    assert_eq!(ann.get(&before(&first)).await.text(), none);
    let entry = json!({ "title": "Below", "fields": { "part": "footer" }, "content": { "root": [] } });
    let footer = ann.api("/content/_template", entry).await;
    assert_eq!(ann.get(&before(&footer)).await.text(), none);
    // One that is put back on the site counts, although it was there first.
    ann.act(&second, "publish").await;
    let bread = ann.write("post", "Bread", "Rye").await;
    ann.act(&bread, "publish").await;
    app.get("/").await.assert_dont_see("c-logo");
    let first = ann.act(&first, "unpublish").await;
    ann.act(&first, "publish").await;
    app.get("/").await.assert_see("c-logo");
    let mut bo = invited(&mut ann, BO, "editor").await;
    bo.get(&before(&second)).await.assert_forbidden();
}

#[laravel::test]
async fn a_header_that_stays_covers_nothing(app: Application) {
    let mut ann = ann(&app).await;
    let bread = ann.write("post", "Bread", "Rye").await;
    ann.act(&bread, "publish").await;
    let root = section(json!([{ "type": "core/logo" }]));
    let entry = json!({ "title": "Ours", "fields": { "part": "header" }, "content": { "root": root } });
    let header = ann.api("/content/_template", entry).await;
    ann.act(&header, "publish").await;
    let usual = plain(&app.get("/").await);
    assert!(
        !usual.contains("part is-built stays") && !usual.contains("scroll-padding"),
        "{usual}"
    );
    let entry = json!({ "title": "Ours", "fields": { "part": "header", "stays": true }, "content": { "root": root } });
    let stays = ann.api("/content/_template", entry).await;
    ann.act(&stays, "publish").await;
    let html = plain(&app.get("/").await);
    assert!(
        html.contains("part is-built stays") && html.contains("scroll-padding-block-start:min("),
        "{html}"
    );
}

#[laravel::test]
async fn an_example_gets_to_nobody_without_a_question(app: Application) {
    let mut ann = ann(&app).await;
    // As the builder puts a section that is made already on a page.
    let text = componentor_core::page::ready_sections("en", "en")[0]["text"]
        .as_str()
        .unwrap()
        .to_owned();
    let page = componentor_core::page::Page::from_new_text(
        &text,
        &componentor_core::page::Elements::built_in(),
        &Dice(Cell::new(1)),
    );
    let content = page.unwrap().as_examples().to_json();
    let entry = ann
        .api("/content/page", json!({ "title": "About", "content": content }))
        .await;
    assert_eq!(entry["reminders"][0]["lacks"], "words");
    let (id, version) = (entry["id"].as_str().unwrap(), entry["version"].to_string());
    let version = version.trim_matches('"');
    let page = format!("/dashboard/entries/{id}");
    let asked = ann.post(&format!("{page}/publish"), &[("version", version)]).await;
    assert_eq!(asked.header("location").unwrap(), format!("{page}/build?publish"));
    let one = format!("publish:{id}:{version}");
    let asked = ann.post("/dashboard/content/page", &[("one", &one)]).await;
    assert_eq!(asked.header("location").unwrap(), format!("{page}/build?publish"));
    app.get("/about").await.assert_not_found();
    // Without scripts, the texts are on the page with the button.
    ann.get(&format!("{page}/build"))
        .await
        .assert_see("What you do, in one line")
        .assert_see("name=\"anyway\"");
    ann.post(&format!("{page}/publish"), &[("version", version), ("anyway", "yes")])
        .await;
    app.get("/about").await.assert_ok().assert_dont_see("\"example\"");
}

/// A template as somebody makes one from what is ready, with rules.
async fn from_ready(ann: &mut Browser<'_>, part: Part, which: usize, rules: Json) -> Json {
    let ready = componentor_core::page::ready_parts(part, "en", "en", &componentor_core::page::Site::default());
    let text = ready[which]["text"].as_str().unwrap().to_owned();
    written(ann, part, &text, rules).await
}

/// A template that visitors see, written as code.
async fn written(ann: &mut Browser<'_>, part: Part, text: &str, rules: Json) -> Json {
    let draft = draft(ann, part, text, rules).await;
    ann.act(&draft, "publish").await
}

async fn draft(ann: &mut Browser<'_>, part: Part, text: &str, rules: Json) -> Json {
    let elements = componentor_core::page::Elements::built_in();
    let page = componentor_core::page::Page::from_new_text(text, &elements, &Dice(Cell::new(1))).unwrap();
    let entry = json!({
        "title": text.chars().take(40).collect::<String>().replace(['<', '>'], " "),
        "fields": { "part": part.as_str(), "where": rules }, "content": page.to_json(),
    });
    ann.api("/content/_template", entry).await
}

fn on(what: &str, of: &str) -> Json {
    json!([{ "does": "show", "what": what, "of": of }])
}

#[laravel::test]
async fn a_template_around_a_post_shows_what_the_post_says(app: Application) {
    let mut ann = ann(&app).await;
    let about = ann.write("page", "About", "We bake").await;
    ann.act(&about, "publish").await;
    for title in ["Rye", "Wheat", "Buns"] {
        let post = ann.write("post", title, &format!("All about {title}")).await;
        ann.act(&post, "publish").await;
    }
    ann.write("post", "A secret", "Nobody knows").await;
    let (page, before) = (app.get("/about").await.text(), app.get("/post/rye").await.text());
    let text = "<section><heading level=\"1\" from.text=\"{entry.title}\"/><paragraph from.text=\"By {entry.author} on {site.name}\"/>\
                <paragraph from.text=\"{field.price}\">No price</paragraph></section><content/>\
                <section><entries number=\"2\"><heading level=\"2\" from.text=\"{entry.title}\"/></entries></section>";
    let single = draft(&mut ann, Part::Single, text, on("type", "post")).await;
    assert_eq!(app.get("/post/rye").await.text(), before, "a draft changes nothing");
    let single = ann.act(&single, "publish").await;

    let html = plain(&app.get("/post/rye").await);
    assert!(html.contains("<body class=\"is-built\""), "{html}");
    let main = between(&html, "<main id=\"content\">", "</main>");
    assert_eq!(html.matches("<h1").count(), 1, "{html}");
    assert!(main.contains(">Rye</h1>") && main.contains("All about Rye"), "{main}");
    assert!(main.contains("By Ann") && main.contains("No price"), "{main}");
    // The two others, the newest first, each with its address. Never the one that somebody reads already.
    let list = between(main, "c-entries", "</section>");
    let (buns, wheat) = (list.find("/post/buns").unwrap(), list.find("/post/wheat").unwrap());
    assert!(
        buns < wheat && !list.contains("Rye") && !html.contains("secret"),
        "{list}"
    );
    assert!(!html.contains("data-block") && !html.contains("ann@"), "{html}");
    // It's only for posts.
    assert_eq!(app.get("/about").await.text(), page);

    // A post is built in it, and only the post can be changed there.
    let id = single["id"].as_str().unwrap();
    let canvas = ann.get(&format!("/dashboard/entries/{id}/build/page")).await.text();
    assert!(
        canvas.contains("data-page=\"template\"") && canvas.contains("data-block"),
        "{canvas}"
    );
    ann.act(&single, "unpublish").await;
    assert_eq!(app.get("/post/rye").await.text(), before);
}

#[laravel::test]
async fn a_page_is_built_inside_its_template(app: Application) {
    let mut ann = ann(&app).await;
    let about = ann.write("page", "About", "We bake").await;
    let canvas = format!("/dashboard/entries/{}/build/page", about["id"].as_str().unwrap());
    let without = "<section><heading level=\"1\" from.text=\"{entry.title}\"/></section>";
    let first = written(&mut ann, Part::Single, without, on("type", "page")).await;
    let html = ann.get(&canvas).await.text();
    assert!(
        html.contains("data-page") && !html.contains("data-title"),
        "it can be built without it: {html}"
    );
    let says = ann
        .get(&format!(
            "/dashboard/templates/{}/before",
            first["id"].as_str().unwrap()
        ))
        .await
        .text();
    assert!(says.contains("own content isn’t in it"), "{says}");
    written(
        &mut ann,
        Part::Single,
        &format!("{without}<content/>"),
        on("type", "page"),
    )
    .await;
    let html = ann.get(&canvas).await.text();
    let main = between(&html, "<main", "</main>");
    assert_eq!(main.matches("data-page").count(), 1, "{main}");
    assert!(
        html.contains("data-title=\"About\"") && html.contains(">About</h1>"),
        "{html}"
    );
    let content = between(&html, "c-content", "</main>");
    assert!(
        content.contains("data-page") && content.contains("data-block"),
        "{content}"
    );
}

#[laravel::test]
async fn the_front_page_can_be_a_template_with_few_questions(app: Application) {
    let mut ann = ann(&app).await;
    for number in 1..=9 {
        let post = ann.write("post", &format!("Bread {number}"), "Rye").await;
        ann.act(&post, "publish").await;
    }
    let list = |number: u32| {
        format!(
            "<section><entries number=\"{number}\" more><heading level=\"2\" from.text=\"{{entry.title}}\"/>\
             <paragraph from.text=\"{{entry.author}}\"/><paragraph from.text=\"{{entry.start}}\"/></entries></section>"
        )
    };
    let asked = Arc::new(AtomicUsize::new(0));
    let counting = asked.clone();
    db::listen(move |_| {
        counting.fetch_add(1, Ordering::Relaxed);
    });
    let mut counts = Vec::new();
    for number in [2, 8] {
        written(&mut ann, Part::List, &list(number), json!([])).await;
        asked.store(0, Ordering::Relaxed);
        let html = plain(&app.get("/").await);
        counts.push(asked.load(Ordering::Relaxed));
        assert_eq!(html.matches("<h2").count(), number as usize, "{html}");
        assert_eq!(html.matches("<h1").count(), 1, "{html}");
    }
    assert_eq!(
        counts[0], counts[1],
        "as many questions for a long list as for a short one"
    );
    // The rest is on the next page, and an address that nothing made isn't one.
    let html = plain(&app.get("/").await);
    let older = format!("/?older={}", between(&html, "?older=", "\""));
    let next = plain(&app.get(&older).await);
    assert!(
        next.contains("Bread 1") && !next.contains("Bread 2") && next.contains("Newest"),
        "{next}"
    );
    app.get("/?older=yesterday").await.assert_not_found();
}

#[laravel::test]
async fn where_nothing_is_found_can_be_a_template(app: Application) {
    let mut ann = ann(&app).await;
    from_ready(&mut ann, Part::NotFound, 0, json!([])).await;
    let page = app.get("/nowhere").await;
    page.assert_not_found().assert_see("Go to the front page");
    assert_eq!(page.text().matches("<h1").count(), 1);
    assert_eq!(page.header("x-robots-tag"), Some("noindex"));
}

#[laravel::test]
async fn the_rule_that_says_most_counts_and_the_page_says_why(app: Application) {
    let mut ann = ann(&app).await;
    let mut published = Vec::new();
    for (ty, title) in [("page", "About"), ("page", "Contact"), ("post", "Bread")] {
        let entry = ann.write(ty, title, "Rye").await;
        published.push(ann.act(&entry, "publish").await);
    }
    let group = published[0]["translation_group"].as_str().unwrap().to_owned();
    let header = |text: &str| format!("<section><paragraph>{text}</paragraph></section>");
    written(&mut ann, Part::Header, &header("For just one"), on("entry", &group)).await;
    written(&mut ann, Part::Header, &header("For pages"), on("type", "page")).await;
    let all = draft(
        &mut ann,
        Part::Header,
        &header("For all"),
        json!([{ "does": "hide", "what": "front" }]),
    )
    .await;
    let said = ann
        .get(&format!("/dashboard/templates/{}/before", all["id"].as_str().unwrap()))
        .await
        .text();
    assert!(
        said.contains("On Pages, visitors still see") && said.contains("On “About”, visitors still see"),
        "{said}"
    );
    assert!(!said.contains("takes the place"), "{said}");
    ann.act(&all, "publish").await;
    for (path, sees) in [
        ("/about", "For just one"),
        ("/contact", "For pages"),
        ("/post/bread", "For all"),
        ("/nowhere", "For all"),
    ] {
        let html = plain(&app.get(path).await);
        assert!(
            between(&html, "<header class=\"part is-built\">", "</header>").contains(sees),
            "{path}: {html}"
        );
    }
    app.get("/").await.assert_dont_see("part is-built");
    ann.get("/dashboard/templates")
        .await
        .assert_see("Used on: Pages.")
        .assert_see("Not on: Front page.")
        .assert_see("instead, because it’s made for just that.")
        .assert_see("What visitors see where");
    // One more for pages: the last one counts, and the one before is still there for nothing.
    let later = draft(&mut ann, Part::Header, &header("New for pages"), on("type", "page")).await;
    let said = ann
        .get(&format!(
            "/dashboard/templates/{}/before",
            later["id"].as_str().unwrap()
        ))
        .await
        .text();
    assert!(said.contains("It takes the place of"), "{said}");
}

#[laravel::test]
async fn whoever_builds_a_list_is_told_what_is_in_it(app: Application) {
    let mut ann = ann(&app).await;
    let bread = ann.write("post", "Bread", "Rye").await;
    ann.act(&bread, "publish").await;
    ann.write("post", "A secret", "Nobody knows").await;
    let page = ann.write("page", "About", "We bake").await;
    let build = format!("/dashboard/entries/{}/build", page["id"].as_str().unwrap());
    let lists = "%5B%5B%22post%22,%22all%22,null,%22newest%22,3,false%5D,%22wrong%22%5D";
    let answer: Json = ann.get(&format!("{build}/lists?lists={lists}")).await.json();
    let lists = answer["given"]["lists"].as_object().unwrap();
    assert_eq!(lists.len(), 1, "{answer}");
    let said = answer.to_string();
    assert!(said.contains("Bread") && !said.contains("secret"), "{said}");
    app.get(format!("{build}/lists")).await.assert_unauthorized();
    let mut bo = invited(&mut ann, BO, "author").await;
    assert_ne!(bo.get(&format!("{build}/lists")).await.status().as_u16(), 200);
}

/// Whose a page is: everyone's, everyone's without a cookie, or one person's.
fn is_for(page: &TestResponse) -> &'static str {
    let vary = page.headers().get_all("vary").iter();
    let asks = vary
        .map(|vary| vary.to_str().unwrap())
        .any(|vary| vary.contains("Cookie"));
    match (page.header("cache-control"), asks) {
        (Some("public, no-cache"), false) => "everyone",
        (Some("public, no-cache"), true) => "visitors",
        (Some("private, no-store"), true) => "one",
        other => panic!("{other:?}"),
    }
}

/// The element shows all that a menu has, and only to those who may see it.
#[laravel::test]
async fn a_menu_in_a_template_shows_everyone_what_is_for_them(app: Application) {
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "editor").await;
    let about = ann.write("page", "About", "We bake").await;
    ann.act(&about, "publish").await;
    let item = |name: &str, address: &str| json!({ "names": { "en": name }, "address": address });
    let only = |name: &str, seen_by: Json| {
        let mut item = item(name, &format!("/{}", name.to_lowercase()));
        item["seen_by"] = seen_by;
        item
    };
    let shop = json!({ "heading": true, "names": { "en": "Shop" }, "opens": "panel", "icon": "wheat", "items": [
        { "address": "/rye", "names": { "en": "Rye" }, "about": { "en": "Dark and sour" } },
        only("Offers", json!({ "roles": ["editor"] })),
    ] });
    let items = json!([
        shop,
        { "address": "https://example.com", "names": { "en": "Cart" }, "icon": "cart", "icon_only": true, "new_tab": true },
        only("Members", json!("signed_in")),
        only("Join", json!("signed_out")),
    ]);
    let menu = ann.api("/menus", json!({ "name": "Shop", "items": items })).await;
    let id = menu["id"].as_str().unwrap();
    ann.api(&format!("/menus/{id}/publish"), json!({ "version": menu["version"] }))
        .await;
    let public = ann
        .api("/menus", json!({ "name": "Open", "items": [item("All", "/all")] }))
        .await;
    let open = public["id"].as_str().unwrap();
    ann.api(
        &format!("/menus/{open}/publish"),
        json!({ "version": public["version"] }),
    )
    .await;

    // In the place at the top, before there's a template for it.
    ann.api("/menus/places", json!({ "location": "header", "shows": id }))
        .await;
    assert_eq!(is_for(&app.get("/about").await), "visitors");

    for element in [
        json!({}),
        json!({ "menu": id }),
        json!({ "menu": id, "look": "column" }),
    ] {
        let header = section(json!([{ "type": "core/menu", "props": element }]));
        shown(&mut ann, "header", header).await;
        for path in ["/about", "/nowhere"] {
            let visitor = app.get(path).await;
            assert_eq!(is_for(&visitor), "visitors", "{element}");
            let (anns, bos) = (ann.get(path).await, bo.get(path).await);
            assert_eq!((is_for(&anns), is_for(&bos)), ("one", "one"), "{element}");
            for (page, sees, not) in [
                (&visitor, &["Join"][..], &["Members", "Offers"][..]),
                (&anns, &["Members"], &["Join", "Offers"]),
                (&bos, &["Members", "Offers"], &["Join"]),
            ] {
                let html = plain(page);
                let top = between(&html, "<header class=\"part is-built\">", "</header>");
                for name in sees
                    .iter()
                    .chain(&["Shop", "Rye", "only-heard\">Cart", "target=\"_blank\""])
                {
                    assert!(top.contains(name), "{name} in {element}: {top}");
                }
                assert!(!not.iter().any(|name| html.contains(name)), "{not:?}: {html}");
                assert_eq!(top.contains("Dark and sour"), element["look"].is_null(), "{top}");
            }
        }
    }

    // What shows nobody anything of their own is the same for everyone again, also with a menu left in the place.
    let header = section(json!([{ "type": "core/menu", "props": { "menu": open } }]));
    shown(&mut ann, "header", header).await;
    let visitor = app.get("/about").await;
    let hers = ann.get("/about").await;
    assert_eq!((is_for(&visitor), is_for(&hers)), ("everyone", "everyone"));
    assert_eq!(visitor.text(), hers.text());
    visitor.assert_see("/all").assert_dont_see("Join");
}

/// An own icon in a template is one that is used, and what a template links to is where it is now.
#[laravel::test]
async fn icons_and_links_in_a_template_are_known(app: Application) {
    let mut ann = ann(&app).await;
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\"><path d=\"M5 12h14\"/></svg>";
    let made = json!({ "name": "Signs", "icons": [{ "name": "bell", "svg": svg }] });
    let made = ann.api("/icon-sets", made).await;
    let set = made["set"]["id"].as_str().unwrap().to_owned();
    let all = ann.get(&format!("/api/v1/icon-sets/{set}")).await.json();
    let bell = all["icons"][0]["id"].as_str().unwrap();
    let about = ann.write("page", "About", "We bake").await;
    let about = ann.act(&about, "publish").await;
    let root = section(json!([
        { "type": "core/icon", "props": { "icon": bell, "description": "Baked today" } },
        { "type": "core/link", "props": { "text": "Who we are", "link": "/about" } },
    ]));
    let footer = shown(&mut ann, "footer", root).await;
    let html = plain(&app.get("/about").await);
    let bottom = between(&html, "<footer class=\"part is-built\">", "</footer>");
    assert!(
        bottom.contains("M5 12h14")
            && bottom.contains("aria-label=\"Baked today\"")
            && bottom.contains("href=\"/about\""),
        "{bottom}"
    );
    let used = ann.get(&format!("/api/v1/icon-sets/{set}/uses")).await.json();
    assert_eq!(
        (&used["entries"][0]["id"], &used["entries"][0]["title"]),
        (&footer["id"], &json!("Ours")),
        "{used}"
    );
    ann.get(&format!("/dashboard/icons/{set}/delete"))
        .await
        .assert_see("It’s used here:")
        .assert_see("Ours");

    let id = about["id"].as_str().unwrap();
    ann.post(&format!("/dashboard/entries/{id}/front-page"), &[]).await;
    let html = plain(&app.get("/").await);
    let bottom = between(&html, "<footer class=\"part is-built\">", "</footer>");
    assert!(bottom.contains("href=\"/\""), "{bottom}");
}

/// A page that was chosen is around `/` with the template of pages, and the list of posts keeps its own wherever it is.
#[laravel::test]
async fn a_chosen_front_page_and_the_list_of_posts_have_a_template_each(app: Application) {
    let mut ann = ann(&app).await;
    for number in 1..=3 {
        let post = ann.write("post", &format!("Loaf {number}"), "Rye").await;
        ann.act(&post, "publish").await;
    }
    let page = ann.write("page", "Welcome", "Come in").await;
    let page = ann.act(&page, "publish").await;
    let list = "<section><paragraph>Our list</paragraph><entries number=\"2\" more><heading level=\"2\" \
                from.text=\"{entry.title}\"/></entries></section>";
    written(&mut ann, Part::List, list, json!([])).await;
    written(
        &mut ann,
        Part::Single,
        "<content/><paragraph>Our page</paragraph>",
        on("type", "page"),
    )
    .await;
    let header = |text: &str| format!("<section><paragraph>{text}</paragraph></section>");
    written(&mut ann, Part::Header, &header("Everywhere"), json!([])).await;
    written(&mut ann, Part::Header, &header("For pages"), on("type", "page")).await;
    written(&mut ann, Part::Header, &header("In front"), on("front", "")).await;

    // The header at the top, and which template is around the content.
    let see = async |path: &str| {
        let html = plain(&app.get(path).await);
        let has = |text: &&str| html.contains(&format!(">{text}</p>"));
        let found: Vec<_> = ["Everywhere", "For pages", "In front", "Our list", "Our page"]
            .into_iter()
            .filter(has)
            .collect();
        found.join(", ")
    };
    assert_eq!(see("/").await, "In front, Our list");
    assert_eq!(see("/welcome").await, "For pages, Our page");
    let newest = "<th scope=\"row\">Newest posts";
    ann.get("/dashboard/templates").await.assert_dont_see(newest);

    let id = page["id"].as_str().unwrap();
    ann.post(&format!("/dashboard/entries/{id}/front-page"), &[]).await;
    assert_eq!(see("/").await, "In front, Our page");
    app.get("/welcome")
        .await
        .assert_status(301)
        .assert_header("location", "/");
    assert_eq!(see("/post").await, "Everywhere, Our list");
    // The rest of the list goes on where it is.
    let html = plain(&app.get("/post").await);
    let older = format!("/post?older={}", between(&html, "/post?older=", "\""));
    app.get(&older)
        .await
        .assert_ok()
        .assert_see("Loaf 1")
        .assert_dont_see("Loaf 3");
    // The page Templates has a line for both.
    let table = ann.get("/dashboard/templates").await;
    table.assert_see("<th scope=\"row\">Front page").assert_see(newest);

    // Taken off the site, the list is in front again.
    ann.act(&page, "unpublish").await;
    assert_eq!(see("/").await, "In front, Our list");
}
