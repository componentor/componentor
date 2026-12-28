//! How much a person and their AI tools can ask of the site in a while.

use std::process::Command;
use std::time::Duration;

use app::changes::{id, uuid};
use app::limits::{Counted, enter, enter_to_read, is_anyone_waiting, received};
use componentor_accounts::session::now;
use componentor_accounts::testing::copies::with_two_copies;
use componentor_core::access::{Caller, Connection, Permissions, Through};
use componentor_core::ports::Storage as _;
use componentor_core::record::Kind;
use componentor_core::{Actor, ActorKind, Error};
use componentor_storage_conformance::World;
use componentor_store_laravel::LaravelStore;
use laravel::db::{self, Row, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};
use tokio::sync::Notify;

use crate::support::*;
use crate::tool::*;

const MIB: i64 = 1024 * 1024;
const POSTS: &str = "/api/v1/content/post";

/// As if this person had done this much more a moment ago. That can be in a period that they have a row for already.
async fn has_done(app: &Application, person: Uuid, what: &str, amount: i64) {
    app.scope(async || {
        let since = now().as_second() - 60;
        db::table("amounts")
            .insert_or_ignore(values! { person_id: person, what: what, since: since, amount: 0 })
            .await
            .unwrap();
        let its = col("person_id").eq(person) & col("what").eq(what) & col("since").eq(since);
        let more = values! { amount: col("amount") + amount };
        assert_eq!(db::table("amounts").filter(its).update(more).await.unwrap(), 1);
    })
    .await;
}

async fn done(app: &Application, person: Uuid, what: &str) -> i64 {
    let rows = app
        .scope(async || {
            db::table("amounts")
                .filter(col("person_id").eq(person) & col("what").eq(what))
                .into_query()
                .select()
                .await
        })
        .await
        .unwrap();
    let amount = |row: &Row| row.try_get::<i64>("amount").unwrap();
    rows.iter().map(amount).sum()
}

/// How many seconds to wait, as the answer says it.
fn wait(answer: &TestResponse) -> i64 {
    assert_eq!(answer.status(), 429, "{}", answer.text());
    answer.header("retry-after").unwrap().parse().unwrap()
}

fn rename(entry: &Value, title: &str) -> Value {
    json!({ "id": entry["id"], "version": entry["version"], "edits": [{ "do": "set_title", "title": title }] })
}

/// They're written down after the answer, so this server also counts those that aren't written yet.
#[laravel::test]
async fn calls_that_only_read_count_from_the_first_moment(app: Application) {
    app.freeze_second();
    shelf(&app);
    let mut ann = ann(&app).await;
    let me = id_of(&app, ANN.1).await;
    has_done(&app, me, "calls", 9_990).await;
    for _ in 0..10 {
        ann.get(POSTS).await.assert_ok();
    }
    wait(&ann.get(POSTS).await);
}

#[laravel::test]
async fn a_person_makes_only_so_many_calls(app: Application) {
    app.freeze_second();
    shelf(&app);
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "editor").await;
    let claude = Tool::connect(&mut ann, &USUAL).await;
    let me = id_of(&app, ANN.1).await;
    has_done(&app, me, "calls", 9_999).await;
    let post = ann.api("/content/post", json!({ "title": "Bread" })).await;

    let entry = format!("/api/v1/entries/{}", post["id"].as_str().unwrap());
    let answer = ann.get(&entry).await;
    let seconds = wait(&answer);
    assert!((1..=315).contains(&seconds), "{seconds}");
    let error = &answer.json()["error"];
    assert_eq!((&error["code"], &error["wait"]), (&json!("too_much"), &json!(seconds)));
    // Also in another window, for the pages with content, and for what they send.
    let mut other = ann.another();
    other.sign_in().await;
    wait(
        &other
            .send(
                app.post(POSTS)
                    .json(json!({ "title": "x" }))
                    .header("sec-fetch-site", "same-origin"),
            )
            .await,
    );
    let page = format!("/dashboard/entries/{}", post["id"].as_str().unwrap());
    wait(&ann.get(&page).await);
    wait(&ann.post(&format!("{page}/publish"), &[("version", "1")]).await);
    assert_eq!(count("posts").await, 1);

    // It's about nobody else, not even one's own tools.
    bo.get(&entry).await.assert_ok();
    claude.call("get_site", json!({})).await;
    // What was refused didn't count, and it said how long it takes.
    app.travel((seconds - 1).seconds());
    wait(&ann.get(&entry).await);
    app.travel(1.second());
    ann.get(&entry).await.assert_ok();
}

