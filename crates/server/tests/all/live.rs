//! The live connection: whoever has a page open hears what others do, once, and only what they may know (record
//! 0006, decision 10).

use std::sync::{Arc, Mutex};

use app::api::ServerHost;
use app::live::{AT_ONCE, Listener, MOST_AT_ONCE, Next, NotNow, Watch, Why};
use componentor_accounts::http::with_session;
use componentor_accounts::testing::copies::with_two_copies;
use componentor_core::ports::Seq;
use laravel::cookie::EncryptCookies;
use laravel::foundation::ApplicationBuilder;
use laravel::http::middleware::PreventRequestForgery;
use laravel::prelude::*;
use laravel::session::StartSession;
use laravel::testing::prelude::*;
use serde_json::{Value as Json, json};

use super::media::keep_files_apart;
use super::photos::photo;
use super::support::*;
use super::tool;
use super::tool::{Tool, allow, exchange, shelf};

/// The listeners that the last requests opened. A test hears what they say one by one, which it can't do with an
/// answer that never ends.
type Opened = Arc<Mutex<Vec<Result<Listener, NotNow>>>>;

#[derive(Debug)]
#[laravel::query]
struct After {
    after: Option<i64>,
}

/// The app, with an address that opens a listener as the live connection does.
fn configure(opened: Opened) -> ApplicationBuilder {
    app::configure().with_routing(move |routing, _| {
        routing.web(move |route: &mut Router| {
            // The whole of `web` has a session already, and two of them read the cookie twice.
            let route = route
                .without_middleware::<StartSession>()
                .without_middleware::<EncryptCookies>()
                .without_middleware::<PreventRequestForgery>();
            route.middleware(with_session()).group(move |route| {
                route.get(
                    "/test/listen",
                    move |session: Session, watch: Inject<Watch>, host: Inject<ServerHost>, request: Request| {
                        let opened = opened.clone();
                        async move {
                            let after = request.query::<After>().await?.after.map(Seq);
                            let listener = Listener::open(watch.into(), host, &session, after).await?;
                            opened.lock().unwrap().push(listener);
                            Ok::<_, laravel::Error>("")
                        }
                    },
                );
            });
        });
    })
}

/// Someone who has a page open.
struct Page<'a> {
    app: &'a Application,
    listener: Listener,
}

impl<'a> Page<'a> {
    async fn try_open(browser: &mut Browser<'a>, opened: &Opened, after: Option<i64>) -> Result<Self, NotNow> {
        let after = after.map(|after| format!("?after={after}")).unwrap_or_default();
        browser.get(&format!("/test/listen{after}")).await.assert_ok();
        let listener = opened.lock().unwrap().pop().unwrap()?;
        Ok(Page {
            app: browser.app,
            listener,
        })
    }

    async fn open(browser: &mut Browser<'a>, opened: &Opened, after: Option<i64>) -> Self {
        Self::try_open(browser, opened, after).await.unwrap()
    }

    async fn next(&mut self) -> Next {
        let listener = &mut self.listener;
        self.app.scope(async || listener.next().await).await.unwrap()
    }

    /// The next piece of news, with its position.
    async fn news(&mut self) -> (i64, Json) {
        match self.next().await {
            Next::News(Seq(at), json) => (at, json),
            other => panic!("it isn't news: {other:?}"),
        }
    }

    /// Everything until it waits for more.
    async fn here(&mut self) -> (i64, Vec<Json>) {
        let mut heard = Vec::new();
        loop {
            match self.next().await {
                Next::News(_, json) => heard.push(json),
                Next::Here(Seq(at)) => return (at, heard),
                other => panic!("it isn't news: {other:?}"),
            }
        }
    }
}

fn say(entry: &Json, text: &str) -> Json {
    let block = &entry["content"]["root"][0]["id"];
    json!({ "version": entry["version"], "edits": [{ "do": "replace_text", "block": block, "text": text }] })
}

fn of(news: &Json) -> (&str, &str, &str) {
    let by = &news["by"];
    (
        news["action"].as_str().unwrap_or("-"),
        by["name"].as_str().unwrap_or("-"),
        by["tool"].as_str().unwrap_or("-"),
    )
}

