//! CSS and fonts of a site's own, all the way from whoever brings them to what visitors get (record 0005, decisions 40 and 42).

use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value as Json, json};

use crate::backup::{Site, is_another_database, tar};
use crate::mcp::let_ai_publish;
use crate::photos::photo;
use crate::support::*;
use crate::tool::*;

fn font(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/../fonts/tests/files/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

impl Browser<'_> {
    async fn send_font(&mut self, name: &str, file: Vec<u8>) -> TestResponse {
        let request = self.app.post(format!("/api/v1/fonts?file={name}"));
        let request = request
            .header("content-type", "application/octet-stream")
            .header("sec-fetch-site", "same-origin");
        self.send(request.body(file)).await
    }

    /// Bring a file, and give its short name.
    async fn bring_font(&mut self, name: &str) -> String {
        let answer = self.send_font(name, font(name)).await;
        assert_eq!(answer.status(), 201, "{}", answer.text());
        answer.json()["font"].as_str().unwrap().to_owned()
    }

    async fn delete_api(&mut self, path: &str) -> (u16, Json) {
        let request = self.app.delete(format!("/api/v1{path}"));
        let answer = self
            .send(
                request
                    .header("content-type", "application/json")
                    .header("sec-fetch-site", "same-origin"),
            )
            .await;
        (answer.status().as_u16(), answer.json())
    }

    async fn design(&mut self) -> Json {
        self.get_api("/design").await
    }

    async fn try_design(&mut self, change: Json) -> (u16, Json) {
        let version = self.design().await["version"].clone();
        self.try_api("/design", json!({ "version": version, "change": change }))
            .await
    }

    async fn change_design(&mut self, change: Json) -> Json {
        let (status, json) = self.try_design(change).await;
        assert_eq!(status, 200, "{json}");
        json
    }

    /// A page with these elements, on the site. Gives its address.
    async fn on_site(&mut self, title: &str, root: Json) -> (Json, String) {
        let body = json!({ "title": title, "content": { "root": root } });
        let page = self.api("/content/page", body).await;
        let live = self.act(&page, "publish").await;
        let address = format!("/{}", live["slug"].as_str().unwrap());
        (live, address)
    }
}

fn paragraph(text: &str, style: Json) -> Json {
    json!({ "type": "core/paragraph", "props": { "text": text }, "style": style })
}

/// All three kinds are on a page in one `<style>`, which its policy names, over the rest and in their order.
#[laravel::test]
async fn css_reaches_visitors_from_all_three_places(app: Application) {
    let mut ann = ann(&app).await;
    let picture = ann.upload("sea.png", photo(400, 300, 1)).await;
    let id = picture["id"].as_str().unwrap().to_owned();
    ann.change_design(json!({ "css": format!(".card {{ background: url(\"picture:{id}\") }}") }))
        .await;
    let root = json!([
        { "type": "core/css", "style": { "css": ".card { color: var(--color-accent) }" } },
        paragraph("Bread", json!({ "class": "card", "css": "&:hover { translate: 0 -4px }" })),
    ]);
    let (_, address) = ann.on_site("Bread", root).await;
    let (look, html) = its_look(&app.get(&address).await);
    let at = |words: &str| look.find(words).unwrap_or_else(|| panic!("{words}: {look}"));
    let (site, of_page, element) = (
        at("@layer custom.site{"),
        at("@layer custom.page{"),
        at("@layer custom.element{"),
    );
    assert!(site < of_page && of_page < element);
    assert!(
        look.contains("background:url(\"/media/") && !look.contains("picture:"),
        "{look}"
    );
    assert!(html.contains("card") && !html.contains("css="), "{html}");
    // Nobody reads there how it was written, or who did.
    assert!(!html.contains(".card"), "{html}");

    // The picture is used, and says so everywhere.
    let details = ann.get_api(&format!("/media/{id}")).await;
    assert_eq!(details["used_in"]["design"], json!(["css"]));
    ann.get(&format!("/dashboard/media/{id}"))
        .await
        .assert_see("The CSS of the whole site");

    // Another page has that of the site, and nothing of this one.
    let (_, other) = ann.on_site("Rolls", json!([paragraph("Rolls", json!({}))])).await;
    let (look, _) = its_look(&app.get(&other).await);
    assert!(look.contains("custom.site{") && !look.contains("custom.page{") && !look.contains("custom.element{"));
}