#[laravel::test]
async fn a_persons_tools_share_one_limit(app: Application) {
    app.freeze_second();
    shelf(&app);
    let mut ann = ann(&app).await;
    let (one, two) = (
        Tool::connect(&mut ann, &USUAL).await,
        Tool::connect(&mut ann, &USUAL).await,
    );
    let me = id_of(&app, ANN.1).await;
    has_done(&app, me, "tool-calls", 999).await;
    assert!(one.works().await);
    for tool in [&one, &two] {
        let seconds = wait(&tool.request("tools/list", json!({})).await);
        assert!((1..=315).contains(&seconds), "{seconds}");
    }
    // Ann writes on.
    ann.api("/content/post", json!({ "title": "Bread" })).await;
    app.travel(6.minutes());
    assert!(two.works().await);
}

/// Every change keeps a copy of the page, so what fills the disk is what is written, whoever writes it.
#[laravel::test]
async fn a_persons_tools_write_only_so_much(app: Application) {
    app.freeze_second();
    shelf(&app);
    let mut ann = ann(&app).await;
    let (one, two) = (
        Tool::connect(&mut ann, &USUAL).await,
        Tool::connect(&mut ann, &USUAL).await,
    );
    let me = id_of(&app, ANN.1).await;
    let post = ann.write("post", "Bread", "Rye").await;
    assert_eq!(done(&app, me, "tool-written").await, 0);
    let first = one.call("edit_content", rename(&post, "Rolls")).await;
    let size = done(&app, me, "tool-written").await;
    assert!((1_024..4_096).contains(&size), "{size}");

    has_done(&app, me, "tool-written", 200 * MIB - size - 100).await;
    for tool in [&one, &two] {
        let error = tool
            .try_call("edit_content", rename(&first["entry"], "Buns"))
            .await
            .unwrap_err();
        assert_eq!(error["code"], "too_much", "{error}");
        assert!(
            error["message"].as_str().unwrap().contains("Nothing was done"),
            "{error}"
        );
        // Reading goes on.
        let now = tool.call("get_content", json!({ "id": post["id"] })).await;
        assert_eq!(now["title"], "Rolls");
    }
    // It isn't Ann's own.
    let edit = json!({ "version": first["entry"]["version"], "edits": [{ "do": "set_title", "title": "Buns" }] });
    let path = format!("/entries/{}/edits", post["id"].as_str().unwrap());
    let edited = ann.api(&path, edit).await;
    assert_eq!(edited["entry"]["title"], "Buns");
    // A day later, there is room again.
    app.travel(26.hours());
    let mut ann = ann.another();
    ann.sign_in().await;
    let tool = Tool::connect(&mut ann, &USUAL).await;
    let now = tool.call("get_content", json!({ "id": post["id"] })).await;
    tool.call("edit_content", rename(&now, "Loaf")).await;
}

#[laravel::test]
async fn a_person_writes_only_so_much(app: Application) {
    // A minute into a period of what is written, which lasts three. So a minute ago is the start of the same one.
    let second = app.scope(async || now().as_second()).await;
    app.travel((60 - second).rem_euclid(180).seconds());
    app.freeze_second();
    let mut ann = ann(&app).await;
    let me = id_of(&app, ANN.1).await;
    let post = ann.write("post", "Bread", "Rye").await;
    has_done(&app, me, "written", 2_048 * MIB - done(&app, me, "written").await).await;
    let path = format!("/entries/{}/edits", post["id"].as_str().unwrap());
    let edit = json!({ "version": post["version"], "edits": [{ "do": "set_title", "title": "Buns" }] });
    let request = app
        .post(format!("/api/v1{path}"))
        .json(edit.clone())
        .header("sec-fetch-site", "same-origin");
    let answer = ann.send(request).await;
    let seconds = wait(&answer);
    assert!((1..=3_780).contains(&seconds), "{seconds}");
    // The button on the page says it too, and nothing was done.
    let page = format!("/dashboard/entries/{}", post["id"].as_str().unwrap());
    let version = post["version"].as_str().unwrap();
    ann.post(&format!("{page}/publish"), &[("version", version)])
        .await
        .assert_redirect_to(&page);
    ann.get(&page).await.assert_see("You have done a lot in a short time");
    app.travel(seconds.seconds());
    assert_eq!(ann.api(&path, edit).await["entry"]["title"], "Buns");
}

