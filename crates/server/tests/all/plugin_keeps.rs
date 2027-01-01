//! What a plugin keeps and whom it reaches (record 0018, Decisions 22, 23 and 27 to 31): its settings, secrets that it can use
//! and not read, tables of its own, and a network that ends where the approval does.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use app::plugins::change::{Wish, clean_up};
use app::plugins::settings::{self, Typed, Wrong};
use app::plugins::tables::{self, people};
use app::plugins::{Plugins, store};
use componentor_accounts::testing::copies::with_two_copies;
use componentor_plugin_host::Failed;
use componentor_plugin_host::limits::Purpose;
use componentor_plugin_package::Manifest;
use componentor_plugin_sdk::testing::Site;
use laravel::db::{self, col, values};
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use super::plugins::{World, asking, change, install, manifest, now};
use super::support::*;
use super::web::{Internet, Says};

const SECRET: &str = "k-ey+7/ø";

/// Ask the site through a plugin, as it would itself.
async fn ask(app: &Application, slug: &str, question: Value) -> Result<Value, String> {
    let set = now(app).await;
    let ready = set.plugin(slug).expect("it's on");
    match ready.call(None, Purpose::Background, "ask", &question).await {
        Ok(answer) => Ok(answer),
        Err(Failed::Said(why)) => Err(why),
        Err(other) => panic!("{other}"),
    }
}

fn read(manifest: &Value) -> Manifest {
    Manifest::read(manifest.to_string().as_bytes(), app::contact::VERSION.parse().unwrap()).unwrap()
}

fn typed(values: &[(&str, &str)]) -> Typed {
    let values = values
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()));
    Typed {
        values: values.collect(),
        forget: BTreeSet::new(),
    }
}

/// A plugin with settings, that reaches two hosts and a mail server.
fn reaching() -> Value {
    let mut all = manifest(
        "reaching",
        "1.0.0",
        &[
            "network:api.example",
            "network:other.example",
            "network:inside.example",
            "mail-server:host",
            "read-secret:own",
        ],
    );
    all["functions"] = json!({ "ask": { "example": { "ask": "request", "request": to("api.example", "/tried") } } });
    all["settings"] = json!([
        { "key": "size", "label": "Size", "kind": "number", "default": "10" },
        { "key": "host", "label": "Mail server", "kind": "text" },
        { "key": "key", "label": "Key", "kind": "secret", "for": ["network:api.example", "mail-server:host"] },
        { "key": "own", "label": "Own", "kind": "secret" },
    ]);
    all
}

/// A request with nothing in it.
fn to(host: &str, path: &str) -> Value {
    let path: Vec<_> = path.trim_start_matches('/').split('/').collect();
    json!({ "method": "post", "host": host, "path": path })
}