/// What nobody should bring, tried on one site, because making one asks the database for much.
#[laravel::test]
async fn hostile_css_and_files_that_are_no_fonts_leave_nothing(app: Application) {
    let mut ann = ann(&app).await;
    hostile_css(&mut ann).await;
    files_that_are_no_fonts(&mut ann).await;
}

#[laravel::test]
async fn administrators_bring_fonts_and_take_them_away(app: Application) {
    let mut ann = ann(&app).await;
    only_administrators(&app, &mut ann).await;
    deleting_a_font(&app, &mut ann).await;
}

/// What could harm a site or its visitors is refused with its place, over the API too, and nothing is changed.
async fn hostile_css(ann: &mut Browser<'_>) {
    let entry = ann.write("page", "Bread", "Rye").await;
    let id = entry["id"].as_str().unwrap().to_owned();
    let block = entry["content"]["root"][0]["id"].clone();
    for (css, line) in [
        ("@import url(https://example.com/a.css);", 1),
        (".a { top: 0 }\n.b { background: url(https://example.com/a.png) }", 2),
        (".b { background: url(//example.com/a.png) }", 1),
        (".b { background: \\75rl(https://example.com/a.png) }", 1),
        (".b { background: image-set(\"https://example.com/a.png\" 1x) }", 1),
        ("input[value^=a] { background: url(/api/v1/entries) }", 1),
        ("@font-face { font-family: x; src: url(https://example.com/a) }", 1),
        ("a { top: 0 }\n\n}</style><script>alert(1)</script>", 3),
        (".b { --x: url(https://example.com/a.png) }", 1),
    ] {
        let (status, said) = ann.try_design(json!({ "css": css })).await;
        let message = said["error"]["message"].as_str().unwrap_or_default();
        assert_eq!(status, 422, "{css}: {said}");
        assert!(
            message.contains(&format!("line {line}, character ")),
            "{css}: {message}"
        );
        for change in [
            json!([{ "do": "insert", "block": { "type": "core/css", "style": { "css": css } }, "at": { "start_of": null } }]),
            json!([{ "do": "set_style", "block": block, "style": { "css": css } }]),
        ] {
            let body = json!({ "version": entry["version"], "edits": change });
            let (status, said) = ann.try_api(&format!("/entries/{id}/edits"), body).await;
            assert_eq!(status, 422, "{css}: {said}");
        }
    }
    // For one element, nothing around it.
    for css in ["body:has(&) { display: none }", "& + p { top: 0 }", "} body { top: 0 "] {
        let edits = json!([{ "do": "set_style", "block": block, "style": { "css": css } }]);
        let body = json!({ "version": entry["version"], "edits": edits });
        let (status, said) = ann.try_api(&format!("/entries/{id}/edits"), body).await;
        assert_eq!(status, 422, "{css}: {said}");
    }
    assert_eq!(ann.design().await["css"], "");
    let now = ann.get_api(&format!("/entries/{id}")).await;
    assert_eq!(now["version"], entry["version"]);
}