/// Only what is written counts. A tenth of it, when it takes the place of the last save.
#[laravel::test]
async fn what_is_not_written_does_not_count(app: Application) {
    app.freeze_second();
    let world = World::new(1);
    let person = uuid(world.id());
    let actor = Actor {
        kind: ActorKind::User,
        id: Some(person.to_string()),
        ..Actor::system()
    };
    let mut builder = world.builder_for(actor);
    let post = world.post("Bread", "bread");
    let id = post.id;
    builder.insert(post.to_record()).unwrap();
    let changes = builder.build();
    let storage = Counted::new();
    app.scope(async || storage.apply(&changes).await).await.unwrap();
    let before = done(&app, person, "written").await;
    assert!(before > 1_024, "{before}");
    // The same ID again.
    let again = app.scope(async || storage.apply(&changes).await).await;
    assert!(matches!(again, Err(Error::Conflict { .. })), "{again:?}");
    assert_eq!(done(&app, person, "written").await, before);
    // What the site does by itself is nobody's.
    let own = world.changes(|builder| builder.insert(world.post("Rolls", "rolls").to_record()).map(|_| ()));
    app.scope(async || storage.apply(&own).await).await.unwrap();
    assert_eq!(count("posts").await, 2);
    assert_eq!(count("amounts").await, 1);
    let stored = app.scope(async || LaravelStore::new().load(Kind::Post, id).await).await;
    assert!(stored.unwrap().is_some());
}

#[laravel::test]
async fn saving_all_the_time_costs_little(app: Application) {
    app.freeze_second();
    let mut ann = ann(&app).await;
    let me = id_of(&app, ANN.1).await;
    let mut entry = ann.write("post", "Bread", &"Rye. ".repeat(2_000)).await;
    let path = format!("/entries/{}/edits", entry["id"].as_str().unwrap());
    let mut costs = Vec::new();
    for round in 0..4 {
        let before = done(&app, me, "written").await;
        let edit =
            json!({ "version": entry["version"], "edits": [{ "do": "set_title", "title": format!("Bread {round}") }] });
        entry = ann.api(&path, edit).await["entry"].take();
        costs.push(done(&app, me, "written").await - before);
    }
    // The first save after something else stays in the history, and the next ones take each other's place.
    assert!(costs[0] > 10_000, "{costs:?}");
    assert!(costs[2..].iter().all(|cost| (1_000..2_000).contains(cost)), "{costs:?}");
}

/// Two copies of the server count together, also when many calls come at the same moment.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn several_copies_share_the_limits() {
    const LEFT: usize = 5;
    with_two_copies(app::configure, env!("CARGO_MANIFEST_DIR"), async |one, two| {
        shelf(one);
        let mut ann = ann(one).await;
        let tool = Tool::connect(&mut ann, &USUAL).await;
        let me = id_of(one, ANN.1).await;
        has_done(one, me, "tool-calls", 1_000 - i64::try_from(LEFT).unwrap()).await;
        let calls = (0..8).map(|index| {
            let app = if index % 2 == 0 { one } else { two };
            let tool = Tool {
                app,
                access: tool.access.clone(),
                refresh: tool.refresh.clone(),
            };
            async move { tool.request("tools/list", json!({})).await.status().as_u16() }
        });
        let statuses = futures_util::future::join_all(calls).await;
        let through = statuses.iter().filter(|status| **status == 200).count();
        // Those that come at the same moment can stand in each other's way, but never help each other.
        assert!(through <= LEFT, "{statuses:?}");
        assert!(
            statuses.iter().all(|status| [200, 429].contains(status)),
            "{statuses:?}"
        );
        let counted = done(one, me, "tool-calls").await;
        assert_eq!(counted, 1_000 - i64::try_from(LEFT - through).unwrap());
        for app in [one, two] {
            let tool = Tool {
                app,
                access: tool.access.clone(),
                refresh: tool.refresh.clone(),
            };
            for _ in through..LEFT {
                tool.request("tools/list", json!({})).await;
            }
            wait(&tool.request("tools/list", json!({})).await);
        }
    })
    .await
    .unwrap();
}

/// This person, in the dashboard.
fn by(person: Uuid) -> Caller {
    Caller {
        user: id(person),
        through: Through::Dashboard,
    }
}