#[laravel::test]
async fn a_plugin_uses_its_secrets_and_never_sees_them(app: Application) {
    let (world, internet) = (World::new(), Internet::start().await);
    let (here, _) = internet.servers();
    internet.name("api.example", &[here]);
    internet.name("other.example", &[here]);
    internet.page("/echo", Says::Echo);
    internet.page("/go", Says::Go("https://other.example/echo".into()));
    internet.page("/endless", Says::Endless(b"a".to_vec()));
    app.swap(internet.outside());
    app.swap(world.plugins("one"));
    let about = reaching();
    install(&app, &world.ours(&about, asking())).await.unwrap();
    assert_eq!(internet.asked().len(), 0, "a try sends nothing");
    let about = read(&about);
    let request = |request: Value| ask(&app, "reaching", json!({ "ask": "request", "request": request }));
    let with_secret = |host: &str, path: &str| {
        let mut asked = to(host, path);
        asked["headers"] = json!([["authorization", ["Basic ", { "base64": ["ann:", { "secret": "key" }] }]]]);
        asked
    };

    let no = request(with_secret("api.example", "/echo")).await.unwrap_err();
    assert!(no.contains("nobody has typed"), "{no}");
    let values = [
        ("size", "x"),
        ("host", "Mail.Example.com"),
        ("key", SECRET),
        ("own", "mine"),
    ];
    let wrong = settings::save("reaching", &about, &typed(&values))
        .await
        .unwrap()
        .unwrap_err();
    assert_eq!(wrong["size"].as_str(), "not-a-number");
    let wrong = settings::save("reaching", &about, &typed(&[("host", "127.0.0.1")]))
        .await
        .unwrap();
    assert_eq!(wrong, Err(BTreeMap::from([("host".to_owned(), Wrong::Inside)])));
    assert_eq!(count("package_settings").await, 0);
    settings::save("reaching", &about, &typed(&values[1..]))
        .await
        .unwrap()
        .unwrap();
    let kept: Vec<String> = db::table("package_settings").pluck("value").await.unwrap();
    assert!(
        kept.len() == 3 && !kept.iter().any(|one| one.contains(SECRET) || one == "mine"),
        "{kept:?}"
    );

    let known = ask(&app, "reaching", json!({ "ask": "settings" })).await.unwrap();
    let expected = json!({ "values": { "size": "10", "host": "mail.example.com" }, "secrets": ["key", "own"] });
    assert_eq!(known, expected);
    let secret = |key: &str| ask(&app, "reaching", json!({ "ask": "secret", "key": key }));
    assert_eq!(secret("own").await, Ok(json!("mine")));
    let no = secret("key").await.unwrap_err();
    assert!(no.contains("isn't allowed `read-secret:key`"), "{no}");

    // Everywhere that it can go, and it never comes back.
    let mut asked = with_secret("api.example", "/echo");
    asked["query"] = json!([["key", [{ "secret": "key" }]]]);
    asked["body"] = json!(["{\"key\":\"", { "secret": "key" }, "\"}"]);
    let answer = request(asked).await.unwrap().to_string();
    let got = internet.asked().pop().unwrap();
    let encoded = "YW5uOmstZXkrNy/DuA==";
    assert!(got.starts_with("POST /echo?key=k-ey%2B7%2F%C3%B8 "), "{got}");
    assert!(
        got.contains(encoded) && got.ends_with(&format!("{{\"key\":\"{SECRET}\"}}")),
        "{got}"
    );
    assert!(answer.contains("***") && answer.contains("x-got"), "{answer}");
    for secret in [SECRET, encoded, "k-ey%2B"] {
        assert!(!answer.contains(secret), "{answer}");
    }

    // Not to anybody else, not into an address, and not where the approval ends.
    let before = internet.asked().len();
    for (asked, says) in [
        (
            with_secret("other.example", "/echo"),
            "isn't for `network:other.example`",
        ),
        (to("evil.example", "/echo"), "isn't allowed `network:evil.example`"),
        (to("api.example:8443", "/echo"), "isn't allowed"),
        (to("api.example", "/a/../echo"), "an address that can't be one"),
        (
            json!({ "method": "get", "host": "api.example", "path": [], "headers": [["Host", ["other.example"]]] }),
            "`host`",
        ),
        (
            json!({ "method": "get", "host": "api.example", "path": [], "headers": [["a", ["b\r\nc: d"]]] }),
            "can't be sent",
        ),
    ] {
        let no = request(asked).await.unwrap_err();
        assert!(no.contains(says), "{no}");
        assert!(!no.contains(SECRET), "{no}");
    }
    assert_eq!(internet.asked().len(), before);
    // What the other end does is an answer.
    for (host, path, none) in [
        ("api.example", "/go", "redirected"),
        ("api.example", "/endless", "too-long"),
        ("inside.example", "/echo", "unreachable"),
    ] {
        assert_eq!(request(to(host, path)).await, Ok(json!({ "none": none })), "{path}");
    }
    assert_eq!(internet.visits_inside(), 0);
    let status = request(to("api.example", "/nothing")).await.unwrap();
    assert_eq!(
        (&status["answer"]["status"], &status["answer"]["body"]),
        (&json!(404), &json!("secret"))
    );

    // Whoever changes the mail server must know the password.
    let moved = [("host", "evil.example.com")];
    let wrong = settings::save("reaching", &about, &typed(&moved)).await.unwrap();
    assert_eq!(wrong, Err(BTreeMap::from([("key".to_owned(), Wrong::TypeAgain)])));
    settings::save("reaching", &about, &typed(&[("host", "mail.example.com")]))
        .await
        .unwrap()
        .unwrap();
    db::table("package_settings")
        .filter(col("key").eq("host"))
        .update(values! { value: "evil.example.com" })
        .await
        .unwrap();
    let no = request(with_secret("api.example", "/echo")).await;
    assert!(no.is_ok(), "that one is for the same host as before: {no:?}");
    let known = ask(&app, "reaching", json!({ "ask": "settings" })).await.unwrap();
    assert_eq!(known["secrets"], json!(["own"]));

    // Somebody else's key gets nothing of it, and one without permissions gets nothing at all.
    settings::save(
        "reaching",
        &about,
        &typed(&[("host", "evil.example.com"), ("key", SECRET)]),
    )
    .await
    .unwrap()
    .unwrap();
    let mut other = manifest("reaching", "1.0.1", &[]);
    other["functions"] = json!({ "ask": { "example": { "ask": "now" } } });
    other["settings"] = json!([{ "key": "host", "label": "Mail server", "kind": "text" }]);
    let mut stranger = world.plugins("one");
    stranger.may_be_unsigned = true;
    app.swap(stranger);
    let package = super::plugins::made(&other, asking(), None);
    let version = store::take_in(&package).await.unwrap();
    change(
        &app,
        Wish::Install {
            version,
            trusts_key: true,
        },
    )
    .await
    .unwrap();
    let secrets = db::table("package_settings").filter(col("given_for").is_not_null());
    assert_eq!(secrets.count().await.unwrap(), 0);
    for (question, permission) in [
        (
            json!({ "ask": "request", "request": to("api.example", "/echo") }),
            "network:api.example",
        ),
        (
            json!({ "ask": "mail-server", "step": { "open": ["host", 587] } }),
            "mail-server:host",
        ),
        (json!({ "ask": "secret", "key": "own" }), "read-secret:own"),
    ] {
        let no = ask(&app, "reaching", question).await.unwrap_err();
        assert!(no.contains(&format!("isn't allowed `{permission}`")), "{no}");
    }
}