/// An editor doesn't write CSS, whichever way it's sent, and isn't offered it.
async fn only_administrators(app: &Application, ann: &mut Browser<'_>) {
    let mut eva = invited(ann, ("Eva Editor", "eva@example.com"), "editor").await;
    let root = json!([paragraph("Bread", json!({ "css": "top: 0" }))]);
    let body = json!({ "title": "x", "content": { "root": root } });
    let (status, said) = eva.try_api("/content/page", body).await;
    assert_eq!((status, &said["error"]["action"]), (403, &json!("write_css")), "{said}");
    let (status, _) = eva.try_design(json!({ "css": "a { top: 0 }" })).await;
    assert_eq!(status, 403);
    assert_eq!(eva.send_font("vary.ttf", font("vary.ttf")).await.status(), 403);
    let page = eva.write("page", "Rolls", "Rolls").await;
    let build = eva
        .get(&format!("/dashboard/entries/{}/build", page["id"].as_str().unwrap()))
        .await;
    build
        .assert_ok()
        .assert_dont_see("build-css")
        .assert_dont_see("data-css=");
    let build = ann
        .get(&format!("/dashboard/entries/{}/build", page["id"].as_str().unwrap()))
        .await;
    build
        .assert_ok()
        .assert_see("build-css")
        .assert_see("data-css=\"site\"");
    // Nobody at all.
    let answer = app
        .post("/api/v1/fonts?file=a.ttf")
        .header("content-type", "font/ttf")
        .body(font("vary.ttf"))
        .await;
    assert_eq!(answer.status(), 401);
}

/// Two families at once, one of several files and one in a single file: each is its name, its weights and an address of its own.
#[laravel::test]
async fn fonts_come_in_and_visitors_get_them_from_the_site(app: Application) {
    let mut ann = ann(&app).await;
    for name in [
        "block-300.ttf",
        "block-400.woff2",
        "block-700.otf",
        "block-400-italic.woff2",
    ] {
        assert_eq!(ann.bring_font(name).await, "test-block", "{name}");
    }
    assert_eq!(ann.bring_font("vary.ttf").await, "test-vary");
    let fonts = ann.get_api("/fonts").await["fonts"].clone();
    let weights = |at: usize| -> Vec<(Json, Json)> {
        let files = fonts[at]["files"].as_array().unwrap().iter();
        files
            .map(|file| (file["weight"].clone(), file["italic"].clone()))
            .collect()
    };
    assert_eq!(
        weights(0),
        [
            (json!([300, 300]), json!(false)),
            (json!([400, 400]), json!(false)),
            (json!([400, 400]), json!(true)),
            (json!([700, 700]), json!(false)),
        ]
    );
    assert_eq!(weights(1), [(json!([300, 700]), json!(false))]);
    assert_eq!(fonts[1]["files"][0]["axes"], json!(["wght"]));

    // A page has nothing of them before somebody uses one.
    let (_, address) = ann.on_site("Bread", json!([paragraph("Bread", json!({}))])).await;
    let (look, _) = its_look(&app.get(&address).await);
    assert!(
        !look.contains("@font-face{font-family:\"Test") && !look.contains("src:url(\"/fonts/"),
        "{look}"
    );

    ann.change_design(json!({ "font": { "text": "test-block" } })).await;
    let page = app.get(&address).await;
    let policy = page.header("content-security-policy").unwrap().to_owned();
    assert!(policy.contains("font-src 'self'"), "{policy}");
    let (look, html) = its_look(&page);
    assert!(
        look.contains("{font-family:\"Test Block\"") && !look.contains("{font-family:\"Test Vary\""),
        "{look}"
    );
    assert!(
        look.contains("font-display:swap") && look.contains("size-adjust:"),
        "{look}"
    );
    // Only the file of ordinary text is asked for at once, and the one of the heading, which is still ours.
    let regular = fonts[0]["files"][1]["address"].as_str().unwrap();
    assert_eq!(html.matches("rel=\"preload\"").count(), 2, "{html}");
    assert!(html.contains(&format!("href=\"{regular}\"")), "{html}");

    // One element with the other, and CSS that says its real name.
    for style in [
        json!({ "base": { "font": "font.test-vary" } }),
        json!({ "css": "font-family: \"Test Vary\", serif" }),
        json!({ "css": "font-family: var(--font-test-vary)" }),
    ] {
        let (_, address) = ann.on_site("Rolls", json!([paragraph("Rolls", style)])).await;
        let (look, _) = its_look(&app.get(&address).await);
        assert!(
            look.contains("font-family:\"Test Vary\"") && look.contains("font-weight:300 700"),
            "{look}"
        );
    }

    let file = app.get(regular).await;
    file.assert_ok();
    assert_eq!(file.header("content-type"), Some("font/woff2"));
    let cache = file.header("cache-control").unwrap();
    assert!(
        cache.contains("immutable") && cache.contains("max-age=31536000"),
        "{cache}"
    );
    assert!(file.bytes().starts_with(b"wOF2"));
    // Only what the site has, under exactly that name.
    let other = fonts[1]["files"][0]["address"].as_str().unwrap();
    let (key, hash) = (regular.rsplit_once('/').unwrap().0, other.rsplit_once('/').unwrap().1);
    for wrong in [
        format!("{key}/{hash}"),
        format!("{key}/original"),
        format!("{key}/..%2f{hash}"),
    ] {
        assert_eq!(app.get(&wrong).await.status(), 404, "{wrong}");
    }
}

