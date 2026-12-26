//! A page with a lot of text can do all that a short one can. MySQL sorts whole rows in a memory that such a page
//! doesn't fit in.

use laravel::testing::prelude::*;
use serde_json::{Value as Json, json};

use crate::support::*;

/// 600 KB: more than twice what MySQL sorts in.
fn long(text: &str) -> Json {
    let paragraph = json!({ "type": "core/paragraph", "props": { "text": format!("{text} ").repeat(2_000) } });
    json!({ "root": vec![paragraph; 30] })
}

#[laravel::test]
async fn a_long_page_is_written_published_and_found(app: Application) {
    let mut ann = ann(&app).await;
    let mut failed = Vec::new();
    let mut entries = Vec::new();
    for title in ["One", "Two"] {
        let new = json!({ "title": title, "slug": title.to_lowercase(), "content": long("something") });
        entries.push(ann.api("/content/page", new).await);
    }
    let id = entries[0]["id"].as_str().unwrap().to_owned();
    let at = format!("/entries/{id}");
    for (what, edit) in [("publish", false), ("publish again", true), ("save", true)] {
        let mut now = ann.get(&format!("/api/v1{at}")).await.json();
        if edit {
            let edits = json!([{ "do": "insert", "at": { "end_of": null }, "block": long("different")["root"][0] }]);
            let (status, said) = ann
                .try_api(
                    &format!("{at}/edits"),
                    json!({ "version": now["version"], "edits": edits }),
                )
                .await;
            if status != 200 {
                failed.push(format!("edit before {what}: {status} {said}"));
            }
            now = ann.get(&format!("/api/v1{at}")).await.json();
        }
        if what != "save" {
            let (status, _) = ann
                .try_api(&format!("{at}/publish"), json!({ "version": now["version"] }))
                .await;
            if status != 200 {
                failed.push(format!("{what}: {status}"));
            }
        }
    }
    for path in [
        "/api/v1/content/page".to_owned(),
        "/api/v1/content/page?search=something".to_owned(),
        format!("/api/v1{at}/history"),
        format!("/api/v1{at}/marks"),
        "/dashboard".to_owned(),
        "/dashboard/content/page".to_owned(),
        "/dashboard/content/page?search=something".to_owned(),
        "/dashboard/log".to_owned(),
        format!("/dashboard{at}"),
        format!("/dashboard{at}/history"),
        "/".to_owned(),
        "/one".to_owned(),
    ] {
        let status = ann.get(&path).await.status().as_u16();
        if status != 200 {
            failed.push(format!("{path}: {status}"));
        }
    }
    let changes = ann.get(&format!("/api/v1{at}/history")).await.json();
    if let Some(change) = changes["changes"][0]["id"].as_str() {
        let (status, said) = ann.try_api(&format!("{at}/undo"), json!({ "change": change })).await;
        if status != 200 {
            failed.push(format!("undo: {status} {said}"));
        }
    }
    for action in ["unpublish", "trash", "restore"] {
        let (status, _) = ann.try_api(&format!("{at}/{action}"), json!({})).await;
        if status != 200 {
            failed.push(format!("{action}: {status}"));
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}
