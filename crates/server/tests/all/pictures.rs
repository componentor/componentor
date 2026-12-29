//! Pictures in pages and posts over HTTP (record 0009, build step 3): what visitors get and what they don't, what the
//! editor gets, and what is asked of whoever saves.

use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Value as Json, json};

use crate::media::keep_files_apart;
use crate::photos::{drawing, film, photo};
use crate::support::*;

fn text(json: &Json) -> &str {
    json.as_str().unwrap()
}

fn picture(of: &Json, more: &[(&str, Json)]) -> Json {
    let mut props = json!({ "picture": of["id"] });
    for (name, value) in more {
        props[*name] = value.clone();
    }
    json!({ "type": "core/picture", "props": props })
}

/// A published post with these pictures.
async fn published(ann: &mut Browser<'_>, title: &str, main: &Json, root: &[Json]) -> Json {
    let body = json!({ "title": title, "content": { "root": root }, "fields": { "main_picture": main } });
    let entry = ann.api("/content/post", body).await;
    ann.act(&entry, "publish").await
}

/// The part of a picture's addresses that no other file has.
fn key(picture: &Json) -> &str {
    text(&picture["file"]["copies"][0]["address"])
        .split('/')
        .nth(2)
        .unwrap()
}

/// The first `<img>` of a page that has this in it.
fn img<'a>(html: &'a str, with: &str) -> &'a str {
    html.split("<img")
        .skip(1)
        .map(|rest| rest.split('>').next().unwrap())
        .find(|img| img.contains(with))
        .unwrap_or_else(|| panic!("no picture with {with}: {html}"))
}

fn meta(html: &str, name: &str) -> Option<String> {
    let rest = html.split(&format!("<meta property=\"{name}\" content=\"")).nth(1)?;
    Some(rest.split('"').next().unwrap().replace("&#x2f;", "/"))
}

#[laravel::test]
async fn a_picture_that_is_only_for_sharing_isnt_at_the_top(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let loaf = ann.upload("loaf.png", photo(900, 600, 1)).await;
    let main = json!({ "picture": loaf["id"], "description": "A loaf" });
    let mut shared = main.clone();
    shared["only_shared"] = json!(true);
    for (title, main, count) in [("Top", &main, 1), ("Shared", &shared, 0)] {
        let entry = published(&mut ann, title, main, &[]).await;
        assert_eq!(&entry["fields"]["main_picture"], main);
        let page = app.get(format!("/post/{}", text(&entry["slug"]))).await;
        let html = page.text();
        let article = html.split("<main").nth(1).unwrap();
        assert_eq!(article.matches("<img").count(), count, "{title}");
        assert!(meta(&html, "og:image").unwrap().contains(key(&loaf)), "{title}");
    }
}

#[laravel::test]
async fn visitors_get_pictures_that_fit_their_screen(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let loaf = ann.upload("loaf.png", photo(1500, 1000, 1)).await;
    let snow = ann.upload("snow.gif", film(2)).await;
    let sign = ann.upload("sign.svg", drawing("<circle r=\"3\"/>")).await;
    let mug = ann.upload("mug.png", photo(1400, 700, 3)).await;
    let main = json!({ "picture": mug["id"], "description": "A \"mug\"" });
    let root = [
        picture(
            &loaf,
            &[
                ("description", json!("A loaf")),
                ("caption", json!("Baked <today>")),
                ("width", json!("wide")),
            ],
        ),
        picture(&snow, &[("description", json!("Snow"))]),
        picture(&sign, &[("decorative", json!(true))]),
    ];
    published(&mut ann, "Bread", &main, &root).await;

    let page = app.get("/post/bread").await.assert_ok().text();
    // Only the main picture is fetched at once. Every one says its size, so that nothing jumps.
    assert_eq!(page.matches("fetchpriority").count(), 1);
    let first = img(&page, "fetchpriority=\"high\"");
    assert!(
        first.contains(key(&mug)) && first.contains("width=\"1400\" height=\"700\""),
        "{first}"
    );
    let second = img(&page, "alt=\"A loaf\"");
    for part in [
        " 320w, ",
        " 640w, ",
        "sizes=\"",
        "width=\"1500\" height=\"1000\"",
        "loading=\"lazy\"",
    ] {
        assert!(second.contains(part), "{part}: {second}");
    }
    assert!(page.contains("<figcaption>Baked &lt;today&gt;</figcaption>"));
    // What moves has a button that needs no script, and a still picture for whoever wants one.
    for part in [
        "type=\"checkbox\"",
        "<span>Stop the movement</span>",
        "(prefers-reduced-motion: reduce)",
    ] {
        assert!(page.contains(part), "{part}: {page}");
    }
    assert!(img(&page, "class=\"drawing\"").contains("alt=\"\""));
    assert!(!page.contains("<circle"), "a drawing is only ever a file");
    let mut addresses = 0;
    for source in page.split(" src=\"").skip(1) {
        let copy = app.get(source.split('"').next().unwrap()).await;
        copy.assert_ok();
        addresses += 1;
    }
    assert_eq!(addresses, 5);

    // What is shown when the address is shared: a whole address, of a photo that others can read.
    let shared = meta(&page, "og:image").unwrap();
    assert!(shared.starts_with("http") && shared.contains("/media/"), "{shared}");
    assert_eq!(meta(&page, "og:image:width").as_deref(), Some("1280"));
    assert_eq!(meta(&page, "og:image:height").as_deref(), Some("640"));
    assert!(meta(&page, "og:image:alt").unwrap().contains("mug"));
    // Nothing moves in the list.
    let front = app.get("/").await.text();
    assert!(front.contains(key(&mug)) && !front.contains("checkbox"), "{front}");

    // The same over the API, for a site of someone's own.
    let public = app.get("/api/v1/content/post?status=publish").await;
    assert_ne!(public.status(), 200, "the API is for those who are signed in");
}

