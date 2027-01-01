//! What is behind a section, numbers that count and slides that turn, as they come over HTTP and from an AI tool (record 0005,
//! step 7). How each is written is tested in the core, and how it looks in the browser tests.

use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value as Json, json};

use crate::media::keep_files_apart;
use crate::photos::{photo, video};
use crate::support::*;
use crate::tool::{Tool, USUAL, shelf};

async fn publish(ann: &mut Browser<'_>, title: &str, root: &Json) -> Json {
    let entry = json!({ "title": title, "content": { "root": root } });
    let entry = ann.api("/content/page", entry).await;
    ann.act(&entry, "publish").await
}

impl Browser<'_> {
    async fn send_video(&mut self, id: &str, file: Vec<u8>) -> TestResponse {
        let request = self.app.post(format!("/api/v1/media/{id}/film"));
        let request = request
            .header("content-type", "video/mp4")
            .header("sec-fetch-site", "same-origin");
        self.send(request.body(file)).await
    }
}

fn policy(page: &TestResponse) -> &str {
    page.header("content-security-policy").unwrap()
}

/// One site for all of it, because making one asks the database for much.
#[laravel::test]
async fn a_picture_can_have_a_video_that_everybody_can_play(app: Application) {
    keep_files_apart();
    let mut ann = ann(&app).await;
    let picture = ann.upload("bread.png", photo(700, 400, 1)).await;
    let id = picture["id"].as_str().unwrap();
    no_video_for_everybody(&mut ann, id).await;
    let still = ann.get_api(&format!("/media/{id}")).await;
    assert_eq!(
        (&still["picture"]["file"]["width"], &still["picture"]["file"]["film"]),
        (&json!(700), &Json::Null),
        "{still}"
    );
    behind_a_section(&app, &mut ann, id).await;
}

#[laravel::test]
async fn a_page_has_what_it_uses_however_it_is_made(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    pays_only_for_what_it_uses(&app, &mut ann).await;
    slides_and_backgrounds_of_a_tool(&mut ann).await;
    changes_where_the_site_says(&app, &mut ann).await;
}

async fn behind_a_section(app: &Application, ann: &mut Browser<'_>, id: &str) {
    let answer = ann.send_video(id, video("avc1", b"PICTURES OF BREAD")).await;
    assert_eq!(answer.status(), 200, "{}", answer.text());
    let film = answer.json()["picture"]["file"]["film"].clone();
    assert_eq!((&film["width"], &film["height"]), (&json!(640), &json!(360)));
    let address = film["address"].as_str().unwrap();

    // Without what the file said of its place, and a browser can ask for a part of it.
    let whole = app.get(address).await;
    whole.assert_ok();
    assert_eq!(whole.header("content-type"), Some("video/mp4"));
    assert_eq!(
        whole.header("cache-control"),
        Some("public, max-age=31536000, immutable")
    );
    let text = String::from_utf8_lossy(whole.bytes()).into_owned();
    assert!(
        text.contains("PICTURES OF BREAD") && !text.contains("59.9139"),
        "{text}"
    );
    let part = app.get(address).header("range", "bytes=-17").await;
    assert_eq!(
        (part.status().as_u16(), part.bytes().as_ref()),
        (206, &b"PICTURES OF BREAD"[..])
    );

    let root =
        json!([{ "type": "core/section", "style": { "base": { "backVideo": id, "backStart": 5, "backEnd": 9 } } }]);
    publish(ann, "Film", &root).await;
    let page = app.get("/film").await;
    let html = page.text();
    assert!(html.contains(&format!("<video class=\"b-film\" src=\"{address}\" muted playsinline preload=\"none\" data-from=\"5\" data-to=\"9\">")), "{html}");
    assert!(html.contains("<img class=\""), "what is seen until it plays: {html}");
    assert!(policy(&page).contains("; media-src 'self'") && !policy(&page).contains("https:"));

    // It goes and comes back with its picture, and can be taken away.
    let api = format!("/media/{id}");
    ann.api(&format!("{api}/trash"), json!({})).await;
    assert_eq!(app.get(address).await.status(), 404);
    ann.api(&format!("{api}/restore"), json!({})).await;
    app.get(address).await.assert_ok();
    let path = format!("/api/v1{api}/film");
    let request = app.delete(path).json(json!({})).header("sec-fetch-site", "same-origin");
    let gone = ann.send(request).await;
    assert_eq!(
        (gone.status().as_u16(), &gone.json()["file"]["film"]),
        (200, &Json::Null),
        "{}",
        gone.text()
    );
    assert_eq!(app.get(address).await.status(), 404);
    let page = app.get("/film").await;
    assert!(!page.text().contains("<video") && !policy(&page).contains("media-src"));
}

async fn no_video_for_everybody(ann: &mut Browser<'_>, id: &str) {
    for (file, kind, words) in [
        (video("hvc1", b"x"), "not_everywhere", "H.264"),
        (photo(10, 10, 2), "not_a_video", "MP4"),
        (video("avc1", b"PICTURES")[..90].to_vec(), "broken", "middle"),
    ] {
        let answer = ann.send_video(id, file).await;
        assert_eq!(answer.status(), 422);
        let error = &answer.json()["error"];
        assert_eq!((&error["code"], &error["video"]), (&json!("video"), &json!(kind)));
        assert!(error["message"].as_str().unwrap().contains(words), "{error}");
    }
    let nobody = "00000000-0000-7000-8000-000000000000";
    assert_eq!(ann.send_video(nobody, video("avc1", b"x")).await.status(), 404);
    // Whoever may not change the picture doesn't give it a video either.
    let mut bo = invited(ann, ("Bo", "bo@example.com"), "author").await;
    assert_eq!(bo.send_video(id, video("avc1", b"x")).await.status(), 403);
}