/// Files that aren't fonts, and those that are broken, leave nothing, and each is told why in the person's own language.
async fn files_that_are_no_fonts(ann: &mut Browser<'_>) {
    let whole = font("block-300.ttf");
    let mut bent = whole.clone();
    bent[12..16].copy_from_slice(b"zzzz");
    for (file, why) in [
        (b"<svg xmlns='http://www.w3.org/2000/svg'/>".to_vec(), "not_a_font"),
        (whole[..whole.len() / 3].to_vec(), "broken"),
        (b"ttcf\0\x01\0\0\0\0\0\x01".to_vec(), "collection"),
        (vec![0; 11 * 1024 * 1024], "too_large"),
    ] {
        let answer = ann.send_font("a.ttf", file).await;
        let status = answer.status().as_u16();
        let error = answer.json()["error"].clone();
        assert_eq!(
            (&error["code"], &error["font"]),
            (&json!("font"), &json!(why)),
            "{error}"
        );
        assert_eq!(status, if why == "too_large" { 413 } else { 422 });
        assert!(error["message"].as_str().unwrap().len() > 20, "{error}");
    }
    let bent = ann.send_font("a.ttf", bent).await;
    assert!(bent.status() == 422 || bent.status() == 201, "{}", bent.text());
    if bent.status() == 422 {
        assert_eq!(ann.get_api("/fonts").await["fonts"], json!([]));
    }
}

/// A font that is used says where first. Then those places get the usual one, and nobody gets the file.
async fn deleting_a_font(app: &Application, ann: &mut Browser<'_>) {
    let short = ann.bring_font("stair-400.ttf").await;
    let (page, address) = ann
        .on_site(
            "Bread",
            json!([paragraph("Bread", json!({ "base": { "font": "font.test-stair" } }))]),
        )
        .await;
    ann.change_design(json!({ "font": { "heading": short }, "css": "h1 { font-family: \"Test Stair\" }" }))
        .await;
    let uses = ann.get_api(&format!("/fonts/{short}/uses")).await;
    assert_eq!(uses["design"], json!(["font.heading", "css"]));
    assert_eq!(uses["entries"][0]["id"], page["id"]);
    let file = ann.get_api("/fonts").await["fonts"][0]["files"][0]["address"].clone();
    let (status, said) = ann.delete_api(&format!("/fonts/{short}")).await;
    assert_eq!(status, 422);
    let message = said["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("font.heading") && message.contains("in the CSS of the site"),
        "{message}"
    );
    let (status, design) = ann.delete_api(&format!("/fonts/{short}?also_used=true")).await;
    assert_eq!((status, &design["fonts"]), (200, &json!([])));
    let page = app.get(&address).await;
    page.assert_ok();
    let (look, _) = its_look(&page);
    assert!(!look.contains("@font-face{font-family:\"Test Stair\""), "{look}");
    assert_eq!(app.get(file.as_str().unwrap()).await.status(), 404);
    assert_eq!(ann.delete_api(&format!("/fonts/{short}")).await.0, 404);
}

