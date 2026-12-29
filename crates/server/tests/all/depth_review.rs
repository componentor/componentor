//! A review of 0.2.1: whether one request can end the server, or give an error of its own.

use laravel::testing::prelude::*;
use serde_json::{Value as Json, json};

use crate::support::*;
use crate::tool::*;

const MIB: usize = 1024 * 1024;

/// Bodies that are made to fill the stack or the memory of whoever reads them.
fn hostile(size: usize) -> Vec<(&'static str, &'static str, String)> {
    let json = "application/json";
    let form = "application/x-www-form-urlencoded";
    let many = |part: &str| part.repeat(size / part.len());
    vec![
        ("open lists", json, many("[")),
        ("open objects", json, many("{\"a\":")),
        (
            "120 deep",
            json,
            format!("{}1{}", "{\"a\":".repeat(120), "}".repeat(120)),
        ),
        (
            "small objects",
            json,
            format!("{{\"a\":[{}0]}}", "{\"a\":0},".repeat((size - 20) / 8)),
        ),
        (
            "small lists",
            json,
            format!("{{\"a\":[{}0]}}", "[],".repeat((size - 20) / 3)),
        ),
        ("deep key", form, format!("a{}=1", many("[a]"))),
        ("many deep keys", form, many(&format!("a{}=1&", "[a]".repeat(60)))),
        ("many keys", form, many("a[]=1&")),
        ("escapes", form, many("%5B")),
    ]
}

/// Nobody has signed in.
#[laravel::test]
async fn strangers_can_not_end_the_server(app: Application) {
    let mut ann = ann(&app).await;
    let entry = ann.write("page", "x", "x").await;
    let edits = format!("/api/v1/entries/{}/edits", entry["id"].as_str().unwrap());
    for path in [
        edits.as_str(),
        "/mcp",
        "/oauth/register",
        "/oauth/token",
        "/dashboard/sign-in",
        "/dashboard/sign-in/code",
        "/dashboard/sign-in/passkey",
        "/dashboard/link",
        "/nothing",
    ] {
        for size in [2 * MIB - 10, 4 * MIB - 10] {
            for (what, ty, body) in hostile(size) {
                let request = app
                    .post(path)
                    .header("content-type", ty)
                    .header("sec-fetch-site", "same-origin");
                let status = request.body(body).await.status().as_u16();
                assert_ne!(status, 500, "{path} {what}");
            }
        }
    }
}

fn id(letter: char, number: usize) -> String {
    format!("{letter}{number:09}")
}

/// Ten lists in each other: 20 levels.
fn ten(number: usize) -> Json {
    (0..10).rev().fold(json!([]), |inside, level| {
        json!([{ "id": id('a', number * 10 + level), "type": "core/list", "slots": { "default": [
            { "id": id('b', number * 10 + level), "type": "core/list-item", "props": { "text": "" },
              "slots": { "default": inside } }] } }])
    })[0]
        .take()
}

fn deep_value(levels: usize) -> Json {
    (0..levels).fold(json!(1), |inside, _| json!([inside]))
}

