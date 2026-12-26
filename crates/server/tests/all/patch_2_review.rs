//! A review of 0.2.2: long addresses, rows that are too long to sort, and whether others get answers while a large page is
//! compared.

use std::time::{Duration, Instant};

use componentor_core::ports::Storage;
use componentor_core::{Filter, Kind, Query, Scalar, Target};
use componentor_storage_conformance::{World, apply};
use componentor_store_laravel::LaravelStore;
use futures_util::future::join_all;
use laravel::testing::prelude::*;
use serde_json::{Value as Json, json};

use crate::support::*;

/// Pages can be under each other, so their addresses can be far longer than the name of a file.
#[laravel::test]
async fn a_long_address_is_the_one_that_was_asked_for(app: Application) {
    let mut ann = ann(&app).await;
    let mut parent = Json::Null;
    let mut address = String::new();
    let mut pages = Vec::new();
    for number in 0..4 {
        let slug = format!("{}{number}", "ø".repeat(199));
        address = format!("{address}/{}{number}", "%C3%B8".repeat(199));
        let new = json!({ "title": format!("Level {number}"), "slug": slug, "parent": parent });
        let page = ann.api("/content/page", new).await;
        // Nobody is told of a draft, whatever its address.
        app.get(&address).await.assert_not_found().assert_see("Nothing here");
        ann.act(&page, "publish").await;
        parent = page["id"].clone();
        pages.push(address.clone());
        app.get(&address)
            .await
            .assert_ok()
            .assert_see(&format!("<title>Level {number}"));
    }
    for page in &pages {
        let shown = app.get(page).await;
        let tag = shown.header("etag").unwrap().to_owned();
        assert!(shown.text().contains(&page.replace('/', "&#x2f;")) || shown.text().contains(page.as_str()));
        assert_eq!(app.get(page).header("if-none-match", &tag).await.status().as_u16(), 304);
        app.get(format!("{page}?a=1&b=%FF")).await.assert_ok();
        // Another way to write it leads to the one address.
        for other in [page.replace("%C3%B8", "%c3%b8"), page.replacen("%C3%B8", "%c3%B8", 1)] {
            let moved = app.get(&other).await;
            let short = (&other[..12], other.len(), page.len());
            assert_eq!(
                (moved.status().as_u16(), moved.header("location")),
                (301, Some(page.as_str())),
                "{short:?}"
            );
        }
        // What is nearly the same isn't there: other ends, and what the end is replaced by.
        for other in [
            page[..page.len() - 1].to_owned(),
            format!("{page}0"),
            format!("{}%FF", &page[..page.len() - 3]),
            format!("{page}%FF"),
            format!("{page}%2F"),
            format!("{page}%00"),
        ] {
            app.get(&other).await.assert_not_found().assert_see("Nothing here");
        }
        assert!(
            !app.post(page)
                .header("sec-fetch-site", "same-origin")
                .await
                .status()
                .is_success()
        );
    }
}

/// `/about/` leads to `/about`, however long that is.
#[laravel::test]
async fn a_slash_at_the_end_of_a_long_address_leads_to_the_one_without(app: Application) {
    let mut ann = ann(&app).await;
    for slug in ["short".to_owned(), "a".repeat(200), "ø".repeat(200)] {
        let page = ann.api("/content/page", json!({ "title": "One", "slug": slug })).await;
        ann.act(&page, "publish").await;
        let address = format!("/{}", slug.replace('ø', "%C3%B8"));
        let moved = app.get(format!("{address}/")).await;
        let found = (moved.status().as_u16(), moved.header("location"));
        assert_eq!(found, (301, Some(address.as_str())), "{} bytes", address.len());
    }
}

/// A long address opens nothing that its short form keeps closed, and nothing in it makes an error of the server.
#[laravel::test]
async fn a_long_address_opens_nothing(app: Application) {
    let mut ann = ann(&app).await;
    let entry = ann.write("page", "Hidden", "hidden words").await;
    let id = entry["id"].as_str().unwrap();
    let long = "a".repeat(400);
    let mut paths = Vec::new();
    for before in [
        "",
        "/dashboard",
        "/dashboard/entries",
        "/api/v1",
        "/api/v1/entries",
        "/media",
        "/mcp",
        "/oauth",
    ] {
        for up in ["../", "%2e%2e/", "..%2F", "./", "/", "%2F"] {
            paths.push(format!("{before}/{long}/{up}{}", up.repeat(3)));
            paths.push(format!("{before}/{long}/{up}dashboard/entries/{id}"));
            paths.push(format!("{before}/{long}/{}api/v1/entries/{id}", up.repeat(200)));
        }
        for sign in ["%00", "%", "%F", "%FF", "%ff%fe", "%C3", "%5C", ";", ":", "%0D%0A"] {
            paths.push(format!("{before}/{sign}"));
            paths.push(format!("{before}/a{sign}b"));
            paths.push(format!("{before}/{long}{sign}"));
            for short in 1..4 {
                paths.push(format!("{before}/{long}{sign}{}", &"abc"[..short]));
            }
        }
        paths.push(format!("{before}/start.css/{long}"));
        paths.push(format!("{before}/{long}/start.css"));
    }
    for path in paths {
        if path.parse::<http::Uri>().is_err() {
            continue;
        }
        for signed_in in [false, true] {
            let answer = if signed_in {
                ann.get(&path).await
            } else {
                app.get(&path).await
            };
            let (status, short) = (answer.status().as_u16(), path.chars().take(60).collect::<String>());
            assert!(status < 500, "{short}: {status}");
            assert!(!answer.text().contains("hidden words"), "{short}");
        }
    }
}