/// A shop: things, and who bought them.
fn shop(version: &str) -> Value {
    let mut all = manifest("shop", version, &[]);
    let sale = json!([{ "insert": { "table": "things", "set": { "values": { "name": "only a try" } } } }]);
    all["functions"] = json!({ "ask": { "example": { "ask": "change", "changes": sale } } });
    all["tables"] = json!({
        "things": {
            "columns": {
                "name": { "kind": "text", "required": true }, "left": { "kind": "number" }, "about": { "kind": "long-text" },
                "on": { "kind": "switch" }, "at": { "kind": "time" },
            },
            "unique": [["name"]], "index": [["left", "at"]],
        },
        "sales": {
            "columns": { "thing": { "kind": "row", "of": "things" }, "buyer": { "kind": "text", "person": true } },
        },
    });
    all
}

fn insert(table: &str, values: Value) -> Value {
    json!({ "insert": { "table": table, "set": { "values": values } } })
}

/// One less of a thing, if there is one.
fn take(name: &str) -> Value {
    let rows = json!({ "table": "things", "where": [["name", "=", name], ["left", ">=", 1]] });
    json!({ "update": { "rows": rows, "set": { "add": { "left": -1 } }, "must": 1 } })
}

async fn make(app: &Application, changes: Value) -> Result<Value, String> {
    ask(app, "shop", json!({ "ask": "change", "changes": changes })).await
}

/// The names of the things that fit.
async fn names(app: &Application, rows: Value) -> Vec<String> {
    let mut rows = rows;
    rows["table"] = json!("things");
    let found = ask(app, "shop", json!({ "ask": "rows", "rows": rows })).await.unwrap();
    let found = found.as_array().unwrap().iter();
    found.map(|row| row["name"].as_str().unwrap().to_owned()).collect()
}

/// In a database of its own, because MySQL can't undo that a table was made.
#[laravel::test]
async fn a_plugin_has_tables_of_its_own(_app: Application) -> laravel::Result<()> {
    with_two_copies(app::configure, env!("CARGO_MANIFEST_DIR"), async |app, _| {
        app.scope(async || {
            let world = World::new();
            app.swap(world.plugins("one"));
            nobody_gets_the_tables_of_another(app, &world).await;
            the_site_gets_its_turn(app, &world).await;
            it_keeps_rows(app, &world).await;
            the_stand_in_does_the_same(app).await;
            they_grow_and_go(app, &world).await;
        })
        .await;
    })
    .await
}

/// Whoever makes a plugin chooses its name. These two begin in the same way, and so does the SHA-256 of both.
const TWINS: [&str; 2] = ["bakery-sales-9725", "bakery-sales-50123"];

async fn nobody_gets_the_tables_of_another(app: &Application, world: &World) {
    let things = |slug| {
        db::table("package_tables")
            .filter(col("slug").eq(slug))
            .filter(col("name").eq("things"))
    };
    let count = json!({ "ask": "count", "rows": { "table": "things" } });
    // Only the register says what a table is called.
    let row = values! { slug: "given", name: "things", real_name: "plugin_as_it_says", description: "" };
    db::table("package_tables").insert(row).await.unwrap();
    for slug in TWINS.into_iter().chain(["given"]) {
        let mut twin = shop("1.0.0");
        twin["slug"] = json!(slug);
        install(app, &world.ours(&twin, asking())).await.unwrap();
        assert_eq!(ask(app, slug, count.clone()).await, Ok(json!(0)), "{slug}");
        let changes = json!([insert("things", json!({ "name": "Rye" }))]);
        let made = ask(app, slug, json!({ "ask": "change", "changes": changes })).await;
        assert!(made.unwrap()["all"].is_array(), "{slug}");
        assert_eq!(things(slug).count().await.unwrap(), 1, "{slug}");
    }
    assert_eq!(db::table("plugin_as_it_says").count().await.unwrap(), 1);
}