async fn pays_only_for_what_it_uses(app: &Application, ann: &mut Browser<'_>) {
    let counter = json!([{ "type": "core/counter", "props": { "number": 3000, "after": "+" } }]);
    publish(ann, "Plain", &json!([{ "type": "core/divider" }])).await;
    publish(ann, "Count", &counter).await;
    let plain = app.get("/plain").await;
    assert!(!policy(&plain).contains("script-src") && !plain.text().contains("<script>"));
    let count = app.get("/count").await;
    assert!(count.text().contains(">3,000</span>+"), "{}", count.text());
    assert_eq!(policy(&count).matches("script-src 'sha256-").count(), 1);
    assert!(!count.text().contains("c-carousel"));
}

/// The same through the API, as text and from a tool, and undone like the rest.
async fn slides_and_backgrounds_of_a_tool(ann: &mut Browser<'_>) {
    let page = ann.write("page", "Bread", "Rye and wheat").await;
    let claude = Tool::connect(ann, &USUAL).await;
    let id = &page["id"];
    let about = claude.call("list_elements", json!({ "element": "carousel" })).await;
    for part in ["every", "pause", "shown", "slideGap"] {
        assert!(about.to_string().contains(part), "{part}: {about}");
    }
    let section = claude.call("list_elements", json!({ "element": "section" })).await;
    for part in ["gradient", "backPicture", "overlay", "linear("] {
        assert!(section.to_string().contains(part), "{part}: {section}");
    }
    let text = "<section style=\"gradient: radial(60% 40% at 50% 0%, color.accent/40%, transparent)\">\n  <carousel \
                every=\"5\" pause=\"none\" style=\"slideGap: 21px\">\n    <counter number=\"3000\" after=\"+\"/>\n  \
                </carousel>\n</section>";
    let whole = json!({ "id": id, "version": page["version"], "text": text });
    claude.call("write_page", whole).await;
    let now = claude.call("get_content", json!({ "id": id, "view": "page" })).await;
    let section = &now["content"]["root"][0];
    assert_eq!(
        section["style"]["base"]["gradient"],
        "radial(60% 40% at 50% 0%, color.accent/40%, transparent)"
    );
    let carousel = &section["slots"]["default"][0];
    assert_eq!(
        (&carousel["props"]["every"], &carousel["props"]["pause"]),
        (&json!(5), &json!("none"))
    );
    let changes = claude.call("list_changes", json!({ "id": id })).await;
    let change = json!({ "id": id, "change": changes["changes"][0]["change"] });
    claude.call("undo_changes", change).await;
    let undone = claude.call("get_content", json!({ "id": id, "view": "text" })).await;
    assert!(undone["text"].as_str().unwrap().contains("Rye and wheat"), "{undone}");
    // It says what is wrong, and a tool only uses the colors of the site.
    for wrong in [
        "linear(120deg, color.accent)",
        "linear(120deg, #ff0000, #00ff00)",
        "url(/x)",
    ] {
        let text = format!("<section style=\"gradient: {wrong}\"/>");
        let whole = json!({ "id": id, "version": undone["version"], "text": text });
        claude.try_call("write_page", whole).await.unwrap_err();
    }
}

/// The site says how wide a tablet and a phone are, and there every page changes. A value of one's own is as exact as it's written.
async fn changes_where_the_site_says(app: &Application, ann: &mut Browser<'_>) {
    let text = |size: &str| {
        json!({ "type": "core/heading", "props": { "level": 2, "text": "Rye" }, "style": {
        "base": { "fontSize": size, "lineHeight": "1.1em", "letterSpacing": "-.4px" }, "phone": { "fontSize": "9vw" } } })
    };
    publish(
        ann,
        "Exact",
        &json!([{ "type": "core/section", "slots": { "default": [text("61px")] } }]),
    )
    .await;
    let design = ann.get_api("/design").await;
    assert_eq!(
        design["tokens"]["screen"][0],
        json!({ "name": "screen.tablet", "value": 1024 })
    );
    let change = |screen: Json| json!({ "version": design["version"], "change": { "screen": screen } });
    let wrong = ann.try_api("/design", change(json!({ "phone": 1024 }))).await;
    assert_eq!(wrong.0, 422);
    ann.api("/design", change(json!({ "tablet": 1025, "phone": 700 })))
        .await;
    let page = app.get("/exact").await.text();
    assert!(
        page.contains("font-size:61px") && page.contains("line-height:1.1em") && page.contains("letter-spacing:-.4px")
    );
    assert!(
        page.contains("@media (width<700px){") && !page.contains("width<768px"),
        "{page}"
    );
    let elements = ann.get_api("/elements").await;
    assert_eq!(elements["widths"][1]["below"], 1025);
}