/// A drawing can't be shown by those who show links, and a post without a main picture shows none.
#[laravel::test]
async fn a_drawing_is_not_shown_when_shared(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let sign = ann.upload("sign.svg", drawing("")).await;
    published(&mut ann, "Sign", &json!({ "picture": sign["id"] }), &[]).await;
    published(&mut ann, "Inside", &Json::Null, &[picture(&sign, &[])]).await;
    for path in ["/post/sign", "/post/inside"] {
        let page = app.get(path).await.assert_ok().text();
        assert_eq!(meta(&page, "og:image"), None, "{path}");
        assert!(page.contains("class=\"drawing\""), "{path}");
    }
}

#[laravel::test]
async fn only_what_is_published_shows_its_pictures(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let first = ann.upload("first.png", photo(300, 200, 1)).await;
    let secret = ann.upload("secret.png", photo(300, 200, 2)).await;
    let live = published(&mut ann, "Bread", &json!({ "picture": first["id"] }), &[]).await;
    let id = text(&live["id"]);
    let edits = json!({ "version": live["version"], "edits": [
        { "do": "set_field", "field": "main_picture", "value": { "picture": secret["id"] } },
    ] });
    let edited = ann.api(&format!("/entries/{id}/edits"), edits).await["entry"].clone();
    assert_eq!(edited["fields"]["main_picture"]["picture"], secret["id"]);
    for path in ["/", "/post/bread"] {
        let page = app.get(path).await.assert_ok().text();
        assert!(
            page.contains(key(&first)) && !page.contains(key(&secret)),
            "{path}: {page}"
        );
    }
    // Both are used, and the library says where.
    for picture in [&first, &secret] {
        let uses = ann
            .get(&format!("/api/v1/media/uses?ids={}", text(&picture["id"])))
            .await
            .json();
        assert_eq!(uses["entries"][0]["title"], "Bread", "{uses}");
    }
    ann.act(&edited, "publish").await;
    assert!(app.get("/post/bread").await.text().contains(key(&secret)));
}