/// The first ones in a period all find no row for it. One of them makes it, and all of them count.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn many_can_be_the_first_in_a_period() {
    const AT_ONCE: usize = 8;
    with_two_copies(app::configure, env!("CARGO_MANIFEST_DIR"), async |one, two| {
        let same = one.freeze_second().scope(async || now().as_second()).await;
        two.travel_to(Timestamp::from_second(same).unwrap());
        for _ in 0..20 {
            let person = uuid7();
            let calls = (0..AT_ONCE).map(|index| {
                let app = if index % 2 == 0 { one } else { two };
                async move { app.scope(async || received(&by(person), 1).await).await }
            });
            for counted in futures_util::future::join_all(calls).await {
                counted.unwrap();
            }
            assert_eq!(done(one, person, "uploaded").await, i64::try_from(AT_ONCE).unwrap());
        }
    })
    .await
    .unwrap();
}

/// Someone else has made the row, but it isn't sure yet that it stays. Whether it does or not, everything counts.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_period_that_another_copy_is_just_beginning_counts() {
    with_two_copies(app::configure, env!("CARGO_MANIFEST_DIR"), async |one, two| {
        let same = one.freeze_second().scope(async || now().as_second()).await;
        two.travel_to(Timestamp::from_second(same).unwrap());
        // When this period began.
        let person = uuid7();
        one.scope(async || received(&by(person), 1).await).await.unwrap();
        let since: i64 = one
            .scope(async || db::table("amounts").pluck("since").await)
            .await
            .unwrap()
            .remove(0);
        for stays in [true, false] {
            let person = uuid7();
            let made = Notify::new();
            let first = one.scope(async || {
                db::transaction(async |_| {
                    db::table("amounts")
                        .insert(values! { person_id: person, what: "uploaded", since: since, amount: 1 })
                        .await?;
                    made.notify_one();
                    // The other one has time to look for the row, which it can't see, and to make its own.
                    for _ in 0..50 {
                        db::table("amounts").count().await?;
                    }
                    if stays {
                        Ok(())
                    } else {
                        Err(laravel::Error::msg("not after all"))
                    }
                })
                .await
            });
            let second = async {
                made.notified().await;
                two.scope(async || received(&by(person), 1).await).await
            };
            let (first, second) = tokio::join!(first, second);
            assert_eq!(first.is_ok(), stays);
            second.unwrap();
            assert_eq!(done(one, person, "uploaded").await, 1 + i64::from(stays));
        }
    })
    .await
    .unwrap();
}

/// What is too old to count is thrown away.
#[laravel::test]
async fn old_amounts_are_forgotten(app: Application) {
    let person = uuid(World::new(1).id());
    has_done(&app, person, "calls", 1).await;
    app.scope(async || app::limits::clean_up().await).await.unwrap();
    assert_eq!(count("amounts").await, 1);
    app.travel(50.hours());
    app.scope(async || app::limits::clean_up().await).await.unwrap();
    assert_eq!(count("amounts").await, 0);
}