/// An author, in the API and through an AI tool.
#[laravel::test]
async fn authors_and_tools_can_not_end_the_server(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    let page = ann.write("page", "x", "x").await;
    let (entry, version) = (page["id"].as_str().unwrap().to_owned(), page["version"].clone());
    let end = |id: String| json!({ "end_of": id });
    let inserts = |count: usize| -> Vec<Json> {
        let at = |number: usize| {
            if number == 0 {
                json!({ "end_of": null })
            } else {
                end(id('b', number * 10 - 1))
            }
        };
        (0..count)
            .map(|number| json!({ "do": "insert", "block": ten(number), "at": at(number) }))
            .collect()
    };
    // Built from the innermost out: each move puts all there is into the next.
    let mut moves: Vec<Json> = (0..99)
        .map(|number| json!({ "do": "insert", "block": ten(number), "at": { "end_of": null } }))
        .collect();
    moves.extend(
        (1..99)
            .rev()
            .map(|number| json!({ "do": "move", "block": id('a', number * 10), "at": end(id('b', number * 10 - 1)) })),
    );
    let mut removed = inserts(99);
    removed.push(json!({ "do": "remove", "block": id('a', 0) }));
    let mut back = inserts(99);
    back.extend(
        (1..99).map(|number| json!({ "do": "move", "block": id('a', number * 10), "at": { "start_of": null } })),
    );
    let wide: Vec<Json> = (0..1_990)
        .map(|_| json!({ "type": "core/list-item", "props": { "text": "" } }))
        .collect();
    let wide = json!({ "id": "wwwwwwwwww", "type": "core/list", "slots": { "default": wide } });
    let mut again = Vec::new();
    for _ in 0..28 {
        again.push(json!({ "do": "insert", "block": wide, "at": { "end_of": null } }));
        again.push(json!({ "do": "remove", "block": "wwwwwwwwww" }));
    }
    let mut shuffled = vec![json!({ "do": "insert", "block": wide, "at": { "end_of": null } })];
    shuffled.extend((0..499).map(|_| json!({ "do": "move", "block": "wwwwwwwwww", "at": { "start_of": null } })));
    let deep_props = json!([{ "do": "insert", "block": { "type": "core/heading", "props": { "level": deep_value(100), "text": "x" } }, "at": { "end_of": null } }]);
    let lists = vec![
        ("99 inserts", json!(inserts(99))),
        ("6 inserts", json!(inserts(6))),
        ("99 moves", json!(moves)),
        ("deep and removed", json!(removed)),
        ("deep and back out", json!(back)),
        ("wide, in and out", json!(again)),
        ("wide and moved", json!(shuffled)),
        ("deep setting", deep_props),
        (
            "deep field",
            json!([{ "do": "set_field", "name": "x", "value": deep_value(110) }]),
        ),
        (
            "deep field content",
            json!([{ "do": "set_field", "name": "content", "value": deep_value(110) }]),
        ),
        ("deep edit", deep_value(120)),
    ];
    let tool = Tool::connect(&mut ann, &USUAL).await;
    for (what, edits) in &lists {
        let (status, said) = ann
            .try_api(
                &format!("/entries/{entry}/edits"),
                json!({ "version": version, "edits": edits }),
            )
            .await;
        let said: String = said.to_string().chars().take(130).collect();
        eprintln!("api {what}: {status} {said}");
        assert_ne!(status, 500, "{what}");
        let now = ann.get(&format!("/api/v1/entries/{entry}")).await.json();
        let answer = tool.request("tools/call", json!({ "name": "edit_content", "arguments": { "id": entry, "version": now["version"], "edits": edits } })).await;
        eprintln!("tool {what}: {}", answer.status());
        assert_ne!(answer.status(), 500, "{what}");
    }
    for (what, content) in [
        ("deep page", json!({ "root": [deep_value(110)] })),
        (
            "deep style",
            json!({ "root": [{ "type": "core/paragraph", "props": { "text": "" }, "style": { "a": deep_value(100) } }] }),
        ),
        ("40 levels", {
            let mut page = ten(0);
            page["slots"]["default"][0]["slots"]["default"][0] = ten(1);
            json!({ "root": [page] })
        }),
    ] {
        let (status, _) = ann
            .try_api("/content/page", json!({ "title": "x", "content": content }))
            .await;
        assert_eq!(status, 422, "{what}");
        let (status, _) = ann
            .try_api("/content/page", json!({ "title": "x", "fields": { "a": content } }))
            .await;
        assert_eq!(status, 422, "{what}");
    }
    // It still answers.
    ann.get(&format!("/api/v1/entries/{entry}")).await.assert_ok();
}

/// 1,000 signs, each a word of its own: as costly to compare as one text may be.
fn signs(seed: &mut u64) -> String {
    let sign = |_| {
        *seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ['!', '?', '.', ','][usize::try_from(*seed >> 62).unwrap()]
    };
    (0..999).map(sign).collect()
}

