//! A page with as many elements inside each other as there may be can do all that a flat one can.

use laravel::testing::prelude::*;
use serde_json::{Value as Json, json};

use crate::backup::{Site, is_another_database};
use crate::backup_keeps::succeeds;
use crate::support::*;

/// Ten lists inside each other: 20 elements, and 61 levels of JSON.
fn deep(text: &str) -> Json {
    let lists = (0..10).fold(json!([]), |inside, _| {
        json!([{ "type": "core/list", "slots": { "default": [
            { "type": "core/list-item", "props": { "text": text }, "slots": { "default": inside } }
        ] } }])
    });
    json!({ "root": lists })
}

/// The elements without their ids, which the site gives.
fn told(content: &Json) -> String {
    content.to_string().matches("\"text\":\"").count().to_string()
        + if content.to_string().contains("Second") {
            " Second"
        } else {
            " First"
        }
}

async fn content(ann: &mut Browser<'_>, at: &str) -> String {
    told(&ann.get(&format!("/api/v1{at}")).await.json()["content"])
}

#[laravel::test]
async fn a_deep_page_is_saved_published_listed_found_and_restored(app: Application) {
    let mut ann = ann(&app).await;
    let new = json!({ "title": "Deep", "slug": "deep", "content": deep("First") });
    let page = ann.api("/content/page", new).await;
    let at = format!("/entries/{}", page["id"].as_str().unwrap());
    let page = ann.act(&page, "publish").await;
    app.get("/deep").await.assert_ok().assert_see("First");
    let block = page["content"]["root"][0]["id"].clone();
    let mut inner = deep("Second")["root"][0].clone();
    let edits = json!([{ "do": "remove", "block": block }, { "do": "insert", "at": { "end_of": null }, "block": inner.take() }]);
    ann.api(
        &format!("{at}/edits"),
        json!({ "version": page["version"], "edits": edits }),
    )
    .await;
    assert_eq!(content(&mut ann, &at).await, "10 Second");
    for path in [
        "/api/v1/content/page?search=deep".to_owned(),
        "/dashboard/content/page?search=deep".to_owned(),
        format!("/dashboard{at}/build"),
        format!("/dashboard{at}/history"),
    ] {
        ann.get(&path).await.assert_ok().assert_see("Deep");
    }
    let now = ann.get(&format!("/api/v1{at}")).await.json();
    ann.act(&now, "publish").await;
    app.get("/deep").await.assert_ok().assert_see("Second");
    let history = ann.get(&format!("/api/v1{at}/history")).await.json();
    let changes = history["changes"].as_array().unwrap();
    let edited = changes.iter().find(|change| change["version"] == now["version"]);
    let edited = edited.unwrap_or_else(|| panic!("{history}"));
    ann.api(&format!("{at}/undo"), json!({ "change": edited["change"] }))
        .await;
    assert_eq!(content(&mut ann, &at).await, "10 First");
}

/// The other databases are copied with their own tools.
#[tokio::test]
async fn a_deep_page_is_in_a_backup() {
    if is_another_database() {
        return;
    }
    let site = Site::new();
    site.run("migrate").await.assert_successful();
    let app = site.start();
    let mut someone = ann(&app).await;
    let new = json!({ "title": "Deep", "slug": "deep", "content": deep("First") });
    let page = someone.api("/content/page", new).await;
    someone.act(&page, "publish").await;
    drop(someone);
    drop(app);
    site.closed().await;
    let file = site.folder.join("deep.tar");
    succeeds(&site, &["backup", file.to_str().unwrap()]).await;
    let other = Site::new();
    succeeds(&other, &["restore", file.to_str().unwrap()]).await;
    let app = other.start();
    app.get("/deep").await.assert_ok().assert_see("First");
}