/// Whether this call stands in line. It's given up only there, where it asks nothing of the database: the tests run in
/// a transaction, which is lost with its connection when a question is cut off.
async fn waits(call: impl IntoFuture, callers: &[Caller]) -> bool {
    let in_line = async {
        while !callers.iter().any(is_anyone_waiting) {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    };
    tokio::select! {
        biased;
        _ = call.into_future() => false,
        () = in_line => true,
    }
}

/// Someone with many calls at once waits for the first ones, and nobody else does.
#[laravel::test]
async fn only_a_few_calls_run_at_once(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "editor").await;
    let post = ann.write("post", "Bread", "Rye").await;
    let entry = format!("/api/v1/entries/{}", post["id"].as_str().unwrap());
    let (one, two) = (
        Tool::connect(&mut ann, &USUAL).await,
        Tool::connect(&mut ann, &USUAL).await,
    );
    let person = id(id_of(&app, ANN.1).await);
    let ask = || json!({});
    let by = |through: Through| Caller { user: person, through };
    let running = async |through: Through, count: usize| {
        let caller = by(through);
        let mut turns = Vec::new();
        for _ in 0..count {
            turns.push(app.scope(async || enter(&caller).await).await.unwrap().unwrap());
        }
        turns
    };

    // Saves can wait for a change of the database. Whoever reads doesn't wait with them.
    let dashboard = [by(Through::Dashboard)];
    let saves = running(Through::Dashboard, 8).await;
    ann.get(&entry).await.assert_ok();
    assert!(
        waits(
            ann.post(
                &format!("/dashboard/entries/{}/publish", post["id"].as_str().unwrap()),
                &[]
            ),
            &dashboard
        )
        .await
    );
    drop(saves);
    let mut mine = Vec::new();
    for _ in 0..8 {
        mine.push(
            app.scope(async || enter_to_read(&dashboard[0]).await)
                .await
                .unwrap()
                .unwrap(),
        );
    }
    assert!(waits(ann.get(&entry), &dashboard).await);
    assert!(waits(ann.get("/dashboard/content/post"), &dashboard).await);
    bo.get(&entry).await.assert_ok();
    assert!(one.works().await);
    mine.pop();
    ann.get(&entry).await.assert_ok();

    // Four over one connection, and eight over all of them.
    let connections: Vec<Uuid> = db::table("connections").pluck("id").await.unwrap();
    let through = |index: usize| {
        Through::Ai(Connection {
            id: connections[index].to_string(),
            tool: "Claude".into(),
            may: Permissions::default(),
        })
    };
    let tools = [by(through(0)), by(through(1))];
    let first = running(through(0), 4).await;
    let works = [&one, &two].map(|tool| tool.request("tools/list", ask()));
    let [one_waits, two_waits] = works.map(|call| waits(call, &tools));
    assert_eq!(usize::from(one_waits.await) + usize::from(two_waits.await), 1);
    let _second = running(through(1), 4).await;
    let works = [&one, &two].map(|tool| tool.request("tools/list", ask()));
    let [one_waits, two_waits] = works.map(|call| waits(call, &tools));
    assert!(one_waits.await && two_waits.await);
    drop(first);
    assert!(one.works().await || two.works().await);
}

/// Someone puts lists inside each other, by a few edits in one call, far deeper than a page may be. They are told so, and
/// the server goes on for everyone. A full stack would end it, so it's a program of its own here.
#[laravel::test]
async fn nobody_ends_the_server_with_edits_that_go_too_deep(app: Application) {
    const CHILD: &str = "COMPONENTOR_TEST_DEEP";
    let Ok(way) = std::env::var(CHILD) else {
        for way in ["api", "tool"] {
            let test = "limits::nobody_ends_the_server_with_edits_that_go_too_deep";
            let mut command = Command::new(std::env::current_exe().unwrap());
            command.args([test, "--exact", "--nocapture"]).env(CHILD, way);
            let child = run_program(&mut command).await;
            let said = String::from_utf8_lossy(&child.stderr);
            assert!(child.status.success(), "{way}: {}: {said}", child.status);
        }
        return;
    };
    shelf(&app);
    let mut ann = ann(&app).await;
    let page = ann.write("page", "Lists", "").await;
    let id = |letter: char, number: usize| format!("{letter}{number:09}");
    // Ten lists with an item in each are the 20 levels of a page. Each edit puts ten more into the innermost.
    let ten = |number: usize| {
        (0..10).rev().fold(json!([]), |inside, level| {
            let (list, item) = (id('a', number * 10 + level), id('b', number * 10 + level));
            json!([{ "id": list, "type": "core/list", "slots": { "default": [
                { "id": item, "type": "core/list-item", "props": { "text": "" }, "slots": { "default": inside } },
            ] } }])
        })[0]
            .take()
    };
    let at = |number: usize| match number {
        0 => json!({ "end_of": null }),
        _ => json!({ "end_of": id('b', number * 10 - 1) }),
    };
    let edits: Vec<_> = (0..99)
        .map(|number| json!({ "do": "insert", "block": ten(number), "at": at(number) }))
        .collect();
    let mut body = json!({ "version": page["version"], "edits": edits });
    let said = if way == "api" {
        let path = format!("/entries/{}/edits", page["id"].as_str().unwrap());
        let (status, said) = ann.try_api(&path, body).await;
        assert_eq!(status, 422, "{said}");
        said.to_string()
    } else {
        body["id"] = page["id"].clone();
        let tool = Tool::connect(&mut ann, &USUAL).await;
        tool.try_call("edit_content", body).await.unwrap_err().to_string()
    };
    assert!(said.contains("at most 20 levels deep"), "{said}");
}