fn path(entry: &Json, what: &str) -> String {
    format!("/entries/{}{what}", entry["id"].as_str().unwrap())
}

/// Run a test with two copies of the server, and what opens on them.
async fn with_copies(test: impl AsyncFnOnce(&Application, &Application, &Opened)) {
    let opened = Opened::default();
    let copy = || configure(opened.clone());
    with_two_copies(copy, env!("CARGO_MANIFEST_DIR"), async |one, two| {
        test(one, two, &opened).await
    })
    .await
    .unwrap();
}

/// A newer version runs beside this one, or did until somebody went back. What only that one knows is in the log too.
#[tokio::test(flavor = "multi_thread")]
async fn what_only_a_newer_version_knows_is_passed_over() {
    with_copies(async |one, _, opened| {
        let mut ann = ann(one).await;
        let entry = ann.write("page", "Opening hours", "We close at 16.").await;
        let mut page = Page::open(&mut ann, opened, None).await;
        let (start, _) = page.here().await;
        let first = ann.api(&path(&entry, "/edits"), say(&entry, "We close at 15.")).await;
        one.scope(async || {
            let of_first = laravel::db::table("changes").filter(laravel::db::col("seq").gt(start));
            of_first.update(laravel::db::values! { entity_kind: "stamp" }).await
        })
        .await
        .unwrap();
        ann.api(&path(&entry, "/edits"), say(&first["entry"], "We close at 14."))
            .await;
        // Only the second one, whoever reads it: this page, and one that comes back.
        assert_eq!(page.news().await.1["action"], "edit");
        let (_, heard) = Page::open(&mut ann, opened, Some(start)).await.here().await;
        assert_eq!(heard.len(), 1);
        ann.get(&format!("/dashboard/entries/{}/history", entry["id"].as_str().unwrap()))
            .await
            .assert_ok();
    })
    .await;
}

/// What a person and a tool do arrives, with who did it, on this copy of the server and on the other.
#[tokio::test(flavor = "multi_thread")]
async fn whoever_has_a_page_open_hears_what_others_do() {
    with_copies(async |one, two, opened| {
        let mut ann = ann(one).await;
        let mut bo = invited(&mut ann, BO, "editor").await;
        let mut far = bo.another();
        far.app = two;
        far.sign_in().await;
        let entry = ann.write("page", "Opening hours", "We close at 16.").await;

        let mut near = Page::open(&mut bo, opened, None).await;
        let mut far = Page::open(&mut far, opened, None).await;
        let (start, before) = near.here().await;
        assert_eq!(before, [] as [Json; 0], "it begins now");
        far.here().await;

        let edited = ann.api(&path(&entry, "/edits"), say(&entry, "We close at 15.")).await;
        shelf(one);
        let code = allow(&mut ann, &[], &tool::EVERYTHING).await;
        let (_, tokens) = exchange(one, &code, &[]).await;
        let claude = Tool::with(one, &tokens);
        let edits = say(&edited["entry"], "We close at 14.")["edits"].clone();
        let version = edited["entry"]["version"].clone();
        claude
            .call(
                "edit_content",
                json!({ "id": entry["id"], "version": version, "edits": edits }),
            )
            .await;
        let marks = ann.get(&format!("/api/v1{}", path(&entry, "/marks"))).await.json();
        let keep = json!({ "version": marks["version"], "places": null });
        ann.api(&path(&entry, "/marks/keep"), keep).await;

        let expected = [
            ("edit", "Ann Berg", "dashboard"),
            ("edit", "Ann Berg", "Claude"),
            ("keep", "Ann Berg", "dashboard"),
        ];
        for page in [&mut near, &mut far] {
            let mut last = start;
            for expected in expected {
                let (at, news) = page.news().await;
                assert!(at > last);
                last = at;
                assert_eq!(of(&news), expected);
                assert_eq!((&news["entry"], &news["type"]), (&entry["id"], &json!("page")));
                let text = news.to_string();
                assert!(!text.contains("close") && !text.contains("Opening"), "{text}");
            }
        }

        // The connection was lost after the first of them. Nothing is missed, and nothing comes twice.
        let mut again = Page::open(&mut bo, opened, Some(start)).await;
        let (first, _) = again.news().await;
        let mut again = Page::open(&mut bo, opened, Some(first)).await;
        let (end, missed) = again.here().await;
        assert_eq!(missed.iter().map(of).collect::<Vec<_>>(), expected[1..]);
        let mut again = Page::open(&mut bo, opened, Some(end)).await;
        assert_eq!(again.here().await, (end, vec![]));

        // Positions from another database, such as before a backup came back.
        let mut odd = Page::open(&mut bo, opened, Some(end + 1_000)).await;
        assert_eq!(odd.next().await, Next::Again(Seq(end)));
        assert_eq!(odd.here().await, (end, vec![]));
    })
    .await;
}