/// Two versions of a large page are compared, and what a tool did to it over ten calls is marked. Someone who may only
/// write can ask for the first, and everyone who opens the page asks for the second. All of it is there, and the texts
/// that there is no more work for are changed as a whole. How much work that is, is counted in the tests of storage.
#[laravel::test]
async fn comparing_many_long_texts_answers(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    let mut seed = 7;
    let root: Vec<Json> = (0..500)
        .map(|number| json!({ "id": id('p', number), "type": "core/paragraph", "props": { "text": signs(&mut seed) } }))
        .collect();
    let entry = ann
        .api("/content/page", json!({ "title": "x", "content": { "root": root } }))
        .await;
    let at = entry["id"].as_str().unwrap().to_owned();
    let tool = Tool::connect(&mut ann, &USUAL).await;
    let mut version = entry["version"].clone();
    for _ in 0..3 {
        let edits: Vec<Json> = (0..500)
            .map(|number| json!({ "do": "replace_text", "block": id('p', number), "text": signs(&mut seed) }))
            .collect();
        tool.call("edit_content", json!({ "id": at, "version": version, "edits": edits }))
            .await;
        version = ann.get(&format!("/api/v1/entries/{at}")).await.json()["version"].clone();
    }
    let (from, to) = (entry["version"].as_str().unwrap(), version.as_str().unwrap());
    let compared = ann
        .get(&format!("/api/v1/entries/{at}/compare?from={from}&to={to}"))
        .await;
    assert_eq!(compared.json()["blocks"].as_array().unwrap().len(), 500);
    let marks = ann.get(&format!("/api/v1/entries/{at}/marks")).await.json();
    assert_eq!(marks["marks"].as_array().unwrap().len(), 500);
    ann.get(&format!("/dashboard/entries/{at}/build")).await.assert_ok();
    let history = ann
        .get(&format!("/dashboard/entries/{at}/history"))
        .await
        .assert_ok()
        .text();
    let change = history.split("change=").nth(1).unwrap().split('#').next().unwrap();
    ann.get(&format!("/dashboard/entries/{at}/history?change={change}"))
        .await
        .assert_ok();
}

/// Whatever its length, an address where nothing is answers like any other.
#[laravel::test]
async fn an_address_can_be_as_long_as_it_likes(app: Application) {
    let mut ann = ann(&app).await;
    let missing = app.get("/nothing").await.assert_not_found().text();
    for long in [
        "a".repeat(300),
        "%C3%B8".repeat(300),
        "a/".repeat(700),
        "a/".repeat(15_000),
        "%2F".repeat(9_000),
        "a".repeat(30_000),
        "/".repeat(30_000),
        "a".repeat(65_000),
    ] {
        for before in [
            "",
            "post/",
            "media/",
            "media/a/",
            "fonts/",
            "site/",
            "oauth/",
            "mcp/",
            ".well-known/",
            "api/v1/",
            "api/",
            "dashboard/",
            "dashboard/list/",
            "dashboard/link/",
            "dashboard/media/",
            "dashboard/entries/a/",
        ] {
            // Slashes at the end are the same address without them, and that can be there.
            if !before.is_empty() && long.starts_with('/') {
                continue;
            }
            let path = format!("/{before}{long}");
            let short: String = path.chars().take(30).collect();
            let answer = app.get(&path).await;
            let status = answer.status().as_u16();
            // The API and the dashboard ask who it is first.
            assert!([303, 401, 404, 405].contains(&status), "{short} {status}");
            if before.is_empty() {
                assert_eq!((status, answer.text()), (404, missing.clone()), "{short}");
            }
            let status = ann.get(&path).await.status().as_u16();
            assert!([404, 405].contains(&status), "{short} {status}");
            let status = app.post(&path).header("sec-fetch-site", "same-origin").await.status();
            assert!(status.is_client_error() || status.is_redirection(), "{short} {status}");
        }
    }

    // One that is there is there, also when no file could have its name.
    let slug = "ø".repeat(200);
    let page = ann.api("/content/page", json!({ "title": "Long", "slug": slug })).await;
    let at = page["id"].as_str().unwrap();
    ann.api(&format!("/entries/{at}/publish"), json!({ "version": page["version"] }))
        .await;
    app.get(format!("/{}", "%C3%B8".repeat(200)))
        .await
        .assert_ok()
        .assert_see("Long");
}

/// Items in items in items: a menu has a few levels, however it's sent.
#[laravel::test]
async fn a_menu_that_is_too_deep_is_refused(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    let deep = |levels: usize| {
        let one =
            |inside: Json, _| json!([{ "address": "https://example.com", "names": { "en": "x" }, "items": inside }]);
        (0..levels).fold(json!([]), one)
    };
    let menu = ann.api("/menus", json!({ "name": "Main", "items": deep(3) })).await;
    let at = format!("/menus/{}/change", menu["id"].as_str().unwrap());
    for levels in [4, 20, 40, 55, 2_000] {
        let new = ann
            .try_api("/menus", json!({ "name": "Deep", "items": deep(levels) }))
            .await;
        let change = json!({ "version": menu["version"], "items": deep(levels) });
        let changed = ann.try_api(&at, change).await;
        for (status, said) in [new, changed] {
            assert!([400, 422].contains(&status), "{levels} {status} {said}");
        }
    }
}