/// While a page is as much work as it can be, somebody else opens the site. It measures, so it runs by itself.
#[laravel::test]
#[ignore = "it measures"]
async fn others_get_answers_meanwhile(app: Application) {
    let mut ann = ann(&app).await;
    let mut seed = 7_u64;
    let mut signs = || -> String {
        let sign = |_| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ['!', '?', '.', ','][usize::try_from(seed >> 62).unwrap()]
        };
        (0..999).map(sign).collect()
    };
    let mut page = || json!({ "root": (0..500).map(|_| json!({ "type": "core/paragraph", "props": { "text": signs() } })).collect::<Json>() });
    let entry = ann
        .api("/content/page", json!({ "title": "x", "content": page() }))
        .await;
    let id = entry["id"].as_str().unwrap().to_owned();
    let ids: Vec<Json> = entry["content"]["root"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["id"].clone())
        .collect();
    let edits: Vec<Json> = ids
        .iter()
        .zip(page()["root"].as_array().unwrap())
        .map(|(id, new)| json!({ "do": "replace_text", "block": id, "text": new["props"]["text"] }))
        .collect();
    let now = ann
        .api(
            &format!("/entries/{id}/edits"),
            json!({ "version": entry["version"], "edits": edits }),
        )
        .await;
    let (from, to) = (
        entry["version"].as_str().unwrap(),
        now["entry"]["version"].as_str().unwrap(),
    );
    let path = format!("/api/v1/entries/{id}/compare?from={from}&to={to}");
    let cookie = ann.cookie.clone().unwrap();
    // A test has one connection to the database, so more at once would wait for that.
    for at_once in [0, 1, 1] {
        let start = Instant::now();
        let compare = join_all((0..at_once).map(|_| async {
            app.get(&path)
                .header("cookie", &cookie)
                .with_ip(ann.ip)
                .await
                .assert_ok();
            start.elapsed()
        }));
        let visits = async {
            let mut longest = Duration::ZERO;
            for _ in 0..20 {
                let asked = Instant::now();
                app.get("/").await.assert_ok();
                longest = longest.max(asked.elapsed());
            }
            longest
        };
        let (compared, longest) = tokio::join!(compare, visits);
        eprintln!(
            "{at_once} at once: compared after {:?}; a visitor waited at most {longest:?}",
            compared.iter().max()
        );
    }
}

/// Lists of long rows while others delete, change and add such rows, and in a transaction.
#[laravel::test]
async fn long_rows_are_read_in_order_while_others_write(_app: Application) {
    let storage = LaravelStore::new();
    let world = World::default();
    let changes = world.changes(|builder| {
        for index in 0..30_i64 {
            let mut post = world.post("Long", &format!("post-{index}"));
            post.menu_order = index % 7;
            post.fields = json!({ "note": "long ".repeat(60_000) }).as_object().cloned().unwrap();
            builder.insert(post.to_record())?;
        }
        Ok(())
    });
    apply(&storage, &changes).await;
    let query = Query::new(Kind::Post).order_by("menu_order", true).limit(8);
    let all = storage.query(&Query::new(Kind::Post)).await.unwrap().records;
    let write = async {
        for (index, record) in all.iter().enumerate() {
            let changes = world.changes(|builder| {
                match index % 3 {
                    0 => builder.delete(record)?,
                    1 => builder.update(record, record.clone().with("menu_order", Scalar::Int(90)))?,
                    _ => builder.insert(world.post("Short", &format!("new-{index}")).to_record())?,
                };
                Ok(())
            });
            apply(&storage, &changes).await;
        }
    };
    let read = async {
        for _ in 0..25 {
            let page = storage.query(&query).await.unwrap();
            assert_eq!((page.records.len(), page.next.is_some()), (8, true));
        }
    };
    tokio::time::timeout(Duration::from_secs(120), async { tokio::join!(write, read) })
        .await
        .unwrap();

    // Page after page, forwards and back, everything comes once and in order.
    for descending in [false, true] {
        let mut query = Query::new(Kind::Post)
            .filter(Filter::IsNotNull(Target::Column("slug".into())))
            .order_by("menu_order", descending)
            .limit(3);
        let mut found = Vec::new();
        loop {
            let page = storage.query(&query).await.unwrap();
            let rows = storage.rows(&query, &["menu_order", "fields"]).await.unwrap();
            assert_eq!(
                rows.iter().map(|row| row.id).collect::<Vec<_>>(),
                page.records.iter().map(|one| one.id).collect::<Vec<_>>()
            );
            found.extend(page.records.iter().map(|one| (one.get("menu_order").cloned(), one.id)));
            let Some(next) = page.next else { break };
            query = query.after(next);
        }
        let number = |of: &Option<Scalar>| {
            if let Some(Scalar::Int(number)) = of {
                *number
            } else {
                panic!("{of:?}")
            }
        };
        let mut sorted = found.clone();
        sorted.sort_by_key(|(order, id)| (number(order), *id));
        if descending {
            sorted.reverse();
        }
        assert!(found == sorted && found.len() == 30, "{}", found.len());
    }

    // Inside a transaction, where an error can end more than one statement.
    laravel::db::transaction(async |_| {
        let page = LaravelStore::new().query(&query).await.unwrap();
        assert_eq!(page.records.len(), 8);
        Ok(())
    })
    .await
    .unwrap();
}