/// A tool writes CSS and brings a font only with what it was given, and never the rest of the design.
#[laravel::test]
async fn a_tool_writes_css_when_it_may(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    let page = ann.write("page", "Bread", "Rye").await;
    let id = &page["id"];
    let block = &page["content"]["root"][0]["id"];
    let edit = |css: &str| {
        let edits = json!([{ "do": "set_style", "block": block, "style": { "css": css } }]);
        json!({ "id": id, "version": page["version"], "edits": edits })
    };
    let site = json!({ "version": 0, "css": ".a { top: 0 }" });
    let usual = Tool::connect(&mut ann, &EVERYTHING).await;
    usual.refused("edit_content", edit("top: 0")).await;
    usual.refused("change_site_css", site.clone()).await;

    let mut form = EVERYTHING.to_vec();
    form.insert(0, ("css", "on"));
    let all = Tool::connect(&mut ann, &form).await;
    let wrong = all
        .try_call("edit_content", edit("top: 0;\n& + p { top: 0 }"))
        .await
        .unwrap_err();
    assert!(
        wrong["message"].as_str().unwrap().contains("line 2, character 3"),
        "{wrong}"
    );
    all.call("edit_content", edit("top: 0")).await;
    let text = all
        .call("get_content", json!({ "id": id, "view": "text" }))
        .await
        .to_string();
    assert!(text.contains("css=\\\"top: 0\\\""), "{text}");
    // The CSS of the site is live at once, so it's published.
    all.refused("change_site_css", site.clone()).await;
    let_ai_publish(&mut ann).await;
    let all = Tool::connect(&mut ann, &form).await;
    let done = all.call("change_site_css", site).await;
    assert_eq!(done["css"], ".a { top: 0 }");
    let seen = all.call("get_design", json!({})).await;
    assert_eq!((&seen["css"], &seen["version"]), (&done["css"], &done["version"]));

    let file = laravel_base64(&font("stair-400.ttf"));
    let brought = all.call("add_font", json!({ "file": file })).await;
    assert_eq!(
        (&brought["token"], &brought["name"]),
        (&json!("font.test-stair"), &json!("Test Stair"))
    );
    let wrong = all
        .try_call("add_font", json!({ "file": laravel_base64(b"no font") }))
        .await;
    assert!(wrong.is_err(), "{wrong:?}");
    let only_reads = Tool::connect(&mut ann, &USUAL).await;
    only_reads.refused("add_font", json!({ "file": file })).await;

    // An editor can't give a tool what they may not do themselves.
    let mut eva = invited(&mut ann, ("Eva Editor", "eva@example.com"), "editor").await;
    let hers = Tool::connect(&mut eva, &form).await;
    hers.refused("edit_content", edit("top: 1px")).await;
}

fn laravel_base64(bytes: &[u8]) -> String {
    use base64::prelude::*;
    BASE64_STANDARD.encode(bytes)
}

/// Fonts and CSS are in a backup, and work on the site that it becomes, at another place.
#[tokio::test]
async fn a_backup_has_the_fonts_and_the_css() {
    if is_another_database() {
        return;
    }
    let site = Site::filled().await;
    let app = site.start();
    let mut ann = Browser::new(&app).await;
    ann.sign_in_with(ANN.1, PASSWORD).await;
    let short = ann.bring_font("stair-400.ttf").await;
    let picture = ann.get_api("/media").await["pictures"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ann.change_design(
        json!({ "font": { "text": short }, "css": format!("a {{ background: url(\"picture:{picture}\") }}") }),
    )
    .await;
    let (_, address) = ann
        .on_site("Bread", json!([paragraph("Bread", json!({ "css": "top: 1px" }))]))
        .await;
    let before = its_look(&app.get(&address).await).0;
    let file = ann.get_api("/fonts").await["fonts"][0]["files"][0]["address"]
        .as_str()
        .unwrap()
        .to_owned();
    let bytes = app.get(&file).await.bytes().to_vec();
    drop(ann);
    drop(app);
    site.closed().await;
    let out = tempfile::tempdir().unwrap();
    let to = tar(&out);
    site.run(&format!("backup {}", to.display())).await.assert_successful();
    let other = Site::new();
    other
        .run(&format!("restore {}", to.display()))
        .await
        .assert_successful();
    let app = other.start();
    assert_eq!(its_look(&app.get(&address).await).0, before);
    assert_eq!(app.get(&file).await.bytes(), &bytes[..]);
    drop(app);
    other.closed().await;
}
