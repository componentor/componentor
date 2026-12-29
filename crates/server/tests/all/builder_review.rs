//! What a review of steps 1 to 3 of the website builder found, at a whole server. A test that fails here is a finding.

use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use laravel::db;
use laravel::testing::prelude::*;
use serde_json::{Value as Json, json};

use crate::support::*;

/// An author sends 30 small edits: copy an element, and move the copy to the innermost place in it, again and again.
/// It must be refused. Today the stack is full, and that ends the server for everyone.
#[laravel::test]
async fn an_author_can_not_end_the_server_with_a_few_edits(app: Application) {
    const CHILD: &str = "COMPONENTOR_REVIEW_DEEP";
    if std::env::var_os(CHILD).is_none() {
        let test = "builder_review::an_author_can_not_end_the_server_with_a_few_edits";
        let mut command = Command::new(std::env::current_exe().unwrap());
        command.args([test, "--exact", "--nocapture"]).env(CHILD, "1");
        let child = run_program(&mut command).await;
        let said = String::from_utf8_lossy(&child.stderr);
        assert!(
            child.status.success(),
            "{}: {}",
            child.status,
            &said[said.len().saturating_sub(400)..]
        );
        return;
    }
    let mut ann = ann(&app).await;
    let mut ben = invited(&mut ann, ("Ben", "ben@example.com"), "author").await;
    let root = json!([{ "id": "aaaaaaaaaa", "type": "core/container" }]);
    let entry = ben
        .api("/content/post", json!({ "title": "x", "content": { "root": root } }))
        .await;
    let mut version = entry["version"].clone();
    let at = format!("/entries/{}/edits", entry["id"].as_str().unwrap());
    // What the ids of the innermost are, by asking the core as a program in a browser does.
    let mut page = componentor_core::page::Page::from_json(
        &json!({ "format": 1, "root": [{ "id": "aaaaaaaaaa", "type": "core/container", "version": 1, "props": {} }] }),
        &componentor_core::page::Elements::built_in(),
    )
    .unwrap();
    let mut last = "aaaaaaaaaa".to_owned();
    let mut edits = Vec::new();
    // Four rounds are a page that may be, and give the rule for the ids. The rest follow from the same rule.
    for round in 0..15 {
        let copy = format!("b{round:09}");
        let two = [
            json!({ "do": "duplicate", "block": "aaaaaaaaaa", "as": copy }),
            json!({ "do": "move", "block": copy, "at": { "end_of": last } }),
        ];
        last = innermost(&copy, &last, round == 0);
        edits.extend(two);
        if round == 3 {
            let read = edits.iter();
            let read: Vec<_> = read
                .map(|edit: &Json| {
                    componentor_core::page::Edit::from_json(edit.as_object().unwrap())
                        .unwrap()
                        .unwrap()
                })
                .collect();
            page = page.edited(&read, &componentor_platform_dice()).unwrap().page;
            assert_eq!(page.elements().last().unwrap().id().as_str(), last);
        }
    }
    let body = json!({ "version": version.take(), "edits": edits });
    eprintln!("{} bytes", body.to_string().len());
    let (status, _) = ben.try_api(&at, body).await;
    assert_eq!(status, 422);
}

/// The id of the copy of `inside`, when the copy of what is around it is `first`: FNV-1a of both, in letters.
fn innermost(first: &str, inside: &str, is_first: bool) -> String {
    if is_first {
        return first.to_owned();
    }
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in first.bytes().chain(inside.bytes()) {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    let letters = b"abcdefghijklmnopqrstuvwxyz0123456789";
    (0..10)
        .map(|index| {
            let choices = if index == 0 { 26 } else { 36 };
            let letter = letters[usize::try_from(hash % choices).unwrap()];
            hash /= choices;
            char::from(letter)
        })
        .collect()
}

struct NoDice;

impl componentor_core::ports::Rng for NoDice {
    fn fill_bytes(&self, buffer: &mut [u8]) -> componentor_core::Result<()> {
        buffer.fill(7);
        Ok(())
    }
}

fn componentor_platform_dice() -> NoDice {
    NoDice
}

/// A page takes as many questions to the database with 1,900 elements as with one.
#[laravel::test]
async fn a_large_page_asks_the_database_no_more(app: Application) {
    let mut ann = ann(&app).await;
    let element = |number: usize| match number % 3 {
        0 => {
            json!({ "type": "core/container", "style": { "base": { "paddingBlockStart": format!("{}px", number % 200) } } })
        }
        1 => json!({ "type": "core/video", "props": { "video": "https://vimeo.com/76979871", "title": "x" } }),
        _ => json!({ "type": "core/button", "props": { "text": "x", "link": "/large" } }),
    };
    for (title, count) in [("Small", 1), ("Large", 1_900)] {
        let root: Vec<Json> = (0..count).map(element).collect();
        let entry = json!({ "title": title, "content": { "root": root } });
        let entry = ann.api("/content/page", entry).await;
        ann.act(&entry, "publish").await;
    }
    let asked = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&asked);
    app.scope(async || {
        db::listen(move |_| {
            counter.fetch_add(1, Ordering::Relaxed);
        });
    })
    .await;
    let mut counts = Vec::new();
    for path in ["/small", "/large"] {
        asked.store(0, Ordering::Relaxed);
        let page = app.get(path).await;
        page.assert_ok();
        counts.push(asked.load(Ordering::Relaxed));
        if let Ok(folder) = std::env::var("COMPONENTOR_REVIEW_PAGES") {
            std::fs::write(format!("{folder}{path}.html"), page.text()).unwrap();
        }
    }
    eprintln!("questions: {counts:?}");
    assert!(counts[0] > 0 && counts[0] == counts[1], "{counts:?}");
}

/// A draft that nobody else may see is kept by no browser and no cache on the way.
#[laravel::test]
async fn a_preview_is_not_kept(app: Application) {
    let mut ann = ann(&app).await;
    let entry = ann.write("page", "Secret", "Not yet").await;
    let preview = format!("/dashboard/entries/{}/preview", entry["id"].as_str().unwrap());
    let page = ann.get(&preview).await;
    page.assert_ok();
    for name in [
        "cache-control",
        "x-content-type-options",
        "referrer-policy",
        "vary",
        "content-security-policy",
    ] {
        eprintln!("{name}: {:?}", page.header(name));
    }
    let cache = page.header("cache-control").unwrap_or_default();
    assert!(cache.contains("no-store") || cache.contains("private"), "{cache:?}");
}