/// In SQLite, only one writes at a time, and a plugin has the same database as the site.
async fn the_site_gets_its_turn(app: &Application, world: &World) {
    let mut busy = shop("1.0.0");
    busy["slug"] = json!("busy");
    install(app, &world.ours(&busy, asking())).await.unwrap();
    let register = db::table("package_tables").filter(col("slug").eq("busy") & col("name").eq("things"));
    let table: String = register
        .value("real_name")
        .await
        .unwrap()
        .expect("it's in the register");
    let about = "a".repeat(2_000);
    for many in 0..40 {
        let rows = (0..500).map(|one| {
            values! { id: laravel::str::uuid7(), name: format!("{many} {one}"), about: about.as_str() }
        });
        let rows: Vec<_> = rows.collect();
        db::table(table.as_str()).insert(rows).await.unwrap();
    }
    let all_of = |change: Value| json!({ "ask": "change", "changes": vec![change; 200] });
    let where_about = |is: &str| json!({ "table": "things", "where": [["about", "begins", is]] });
    let to_all = json!({ "update": { "rows": where_about("a"), "set": { "values": { "left": 1 } }, "must": null } });
    let none = json!({ "delete": { "rows": where_about("b"), "must": null } });
    // One that hits every row, one that only looks through all of them, and then many small ones.
    let small = insert("sales", json!({ "buyer": "one@example.com" }));
    let mut longest = Duration::ZERO;
    for (question, says) in [(to_all, "at most 1000 rows"), (none, "take too long"), (small, "")] {
        let mut waits = Vec::new();
        let is_done = std::cell::Cell::new(false);
        let plugin = async {
            for _ in 0..3 {
                match ask(app, "busy", all_of(question.clone())).await {
                    Ok(made) => assert!(says.is_empty() || made["all"].is_array(), "{made}"),
                    Err(no) => assert!(!says.is_empty() && no.contains(says), "{no}"),
                }
            }
            is_done.set(true);
        };
        let site = async {
            while !is_done.get() {
                let began = Instant::now();
                db::table("package_places")
                    .insert(values! { slug: laravel::str::uuid7().to_string(), place: 0 })
                    .await
                    .unwrap();
                waits.push(began.elapsed());
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::join!(plugin, site);
        let longest_now = waits.into_iter().max().unwrap_or_default();
        println!("{says:?}: the site waited at most {longest_now:?}");
        longest = longest.max(longest_now);
    }
    assert!(longest < Duration::from_secs(4), "the site waited {longest:?}");
    let rows = db::table(table.as_str()).filter(col("left").is_not_null());
    assert_eq!(rows.count().await.unwrap(), 0, "nothing of it has happened");
    db::table("package_places").delete().await.unwrap();
}

async fn it_keeps_rows(app: &Application, world: &World) {
    install(app, &world.ours(&shop("1.0.0"), asking())).await.unwrap();
    assert!(names(app, json!({})).await.is_empty(), "a try keeps nothing");
    let made = make(
        app,
        json!([
            insert(
                "things",
                json!({ "name": "Rye", "left": 1, "on": true, "at": 1_798_000_000_000_i64 })
            ),
            insert(
                "things",
                json!({ "name": "rye%_\\", "left": 7, "on": false, "about": "Brød 🍞" })
            ),
            insert("things", json!({ "name": "Spelt" })),
        ]),
    )
    .await
    .unwrap();
    let ids = made["all"].as_array().unwrap().clone();
    for (rows, expected) in [
        (json!({}), vec!["Rye", "rye%_\\", "Spelt"]),
        (json!({ "sort": [["left", true]], "limit": 2 }), vec!["rye%_\\", "Rye"]),
        (json!({ "sort": [["left", false]] }), vec!["Spelt", "Rye", "rye%_\\"]),
        (json!({ "skip": 1, "limit": 1 }), vec!["rye%_\\"]),
        (json!({ "where": [["name", "begins", "rye%_"]] }), vec!["rye%_\\"]),
        (json!({ "where": [["name", "=", "rye"]] }), vec![]),
        (json!({ "where": [["name", "=", "Ryé"]] }), vec![]),
        (json!({ "where": [["left", "empty", true]] }), vec!["Spelt"]),
        (json!({ "where": [["left", "!=", 1]] }), vec!["rye%_\\"]),
        (json!({ "where": [["on", "=", true], ["at", ">", 1]] }), vec!["Rye"]),
        (
            json!({ "where": [["id", "in", [ids[0], ids[2]]]] }),
            vec!["Rye", "Spelt"],
        ),
        (json!({ "where": [["name", "in", []]] }), vec![]),
        (json!({ "where": [["name", "=", "' OR 1=1 --"]] }), vec![]),
    ] {
        assert_eq!(names(app, rows.clone()).await, expected, "{rows}");
    }
    let things = |ask: &str| json!({ "ask": ask, "rows": { "table": "things" } });
    let mut sum = things("sum");
    sum["column"] = json!("left");
    assert_eq!(ask(app, "shop", sum).await, Ok(json!(8)));
    assert_eq!(ask(app, "shop", things("count")).await, Ok(json!(3)));

    // All of it, or nothing.
    let sale = |buyer: &str| insert("sales", json!({ "thing": ids[0], "buyer": buyer }));
    let sold = make(app, json!([take("Rye"), sale("Ann@Example.com")])).await.unwrap();
    assert_eq!(sold["all"].as_array().unwrap().len(), 1);
    let sold = make(app, json!([sale("bo@example.com"), take("Rye")])).await;
    assert_eq!(sold, Ok(json!({ "not-so-many": 1 })));
    let again = json!([sale("bo@example.com"), insert("things", json!({ "name": "Spelt" }))]);
    assert_eq!(make(app, again).await, Ok(json!({ "taken": 1 })));
    let sales = json!({ "ask": "rows", "rows": { "table": "sales", "with": ["thing"] } });
    let sales = ask(app, "shop", sales).await.unwrap();
    assert_eq!(sales.as_array().unwrap().len(), 1, "{sales}");
    assert_eq!(
        (&sales[0]["thing"]["name"], &sales[0]["thing"]["left"]),
        (&json!("Rye"), &json!(0))
    );
    // The last one goes to one of two. The same value again is a change too.
    let same = json!([{ "update": { "rows": { "table": "things", "where": [["name", "=", "Rye"]] },
        "set": { "values": { "left": 1 } }, "must": 1 } }]);
    for _ in 0..2 {
        assert_eq!(make(app, same.clone()).await, Ok(json!({ "all": [] })));
    }
    let (one, two) = tokio::join!(make(app, json!([take("Rye")])), make(app, json!([take("Rye")])));
    let both = BTreeSet::from([one.unwrap().to_string(), two.unwrap().to_string()]);
    assert_eq!(
        both,
        BTreeSet::from(["{\"all\":[]}".to_owned(), "{\"not-so-many\":0}".to_owned()])
    );

    // What isn't there or isn't right is said, and changes nothing.
    let rows = |rows: Value| json!({ "ask": "rows", "rows": rows });
    let change = |change: Value| json!({ "ask": "change", "changes": [change] });
    for (question, says) in [
        (rows(json!({ "table": "users" })), "no table `users`"),
        (
            rows(json!({ "table": "things", "where": [["secret", "=", 1]] })),
            "no column `secret`",
        ),
        (
            rows(json!({ "table": "things", "sort": [["name; DROP TABLE users", false]] })),
            "no column",
        ),
        (
            rows(json!({ "table": "things", "where": [["left", "=", "1"]] })),
            "can't be in this column",
        ),
        (rows(json!({ "table": "things", "limit": 201 })), "at most 200"),
        (change(insert("things", json!({ "left": 1 }))), "must have `name`"),
        (
            change(insert("things", json!({ "name": "a", "id": "b" }))),
            "no column `id`",
        ),
        (
            change(insert("things", json!({ "name": "a".repeat(256) }))),
            "can't be in this column",
        ),
        (
            change(insert("things", json!({ "name": "a\0b" }))),
            "can't be in this column",
        ),
        (
            change(json!({ "delete": { "rows": { "table": "things", "limit": 1 }, "must": null } })),
            "only conditions",
        ),
    ] {
        let no = ask(app, "shop", question).await.unwrap_err();
        assert!(no.contains(says), "{no}");
    }
    // SQLite adds until it's no whole number any more, and the others refuse. Either way, the row can still be read.
    let most = json!([insert("things", json!({ "name": "Many", "left": i64::MAX }))]);
    make(app, most).await.unwrap();
    let many = json!({ "table": "things", "where": [["name", "=", "Many"]] });
    let more = json!([{ "update": { "rows": many, "set": { "add": { "left": 1_000 } }, "must": 1 } }]);
    drop(make(app, more).await);
    let found = ask(app, "shop", rows(many.clone())).await.unwrap();
    assert_eq!(found[0]["left"], json!(i64::MAX));
    make(app, json!([{ "delete": { "rows": many, "must": 1 } }]))
        .await
        .unwrap();
    assert_eq!(names(app, json!({})).await.len(), 3);
}

/// Whoever makes a plugin tests it with the stand-in of the SDK. It must say what the site says.
async fn the_stand_in_does_the_same(app: &Application) {
    let stand_in = Site::new(&shop("1.0.0").to_string());
    let rows = |mut rows: Value| {
        rows["table"] = json!("things");
        json!({ "ask": "rows", "rows": rows })
    };
    let change = |changes: Value| json!({ "ask": "change", "changes": changes });
    let update = |of: Value, set: Value| json!({ "update": { "rows": { "table": "things", "where": of }, "set": set, "must": null } });
    let sale = |thing: &str| insert("sales", json!({ "thing": thing, "buyer": "bo@example.com" }));
    let clean = json!([
        { "delete": { "rows": { "table": "things" }, "must": null } },
        { "delete": { "rows": { "table": "sales" }, "must": null } },
    ]);
    let sales_of =
        |how: &str, who: Value| json!({ "ask": "rows", "rows": { "table": "sales", "where": [["buyer", how, who]] } });
    let in_groups = |table: &str, by: Value, sums: &[&str], highest_first: bool| {
        let groups = json!({ "by": by, "sums": sums, "highest_first": highest_first });
        json!({ "ask": "groups", "rows": { "table": table }, "groups": groups })
    };
    let groups = |same: &str, sums: &[&str], first: bool| in_groups("things", json!({ "same": same }), sums, first);
    let left = |how: &str, than: Value| rows(json!({ "where": [["left", how, than]] }));
    // In one step for each half, because all of a step has only a second.
    let many: Vec<_> = (0..60)
        .map(|at| insert("things", json!({ "name": format!("many {at}") })))
        .collect();
    let of_many = json!({ "table": "things", "where": [["name", "begins", "many"]] });
    let many_times = vec![json!({ "update": { "rows": of_many, "set": { "add": { "left": 1 } }, "must": null } }); 17];
    let questions = [
        change(clean),
        change(json!([
            insert("things", json!({ "name": "Rye", "left": 1, "on": true, "at": 5 })),
            insert(
                "things",
                json!({ "name": "rye%_\\", "left": 7, "on": false, "about": "Brød" })
            ),
            insert("things", json!({ "name": "Spelt" })),
        ])),
        rows(json!({})),
        rows(json!({ "sort": [["left", true]], "limit": 2 })),
        rows(json!({ "sort": [["left", false], ["name", true]] })),
        rows(json!({ "sort": [["on", false], ["at", true]], "skip": 1 })),
        rows(json!({ "sort": [["about", false], ["name", false]] })),
        rows(json!({ "sort": [["about", true], ["name", false]] })),
        rows(json!({ "sort": [["at", true], ["name", false]] })),
        rows(json!({ "where": [["name", "begins", "rye%_"]] })),
        rows(json!({ "where": [["name", "begins", "RYE"]] })),
        rows(json!({ "where": [["left", "empty", true]] })),
        rows(json!({ "where": [["left", "empty", false], ["on", "=", true]] })),
        rows(json!({ "where": [["name", "in", ["Rye", "Spelt", "Oat"]]] })),
        rows(json!({ "where": [["name", "in", []]] })),
        left("!=", json!(1)),
        left("<", json!(7)),
        left("<=", json!(7)),
        left(">", json!(1)),
        left(">=", json!(1)),
        json!({ "ask": "count", "rows": { "table": "things" } }),
        json!({ "ask": "sum", "rows": { "table": "things" }, "column": "left" }),
        json!({ "ask": "sum", "rows": { "table": "sales" }, "column": "thing" }),
        groups("name", &["left"], true),
        groups("on", &[], false),
        groups("left", &["left", "left"], false),
        groups("about", &[], false),
        groups("name", &["name"], false),
        groups("nothing", &[], false),
        in_groups("things", json!({ "every": ["at", 1440, 60] }), &["left"], false),
        in_groups("things", json!({ "every": ["at", 0, 0] }), &[], false),
        in_groups("things", json!({ "every": ["left", 60, 0] }), &[], false),
        // The first of the new rows.
        change(json!([
            sale("#1"),
            update(json!([["id", "=", "#1"]]), json!({ "add": { "left": 2 } }))
        ])),
        json!({ "ask": "rows", "rows": { "table": "sales", "with": ["thing"] } }),
        in_groups("sales", json!({ "same": "thing" }), &[], true),
        in_groups("sales", json!({ "same": "buyer" }), &[], false),
        // Who somebody is, is kept in small letters.
        change(json!([insert("sales", json!({ "buyer": " Cy@Example.COM" }))])),
        sales_of("=", json!("CY@example.com ")),
        sales_of("begins", json!("CY@")),
        sales_of("in", json!(["Cy@Example.com", "Bo@Example.com"])),
        sales_of("!=", json!("Cy@Example.com")),
        change(
            json!([{ "delete": { "rows": { "table": "sales", "where": [["buyer", "=", "CY@example.com"]] }, "must": 1 } }]),
        ),
        change(json!([update(
            json!([]),
            json!({ "add": { "left": 1 }, "values": { "about": null } })
        )])),
        rows(json!({})),
        // Nothing of these happens.
        change(json!([sale("#1"), insert("things", json!({ "name": "Spelt" }))])),
        change(json!([sale("#1"), take("Oat")])),
        change(json!([update(json!([]), json!({ "values": { "name": "same" } }))])),
        change(json!([])),
        change(json!([insert("things", json!({ "left": 1 }))])),
        change(json!([insert("things", json!({ "name": null }))])),
        change(json!([insert("things", json!({ "name": "a", "id": "b" }))])),
        change(json!([insert("things", json!({ "name": "a".repeat(256) }))])),
        change(json!([insert("things", json!({ "name": "a\0b" }))])),
        change(json!([insert("things", json!({ "name": "a", "at": "now" }))])),
        change(json!([sale("no id")])),
        change(json!([update(json!([]), json!({}))])),
        change(json!([update(json!([]), json!({ "add": { "name": 1 } }))])),
        change(json!([{ "delete": { "rows": { "table": "things", "limit": 1 }, "must": null } }])),
        change(json!([{ "delete": { "rows": { "table": "things" }, "must": 201 } }])),
        change(json!([{ "delete": { "rows": { "table": "sales" }, "must": 2 } }])),
        rows(json!({ "where": [["secret", "=", 1]] })),
        rows(json!({ "where": [["left", "=", "1"]] })),
        rows(json!({ "where": [["left", "=", null]] })),
        rows(json!({ "where": [["left", "begins", "1"]] })),
        rows(json!({ "where": [["left", "in", [null]]] })),
        rows(json!({ "where": [["left", "empty", 1]] })),
        rows(json!({ "sort": [["secret", false]] })),
        rows(json!({ "with": ["name"] })),
        rows(json!({ "limit": 201 })),
        json!({ "ask": "count", "rows": { "table": "users" } }),
        // More than a thousand rows, because it's the same ones again and again.
        change(many.into()),
        change(many_times.into()),
        change(json!([{ "delete": { "rows": of_many, "must": 60 } }])),
        json!({ "ask": "secret", "key": "key" }),
        json!({ "ask": "settings" }),
        rows(json!({})),
        change(json!([{ "delete": { "rows": { "table": "sales" }, "must": 1 } }])),
    ];
    /// The ids are others in each, so they're counted from the first.
    fn numbered(answer: &Value, ids: &mut Vec<String>) -> Value {
        let mut text = answer.to_string();
        for id in text.clone().split('"').filter(|part| part.parse::<Uuid>().is_ok()) {
            let at = ids.iter().position(|known| known == id).unwrap_or(ids.len());
            if at == ids.len() {
                ids.push(id.to_owned());
            }
            text = text.replace(id, &format!("#{}", at + 1));
        }
        serde_json::from_str(&text).unwrap()
    }
    let mut differ = Vec::new();
    let (mut here, mut there) = (Vec::new(), Vec::new());
    for question in questions {
        let with = |ids: &[String]| -> Value {
            let first = ids.first().map_or("#1", String::as_str);
            serde_json::from_str(&question.to_string().replace("#1", first)).unwrap()
        };
        let site = ask(app, "shop", with(&here)).await;
        let own = stand_in.run(|| componentor_plugin_sdk::ask::<Value>(&with(&there)));
        let site = numbered(&json!(site), &mut here);
        let own = numbered(&json!(own.map_err(|error| error.to_string())), &mut there);
        if own != site {
            differ.push(format!("{question}\n  the site: {site}\n  the stand-in: {own}"));
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

async fn they_grow_and_go(app: &Application, world: &World) {
    make(app, json!([{ "delete": { "rows": { "table": "things" }, "must": 3 } }]))
        .await
        .unwrap();
    make(
        app,
        json!([{ "delete": { "rows": { "table": "sales" }, "must": null } }]),
    )
    .await
    .unwrap();
    let rye = json!([insert("things", json!({ "name": "Rye", "about": "a".repeat(2_000) }))]);
    let ids = make(app, rye).await.unwrap();
    // A new version adds to them, and the one before still fits.
    let mut more = shop("2.0.0");
    more["functions"]["ask"]["example"] = json!({ "ask": "now" });
    more["tables"]["things"]["columns"]["code"] = json!({ "kind": "text", "required": true });
    more["tables"]["things"]["unique"] = json!([["name"], ["code"]]);
    more["tables"]["shops"] = json!({ "columns": { "name": { "kind": "text" } } });
    install(app, &world.ours(&more, asking())).await.unwrap();
    let coded = |name: &str| json!([insert("things", json!({ "name": name, "code": "1" }))]);
    assert!(make(app, coded("Spelt")).await.unwrap()["all"].is_array());
    assert_eq!(make(app, coded("Oat")).await, Ok(json!({ "taken": 0 })));
    change(app, Wish::Back("shop".into())).await.unwrap();
    assert_eq!(names(app, json!({})).await, ["Rye", "Spelt"]);
    let no = make(app, coded("Oat")).await.unwrap_err();
    assert!(no.contains("no column `code`"), "{no}");
    make(app, json!([insert("things", json!({ "name": "Oat" }))]))
        .await
        .unwrap();
    // One that would change a column isn't used, and nothing is lost.
    let mut wrong = shop("3.0.0");
    wrong["tables"]["things"]["columns"]["name"] = json!({ "kind": "number" });
    let no = install(app, &world.ours(&wrong, asking())).await.unwrap_err();
    assert!(format!("{no:?}").contains("of another kind"), "{no:?}");
    assert_eq!(names(app, json!({})).await, ["Rye", "Spelt", "Oat"]);

    // Another plugin with the same names has tables of its own.
    let mut other = shop("1.0.0");
    other["slug"] = json!("shop-two");
    install(app, &world.ours(&other, asking())).await.unwrap();
    let theirs = ask(
        app,
        "shop-two",
        json!({ "ask": "count", "rows": { "table": "things" } }),
    )
    .await;
    assert_eq!(theirs, Ok(json!(0)));
    // It's full when the owner says so.
    store::all_installed()
        .filter(col("slug").eq("shop-two"))
        .update(values! { space_limit: 1_500 })
        .await
        .unwrap();
    // A running plugin hears of less within five minutes.
    change(app, Wish::Off("shop-two".into())).await.unwrap();
    change(app, Wish::On("shop-two".into())).await.unwrap();
    let long = |length: usize| {
        let row = insert("things", json!({ "name": "a", "about": "a".repeat(length) }));
        ask(app, "shop-two", json!({ "ask": "change", "changes": [row] }))
    };
    let no = long(2_000).await.unwrap_err();
    assert!(no.contains("no space left"), "{no}");
    assert!(long(100).await.is_ok());
    // A text that goes to every row takes its place in each.
    let write = |changes: Value| ask(app, "shop-two", json!({ "ask": "change", "changes": changes }));
    let two = json!([
        insert("things", json!({ "name": "b" })),
        insert("things", json!({ "name": "c" }))
    ]);
    write(two).await.unwrap();
    let to_all = |length: usize, must: Value| {
        let set = json!({ "values": { "about": "a".repeat(length) } });
        json!([{ "update": { "rows": { "table": "things" }, "set": set, "must": must } }])
    };
    for must in [json!(null), json!(3)] {
        let no = write(to_all(300, must)).await.unwrap_err();
        assert!(no.contains("no space left"), "{no}");
    }
    write(to_all(30, json!(null))).await.unwrap();
    let used = tables::measure(&tables::made("shop").await.unwrap()).await.unwrap();
    // 2,696 of it isn't for the texts in the indexes.
    assert_eq!(used, 2_804);

    // The owner sees how much that is, gives it more, and gets a copy.
    let mut ann = ann(app).await;
    ann.sign_in().await;
    let limit = |limit: i64| {
        store::all_installed()
            .filter(col("slug").eq("shop-two"))
            .update(values! { space_limit: limit })
    };
    limit(800).await.unwrap();
    for page in ["/dashboard", "/dashboard/plugins"] {
        ann.get(page).await.assert_see("The shop has little space left");
    }
    limit(150 << 20).await.unwrap();
    ann.get("/dashboard").await.assert_dont_see("little space left");
    let page = "/dashboard/plugins/shop/settings";
    ann.get(page).await.assert_see("0.1 of 100 MB");
    for (megabytes, says) in [("0", "at least 1"), ("250", "0.1 of 250 MB")] {
        let done = ann
            .post("/dashboard/plugins/shop/space", &[("megabytes", megabytes)])
            .await;
        ann.follow(&done).await.assert_see(says);
    }
    let copy = ann.get("/dashboard/plugins/shop/copy").await.assert_ok().text();
    let copy: Vec<Value> = copy.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!((copy.len(), &copy[0]["plugin"]), (4, &json!("shop")), "{copy:?}");
    assert_eq!(
        (&copy[1]["table"], &copy[1]["row"]["name"]),
        (&json!("things"), &json!("Rye"))
    );
    assert_eq!((logged("plugin_settings").await, logged("plugin_copied").await), (1, 1));

    // Who a row is about is known without asking the plugin.
    let thing = &ids["all"][0];
    for buyer in [" Ann@Example.COM ", "bo@example.com"] {
        let sale = insert("sales", json!({ "thing": thing, "buyer": buyer }));
        make(app, json!([sale])).await.unwrap();
    }
    change(app, Wish::Off("shop".into())).await.unwrap();
    let who = ["ANN@example.com".to_owned()];
    let about = people::find(&who).await.unwrap();
    assert_eq!(about.len(), 1);
    assert_eq!(
        (
            about[0].plugin.as_str(),
            about[0].table.as_str(),
            &about[0].row["thing"]
        ),
        ("shop", "sales", thing)
    );
    assert_eq!(about[0].row["buyer"], "ann@example.com");
    app.command("plugins:person Ann@Example.com").await.assert_successful();
    app.command("plugins:person Ann@Example.com --delete")
        .await
        .assert_successful();
    assert!(people::find(&who).await.unwrap().is_empty());
    assert_eq!(people::find(&["bo@example.com".to_owned()]).await.unwrap().len(), 1);

    // Turning it off kept everything, and removing it does for 30 days.
    change(app, Wish::On("shop".into())).await.unwrap();
    assert_eq!(names(app, json!({})).await.len(), 3);
    let tables: Vec<String> = db::table("package_tables")
        .filter(col("slug").eq("shop"))
        .pluck("real_name")
        .await
        .unwrap();
    assert_eq!(tables.len(), 3);
    let tidy = async || clean_up(app.resolve::<Plugins>().await.into()).await.unwrap();
    ann.get("/dashboard/plugins")
        .await
        .assert_see("/dashboard/plugins/shop/copy");
    change(app, Wish::Remove("shop".into())).await.unwrap();
    app.travel(29.days());
    tidy().await;
    let schema = db::default_connection().unwrap();
    assert!(schema.schema().has_table(&tables[0]).await.unwrap());
    app.travel(2.days());
    tidy().await;
    for table in &tables {
        assert!(!schema.schema().has_table(table).await.unwrap(), "{table}");
    }
    let others = db::table("package_tables").filter(col("slug").eq("shop-two"));
    assert_eq!(others.count().await.unwrap(), 2, "the other one has its own");
    // The server stopped while it deleted this one. The next time, the rest goes.
    let left: Vec<String> = db::table("package_tables").pluck("real_name").await.unwrap();
    store::all_installed().delete().await.unwrap();
    for table in ["package_versions", "package_parts"] {
        db::table(table).delete().await.unwrap();
    }
    tidy().await;
    for table in left {
        assert!(!schema.schema().has_table(&table).await.unwrap(), "{table}");
    }
    for table in ["package_tables", "package_settings", "package_given", "package_stamps"] {
        assert_eq!(count(table).await, 0, "{table}");
    }
}