/// The library is news for those who may see it, in its place among everything else.
#[tokio::test(flavor = "multi_thread")]
async fn whoever_may_see_pictures_hears_about_them() {
    with_copies(async |one, two, opened| {
        one.scope(async || keep_files_apart()).await;
        let mut ann = ann(one).await;
        let mut bo = invited(&mut ann, BO, "contributor").await;
        let mut kim = invited(&mut ann, ("Kim Example", "kim@example.com"), "subscriber").await;
        let mut far = ann.another();
        far.app = two;
        far.sign_in().await;
        let live = ann.write("post", "Shoes", "text").await;
        let mut page = Page::open(&mut bo, opened, None).await;
        let mut nothing = Page::open(&mut kim, opened, None).await;
        let (start, _) = page.here().await;
        nothing.here().await;

        let bread = ann.upload("bread.png", photo(320, 200, 1)).await;
        ann.act(&live, "publish").await;
        far.api(&format!("/media/{}/trash", bread["id"].as_str().unwrap()), json!({}))
            .await;
        for (what, id, did) in [
            ("picture", &bread["id"], "upload"),
            ("entry", &live["id"], "-"),
            ("picture", &bread["id"], "trash"),
        ] {
            let (at, news) = page.news().await;
            assert!(at > start);
            assert_eq!((&news[what], of(&news).0), (id, did), "{news}");
            assert!(!news.to_string().contains("bread.png"), "{news}");
        }
        let (_, news) = nothing.news().await;
        assert_eq!(news["entry"], live["id"], "pictures aren't theirs to know about");
    })
    .await;
}

/// A page that is open looks as the site does, so whoever writes hears when that has changed.
#[tokio::test(flavor = "multi_thread")]
async fn whoever_writes_hears_that_the_design_has_changed() {
    with_copies(async |one, _, opened| {
        let mut ann = ann(one).await;
        let mut bo = invited(&mut ann, BO, "contributor").await;
        let mut kim = invited(&mut ann, ("Kim Example", "kim@example.com"), "subscriber").await;
        let live = ann.write("post", "Shoes", "text").await;
        let mut page = Page::open(&mut bo, opened, None).await;
        let mut nothing = Page::open(&mut kim, opened, None).await;
        page.here().await;
        nothing.here().await;

        let change = json!({ "version": 0, "change": { "radius": { "m": "0" } } });
        ann.api("/design", change).await;
        ann.act(&live, "publish").await;
        let (_, news) = page.news().await;
        assert_eq!(
            (&news["design"], &news["by"]["kind"]),
            (&json!(1), &json!("user")),
            "{news}"
        );
        assert!(news.get("entry").is_none(), "{news}");
        let (_, news) = nothing.news().await;
        assert_eq!(news["entry"], live["id"], "the design is only for those who write");
    })
    .await;
}