/// In the trash, there's an empty place of the same shape. A restored one is back, and a deleted one leaves nothing.
#[laravel::test]
async fn what_happens_in_the_library_happens_on_the_pages(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let loaf = ann.upload("loaf.png", photo(640, 400, 1)).await;
    let main = json!({ "picture": loaf["id"] });
    let entry = published(&mut ann, "Bread", &main, &[picture(&loaf, &[])]).await;
    let at = format!("/media/{}", text(&loaf["id"]));
    let page = async || app.get("/post/bread").await.assert_ok().text();
    assert_eq!(page().await.matches("<img").count(), 2);

    ann.api(&format!("{at}/trash"), json!({})).await;
    let without = page().await;
    assert_eq!((without.matches("<img").count(), meta(&without, "og:image")), (0, None));
    assert_eq!(without.matches("viewBox=\"0 0 640 400\"").count(), 2);
    // Whoever writes it sees why, and which picture it is.
    let open = ann.get(&format!("/api/v1/entries/{}", text(&entry["id"]))).await.json();
    let gone = &open["pictures"][0];
    assert_eq!((&gone["state"], &gone["name"]), (&json!("trash"), &json!("loaf.png")));

    ann.api(&format!("{at}/restore"), json!({})).await;
    let before = page().await;
    assert_eq!(before.matches("<img").count(), 2);
    let request = app
        .post(format!("/api/v1{at}/replace"))
        .header("content-type", "application/octet-stream");
    let request = request.header("sec-fetch-site", "same-origin").body(photo(500, 500, 9));
    let new = ann.send(request).await.assert_ok().json()["picture"].clone();
    let after = page().await;
    assert!(after.contains(key(&new)) && !after.contains(key(&loaf)));

    ann.api(&format!("{at}/trash"), json!({})).await;
    ann.api("/media/trash/empty", json!({})).await;
    let gone = page().await;
    assert!(!gone.contains("<img") && !gone.contains("viewBox=\"0 0 500"), "{gone}");
    // The page still opens for whoever writes it, and can be saved and published.
    let id = text(&entry["id"]);
    let open = ann.get(&format!("/api/v1/entries/{id}")).await.json();
    assert_eq!(open["pictures"][0], json!({ "id": loaf["id"], "state": "gone" }));
    ann.get(&format!("/dashboard/entries/{id}")).await.assert_ok();
    let published = ann.act(&open, "publish").await;
    assert_eq!(published["pictures"], json!([]));
}

#[laravel::test]
async fn whoever_saves_may_use_pictures_that_exist(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let loaf = ann.upload("loaf.png", photo(64, 40, 1)).await;
    let mut leo = invited(&mut ann, ("Leo Looker", "leo@example.com"), "contributor").await;
    let body = |id: &Json| json!({ "title": "x", "content": { "root": [{ "type": "core/picture", "props": { "picture": id } }] } });
    // Uses, but doesn't upload.
    leo.api("/content/post", body(&loaf["id"])).await;
    let request = app
        .post("/api/v1/media?name=x")
        .header("content-type", "application/octet-stream");
    let request = request.header("sec-fetch-site", "same-origin").body(photo(9, 9, 9));
    assert_eq!(leo.send(request).await.status(), 403);
    let page = leo.get("/dashboard/content/post/new").await.text();
    assert!(!page.contains("type=\"file\""));

    let nowhere = json!("0192f0c1-0000-7000-8000-000000000000");
    for id in [nowhere, json!("https://elsewhere.example/a.png"), json!(null), json!(7)] {
        let (status, answer) = ann.try_api("/content/post", body(&id)).await;
        assert_eq!(status, 422, "{id}: {answer}");
        let fields = json!({ "title": "x", "fields": { "main_picture": id } });
        if !id.is_null() {
            assert_eq!(ann.try_api("/content/post", fields).await.0, 422, "{id}");
        }
    }
}

/// The history says what was done with a picture in words, and shows no ids.
#[laravel::test]
async fn the_history_names_pictures(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let loaf = ann.upload("loaf.png", photo(64, 40, 1)).await;
    let mug = ann.upload("mug.png", photo(64, 40, 2)).await;
    let live = published(
        &mut ann,
        "Bread",
        &json!({ "picture": loaf["id"] }),
        &[picture(&loaf, &[])],
    )
    .await;
    let id = text(&live["id"]);
    app.travel(2.hours());
    ann.sign_in().await;
    let element = &live["content"]["root"][0]["id"];
    let edits = json!({ "version": live["version"], "edits": [
        { "do": "set", "block": element, "settings": { "description": "A brown loaf", "width": "wide" } },
        { "do": "set_field", "field": "main_picture", "value": { "picture": mug["id"] } },
    ] });
    ann.api(&format!("/entries/{id}/edits"), edits).await;
    let list = ann
        .get(&format!("/dashboard/entries/{id}/history"))
        .await
        .assert_ok()
        .text()
        .replace("&#x2f;", "/");
    let link = list
        .split("href=\"")
        .map(|rest| rest.split('"').next().unwrap())
        .find(|link| link.contains("change="))
        .unwrap_or_else(|| panic!("no change to open: {list}"));
    let page = ann.get(&link.replace("&amp;", "&")).await.assert_ok().text();
    for part in [
        "Main picture",
        "mug.png",
        "loaf.png",
        "A brown loaf",
        "Wider than the text",
    ] {
        assert!(page.contains(part), "{part}: {page}");
    }
    let words = page
        .split('<')
        .filter_map(|part| part.split('>').nth(1))
        .collect::<String>();
    assert!(
        !words.contains(text(&loaf["id"])) && !words.contains("decorative"),
        "{words}"
    );
}