/// Nobody hears about a draft they may not read, or anything after they have left or got another role.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_hears_more_than_they_may_know() {
    with_copies(async |one, two, opened| {
        let mut ann = ann(one).await;
        let mut bo = invited(&mut ann, BO, "author").await;
        let mut page = Page::open(&mut bo, opened, None).await;
        page.here().await;

        let secret = ann.write("post", "Secret", "Nobody knows").await;
        let own = bo.write("post", "Mine", "text").await;
        let (_, news) = page.news().await;
        assert_eq!(news["entry"], own["id"], "the other one isn't theirs to know");
        let live = ann.act(&secret, "publish").await;
        let (_, news) = page.news().await;
        assert_eq!((&news["entry"], of(&news)), (&secret["id"], ("-", "-", "-")));
        assert_eq!(news["version"], live["version"]);

        // Ann gives Bo another role. The stream ends before it says anything else, and the next one has the new rights.
        // It brings no new token, so nothing is lost when that answer never arrives.
        let before = bo.cookie.clone();
        let bos = id_of(one, BO.1).await;
        ann.post(&format!("/dashboard/users/{bos}/role"), &[("role", "editor")])
            .await;
        assert_eq!(page.next().await, Next::End(Why::Rights));
        let draft = ann.write("post", "Another secret", "text").await;
        let mut page = Page::open(&mut bo, opened, None).await;
        page.here().await;
        bo.cookie = before;
        ann.api(&path(&draft, "/edits"), say(&draft, "changed")).await;
        let (_, news) = page.news().await;
        assert_eq!(news["entry"], draft["id"]);

        // Bo signs out in this browser on the other copy of the server, while the page is still open.
        let mut same_browser = bo.another();
        same_browser.cookie = bo.cookie.clone();
        same_browser.app = two;
        same_browser.post("/dashboard/sign-out", &[]).await;
        ann.api(&path(&draft, "/edits"), say(&draft, "changed again")).await;
        assert_eq!(page.next().await, Next::End(Why::SignedOut));
        assert!(matches!(
            Page::try_open(&mut bo, opened, None).await,
            Err(NotNow::SignedOut)
        ));

        // Taken off the site.
        bo.sign_in().await;
        let mut page = Page::open(&mut bo, opened, None).await;
        page.here().await;
        ann.post(&format!("/dashboard/users/{bos}/remove"), &[]).await;
        assert_eq!(page.next().await, Next::End(Why::SignedOut));
    })
    .await;
}

/// Many pages at once, and too much to go through.
#[tokio::test(flavor = "multi_thread")]
async fn many_streams_and_many_changes() {
    with_copies(async |one, _, opened| {
        let mut ann = ann(one).await;
        let mut bo = invited(&mut ann, BO, "editor").await;
        let mut pages = Vec::new();
        for _ in 0..MOST_AT_ONCE {
            let mut page = Page::open(&mut bo, opened, None).await;
            page.here().await;
            pages.push(page);
        }
        assert!(matches!(
            Page::try_open(&mut bo, opened, None).await,
            Err(NotNow::TooMany)
        ));
        // Someone else still can, and so can Bo when one is closed.
        Page::open(&mut ann, opened, None).await;
        let start = pages.pop().unwrap().listener;
        drop(start);
        pages.push(Page::open(&mut bo, opened, None).await);

        let entry = ann.write("post", "For all", "text").await;
        for page in &mut pages {
            let news = loop {
                match page.next().await {
                    Next::News(_, news) => break news,
                    Next::Here(_) => {}
                    other => panic!("{other:?}"),
                }
            };
            assert_eq!(news["entry"], entry["id"]);
        }

        // Whoever comes back after hundreds of changes reads the page again instead.
        let mut now = entry.clone();
        let mut number = 0;
        while one.scope(async || count("changes").await).await <= u64::from(AT_ONCE) + 1 {
            number += 1;
            // Each writes the entry, its working copy and more.
            now = ann.act(&now, "publish").await;
            now = ann
                .api(&path(&now, "/edits"), say(&now, &format!("text {number}")))
                .await["entry"]
                .clone();
        }
        drop(pages);
        let mut page = Page::open(&mut bo, opened, Some(1)).await;
        let Next::Again(at) = page.next().await else {
            panic!("that is too much");
        };
        assert_eq!(page.next().await, Next::Here(at));
    })
    .await;
}

/// Only our own pages, and only for whoever is signed in.
#[laravel::test]
async fn the_live_connection_is_for_our_own_pages(app: Application) {
    let mut nobody = Browser::new(&app).await;
    let answer = nobody.get("/dashboard/live").await;
    assert_eq!(answer.header("content-type"), Some("text/event-stream"));
    assert_eq!(answer.text(), "event: end\ndata: {\"why\":\"signed_out\"}\n\n");
    let mut ann = ann(&app).await;
    let foreign = app.get("/dashboard/live").header("sec-fetch-site", "cross-site");
    ann.send(foreign).await.assert_status(403);
}
