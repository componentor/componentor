//! The API for content: nobody gets in without being known, everything can be done through it, and it does what
//! its documentation says.
//!
//! After changing the API, write its documentation again:
//!
//! ```shell
//! UPDATE_API_DOCS=1 DATABASE_URL='sqlite://storage/app/testing.sqlite?mode=rwc' \
//!     cargo test -p componentor-server --test all content_api
//! ```

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

use app::api::{Callers, ENDPOINTS, Endpoint, Method, OnMenus, Operation, document};
use async_trait::async_trait;
use componentor_core::access::{Caller, Permissions};
use componentor_core::ports::{Seq, Storage as _};
use componentor_storage_conformance::operations::{Office, ai};
use componentor_store_laravel::LaravelStore;
use laravel::prelude::Request;
use laravel::testing::prelude::*;
use serde_json::Value as Json;

use crate::icons::{gradient, line, svg};
use crate::photos::{photo, video};

/// Knows who is calling because the test says so.
#[derive(Default)]
pub struct Known(pub Mutex<Option<Caller>>);

#[async_trait]
impl Callers for Known {
    async fn caller(&self, _: &Request) -> laravel::Result<Option<Caller>> {
        Ok(self.0.lock().unwrap().clone())
    }
}

/// Calls the API, and checks what goes in and comes out against the documentation.
struct Client {
    app: Application,
    known: Arc<Known>,
    document: Json,
    called: Mutex<BTreeSet<&'static str>>,
}

impl Client {
    fn new(app: Application) -> Self {
        let known = Arc::new(Known::default());
        app.swap_as(Arc::clone(&known) as Arc<dyn Callers>);
        Self {
            app,
            known,
            document: document(),
            called: Mutex::default(),
        }
    }

    fn sign_in(&self, caller: &Caller) {
        *self.known.0.lock().unwrap() = Some(caller.clone());
    }

    /// The status and the answer. `body` is checked too, unless the answer says that it's wrong.
    async fn call(&self, method: &str, path: &str, body: Json) -> (u16, Json) {
        let (bare, _) = path.split_once('?').unwrap_or((path, ""));
        let endpoint = ENDPOINTS
            .iter()
            .find(|endpoint| endpoint.method.name() == method && fits(endpoint.path, bare))
            .unwrap_or_else(|| panic!("the documentation has no {method} {path}"));
        self.called.lock().unwrap().insert(endpoint.name);
        assert!(
            !endpoint.takes_file && !endpoint.gives_file,
            "{method} {path} is about a file"
        );
        let url = format!("/api/v1{path}");
        let response = match endpoint.method {
            Method::Get => self.app.get(&url).await,
            Method::Post => self.app.post(&url).json(body.clone()).await,
            Method::Delete => self.app.delete(&url).json(body.clone()).await,
        };
        let status = response.status().as_u16();
        assert_eq!(response.header("cache-control"), Some("no-store"), "{method} {path}");
        let described = &self.document["paths"][endpoint.path][method];
        let answer = &described["responses"][status.to_string()];
        assert!(
            answer.is_object(),
            "{method} {path} says nothing about {status}: {}",
            response.text()
        );
        if status == 204 {
            assert!(response.text().is_empty());
            return (status, Json::Null);
        }
        let json: Json = response.json();
        self.check(&answer["content"]["application/json"]["schema"], &json, endpoint.name);
        if status < 300
            && let Some(schema) = described.pointer("/requestBody/content/application~1json/schema")
        {
            self.check(schema, &body, &format!("the request of {}", endpoint.name));
        }
        (status, json)
    }

    async fn ok(&self, method: &str, path: &str, body: Json) -> Json {
        let (status, json) = self.call(method, path, body).await;
        assert!(status < 300, "{method} {path}: {status} {json}");
        json
    }

    async fn refused(&self, method: &str, path: &str, body: Json, expected: (u16, &str)) -> Json {
        let (status, json) = self.call(method, path, body).await;
        let code = json["error"]["code"].as_str().unwrap_or_default();
        assert_eq!((status, code), expected, "{method} {path}: {json}");
        json["error"].clone()
    }

    /// Send a file. The answer is JSON.
    async fn send_file(&self, path: &str, file: Vec<u8>) -> (u16, Json) {
        let (bare, _) = path.split_once('?').unwrap_or((path, ""));
        let endpoint = ENDPOINTS.iter().find(|one| one.takes_file && fits(one.path, bare));
        let endpoint = endpoint.unwrap();
        self.called.lock().unwrap().insert(endpoint.name);
        let request = self.app.post(format!("/api/v1{path}"));
        let kind = if endpoint.name == "giveVideo" {
            "video/mp4"
        } else if bare == "/fonts" {
            "font/ttf"
        } else {
            "image/png"
        };
        let response = request.header("content-type", kind).body(file).await;
        let status = response.status().as_u16();
        let answer = &self.document["paths"][endpoint.path]["post"]["responses"][status.to_string()];
        self.check(
            &answer["content"]["application/json"]["schema"],
            &response.json(),
            endpoint.name,
        );
        (status, response.json())
    }

    /// Get a file.
    async fn file(&self, path: &str) -> Vec<u8> {
        let (bare, _) = path.split_once('?').unwrap_or((path, ""));
        let endpoint = ENDPOINTS.iter().find(|one| one.gives_file && fits(one.path, bare));
        self.called.lock().unwrap().insert(endpoint.unwrap().name);
        let response = self.app.get(format!("/api/v1{path}")).await;
        response.assert_ok();
        response.bytes().to_vec()
    }

    /// Send something that can't even be read.
    async fn unreadable(&self, body: &str, status: u16) {
        let request = self.app.post("/api/v1/content/post");
        let request = request.header("content-type", "application/json; charset=utf-8");
        let response = request.header("accept", "application/json").body(body.to_owned()).await;
        assert_eq!(response.status().as_u16(), status);
        let answer = &self.document["paths"]["/content/{type}"]["post"]["responses"][status.to_string()];
        let schema = &answer["content"]["application/json"]["schema"];
        self.check(schema, &response.json(), "what can't be read");
    }

    fn check(&self, schema: &Json, value: &Json, at: &str) {
        if let Err(wrong) = check(&self.document, schema, value) {
            panic!("{at}: {wrong}\n{value}");
        }
    }
}

fn fits(pattern: &str, path: &str) -> bool {
    let (pattern, path): (Vec<_>, Vec<_>) = (pattern.split('/').collect(), path.split('/').collect());
    let same = |(pattern, part): (&&str, &&str)| pattern == part || pattern.starts_with('{');
    pattern.len() == path.len() && pattern.iter().zip(&path).all(same)
}

/// The parts of JSON Schema that the documentation uses. Anything else in a schema fails.
fn check(document: &Json, schema: &Json, value: &Json) -> Result<(), String> {
    for (keyword, rule) in schema.as_object().ok_or("a schema is an object")? {
        let wrong = |what: &str| Err(format!("{value} {what} {rule}"));
        match keyword.as_str() {
            "description" => {}
            "$ref" => {
                let pointer = rule.as_str().unwrap().trim_start_matches('#');
                check(document, document.pointer(pointer).ok_or(pointer)?, value)?;
            }
            "const" if value != rule => return wrong("isn't"),
            "enum" if !rule.as_array().unwrap().contains(value) => return wrong("isn't one of"),
            "type" => {
                let is = match value {
                    Json::Null => "null",
                    Json::Bool(_) => "boolean",
                    Json::Number(number) if number.is_i64() || number.is_u64() => "integer",
                    Json::Number(_) => "number",
                    Json::String(_) => "string",
                    Json::Array(_) => "array",
                    Json::Object(_) => "object",
                };
                if rule != is && !rule.as_array().is_some_and(|types| types.contains(&json!(is))) {
                    return wrong("isn't of the type");
                }
            }
            "anyOf" => {
                let all = rule.as_array().unwrap();
                if !all.iter().any(|one| check(document, one, value).is_ok()) {
                    return wrong("fits none of");
                }
            }
            "oneOf" => {
                let results: Vec<_> = rule
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|one| check(document, one, value))
                    .collect();
                if results.iter().filter(|result| result.is_ok()).count() != 1 {
                    return Err(format!("{value} must fit exactly one: {results:?}"));
                }
            }
            "items" => {
                for item in value.as_array().into_iter().flatten() {
                    check(document, rule, item)?;
                }
            }
            "minItems"
                if value
                    .as_array()
                    .is_some_and(|list| (list.len() as u64) < rule.as_u64().unwrap()) =>
            {
                return wrong("is shorter than");
            }
            "maxItems"
                if value
                    .as_array()
                    .is_some_and(|list| list.len() as u64 > rule.as_u64().unwrap()) =>
            {
                return wrong("is longer than");
            }
            "minimum" if value.as_i64() < rule.as_i64() => return wrong("is less than"),
            "maximum" if value.as_i64() > rule.as_i64() => return wrong("is more than"),
            "required" => {
                for name in rule.as_array().unwrap() {
                    if value.is_object() && value.get(name.as_str().unwrap()).is_none() {
                        return Err(format!("{name} is missing"));
                    }
                }
            }
            "properties" | "additionalProperties" => {
                let known = schema.get("properties").and_then(Json::as_object);
                for (name, member) in value.as_object().into_iter().flatten() {
                    let own = known.and_then(|known| known.get(name));
                    match (keyword.as_str(), own) {
                        ("properties", Some(own)) => {
                            check(document, own, member).map_err(|e| format!("{name}: {e}"))?
                        }
                        ("additionalProperties", None) if *rule == json!(false) => {
                            return Err(format!("{name} isn't in the documentation"));
                        }
                        ("additionalProperties", None) if rule.is_object() => check(document, rule, member)?,
                        _ => {}
                    }
                }
            }
            "const" | "enum" | "minItems" | "maxItems" | "minimum" | "maximum" => {}
            other => return Err(format!("the test doesn't know the keyword {other}")),
        }
    }
    Ok(())
}

/// Every address of the list, with this in the place of the type or id.
fn addresses(id: &str) -> Vec<(Method, String)> {
    let path = |path: &str| {
        let path = path.replace("{type}", "post").replace("{id}", id);
        path.replace("{name}", "320.webp")
    };
    let all = ENDPOINTS.iter();
    all.map(|endpoint| (endpoint.method, format!("/api/v1{}", path(endpoint.path))))
        .collect()
}

/// The application as it ships knows nobody, whatever a request claims.
#[laravel::test]
async fn nobody_gets_in_without_being_known(app: Application) -> laravel::Result<()> {
    let storage = LaravelStore::new();
    let office = Office::open(&storage).await;
    let owner = office.person("administrator").await;
    let entry = office.post(&owner, "Secret", &["text"]).await;
    let before = storage.changes_after(Seq::START, 10_000).await?.len();
    let user = owner.user.to_string();
    let claims = [
        ("accept", "application/json"),
        ("authorization", "Bearer admin"),
        ("cookie", "session=1; user=1"),
        ("x-user", &user),
        ("x-componentor-user", &user),
        ("x-forwarded-user", &user),
    ];
    for (method, url) in addresses(&entry.id.to_string()) {
        for url in [url.clone(), format!("{url}?user={user}&token=admin")] {
            for claim in claims {
                let request = match method {
                    Method::Get => app.get(&url),
                    Method::Post => app.post(&url).json(json!({ "user": user })),
                    Method::Delete => app.delete(&url),
                };
                let response = request.header(claim.0, claim.1).await;
                assert_eq!(response.status().as_u16(), 401, "{url} {claim:?}");
                assert_eq!(response.json()["error"]["code"], "signed_out");
                assert!(!response.text().contains("Secret"));
            }
        }
    }
    assert_eq!(storage.changes_after(Seq::START, 10_000).await?.len(), before);
    Ok(())
}

/// The words of a link can stay while it goes somewhere else. The marks and the comparison say where to, in a way
/// that can be read.
#[laravel::test]
async fn a_link_that_goes_somewhere_else_is_said(app: Application) {
    let storage = LaravelStore::new();
    let office = Office::open(&storage).await;
    let ada = office.person("editor").await;
    let client = Client::new(app);
    client.sign_in(&ada);
    let link = |href: &str| json!([{ "type": "link", "from": 0, "to": 4, "href": href }]);
    let page = json!({ "root": [{ "type": "core/paragraph", "props": {
        "text": "Read more", "marks": link("https://bank.example/hours"),
    } }] });
    let made = client
        .ok("post", "/content/post", json!({ "title": "x", "content": page }))
        .await;
    let at = |path: &str| format!("/entries/{}{path}", made["id"].as_str().unwrap());
    client.sign_in(&ai(&ada, "connection-1", Permissions::default()));
    let edits = json!([{
        "do": "set_marks", "block": made["content"]["root"][0]["id"],
        "marks": link("https://gem\u{456}ni.example/\u{202e}sruoh"),
    }]);
    let edited = client
        .ok(
            "post",
            &at("/edits"),
            json!({ "version": made["version"], "edits": edits }),
        )
        .await;

    client.sign_in(&ada);
    let expected = json!([{
        "text": "Read",
        "was": "https://bank.example/hours",
        "now": "https://gem\u{456}ni.example/\u{202e}sruoh",
        "shown": {
            "was": { "before": "https://", "host": "bank.example", "after": "/hours", "goes_to": null },
            "now": {
                "before": "https://", "host": "gem\u{456}ni.example", "after": "/%E2%80%AEsruoh",
                "goes_to": "xn--gemni-p2e.example",
            },
        },
    }]);
    let marks = client.ok("get", &at("/marks"), json!({})).await;
    assert_eq!(marks["marks"][0]["did"][0]["links"], expected, "{marks:#}");
    let version = |json: &Json| json["version"].as_str().unwrap().to_owned();
    let path = format!("/compare?from={}&to={}", version(&made), version(&edited["entry"]));
    let compared = client.ok("get", &at(&path), json!({})).await;
    assert_eq!(compared["blocks"][0]["links"], expected, "{compared:#}");
}

/// A window that lost an answer asks again. And one that somebody else is signed in beside does nothing in their name.
#[laravel::test]
async fn a_window_saves_once_and_for_one_person(app: Application) {
    let storage = LaravelStore::new();
    let office = Office::open(&storage).await;
    let (ada, ben) = (office.person("editor").await, office.person("editor").await);
    let client = Client::new(app.clone());
    client.sign_in(&ada);
    let page = json!({ "root": [{ "type": "core/paragraph", "props": { "text": "one" } }] });
    let new = json!({ "title": "Bread", "content": page });
    let made = client.ok("post", "/content/post", new).await;
    let first = &made["content"]["root"][0];
    let path = format!("/entries/{}/edits", made["id"].as_str().unwrap());
    let save = |number: u64| {
        json!({
            "version": made["version"],
            "edits": [
                { "do": "replace_text", "block": first["id"], "text": "two" },
                { "do": "insert", "at": { "end_of": null }, "block": { "type": "core/paragraph", "props": { "text": "new" } } },
            ],
            "save": {
                "window": "0f1e2d3c-4b5a-4978-8a6b-5c4d3e2f1a0b", "number": number, "seen": { "title": "Bread", "elements": [first] },
            },
        })
    };
    let once = client.ok("post", &path, save(1)).await;
    let again = client.ok("post", &path, save(1)).await;
    assert_eq!(once, again);
    assert_eq!(again["entry"]["content"]["root"].as_array().unwrap().len(), 2);

    for (who, expected) in [(&ben, 409), (&ada, 200)] {
        client.sign_in(who);
        let url = format!("/api/v1{path}");
        let answer = app
            .post(&url)
            .header("x-person", ada.user.to_string())
            .json(save(2))
            .await;
        assert_eq!(answer.status().as_u16(), expected);
        if expected == 409 {
            let says: Json = answer.json();
            assert_eq!(says["error"]["code"], "other_person");
        }
    }
    let wrong =
        json!({ "version": made["version"], "edits": save(3)["edits"], "save": { "window": "x", "number": 0 } });
    client.refused("post", &path, wrong, (422, "invalid")).await;
}

/// A disk that is almost full takes nothing more, and says how to make room. What is written can still be taken
/// down, until half of what is left for the rest of the site is used. Pictures can always be deleted, since that makes room.
#[laravel::test]
async fn a_disk_that_is_almost_full_takes_no_more_text(app: Application) {
    use app::limits::Room;
    use app::media::Space;

    const WHOLE: u64 = 2_000_000_000;
    let mut ann = crate::support::ann(&app).await;
    let post = ann.api("/content/post", json!({ "title": "Bread" })).await;
    let id = post["id"].as_str().unwrap().to_owned();
    let with = |free| Room::on_a_disk_with(Space { free, whole: WHOLE });
    app.swap(with(90_000_000));
    let (status, answer) = ann.try_api("/content/post", json!({ "title": "More" })).await;
    assert_eq!(
        (status, answer["error"]["code"].as_str()),
        (507, Some("disk_full")),
        "{answer}"
    );
    let publish = format!("/entries/{id}/publish");
    let (status, _) = ann.try_api(&publish, json!({ "version": post["version"] })).await;
    assert_eq!(status, 507);
    // Without scripts, the page says it.
    let form = [("version", post["version"].as_str().unwrap())];
    let sent = ann.post(&format!("/dashboard/entries/{id}/publish"), &form).await;
    let page = ann.get(sent.header("location").unwrap()).await;
    page.assert_see("The disk that the site is on is almost full");
    ann.get("/dashboard").await.assert_ok();

    let trash = format!("/entries/{id}/trash");
    app.swap(with(49_000_000));
    let (status, answer) = ann.try_api(&trash, json!({})).await;
    assert_eq!(status, 507, "each version stays in the history: {answer}");
    app.swap(with(51_000_000));
    let (status, answer) = ann.try_api(&trash, json!({})).await;
    assert_eq!(status, 200, "{answer}");
    app.swap(with(110_000_000));
    ann.api("/content/post", json!({ "title": "More" })).await;
}

/// Each thing that stands in the way of publishing has a code of its own, and the dashboard says it in words.
#[laravel::test]
async fn publishing_says_what_stands_in_the_way(app: Application) {
    let mut ann = crate::support::ann(&app).await;
    let mut make = async |ty: &str, fields: Json| ann.api(&format!("/content/{ty}"), fields).await;
    let nameless = make("post", json!({ "title": "" })).await;
    let above = make("page", json!({ "title": "Above" })).await;
    let below = make("page", json!({ "title": "Below", "parent": above["id"] })).await;
    let gone = make("post", json!({ "title": "Gone" })).await;
    let trash = format!("/entries/{}/trash", gone["id"].as_str().unwrap());
    let gone = ann.api(&trash, json!({})).await;
    for (entry, code, says) in [
        (&nameless, "needs_title", "It needs a title or a heading"),
        (&below, "above_unpublished", "Publish that one first."),
        (&gone, "in_trash", "Restore it first."),
    ] {
        let id = entry["id"].as_str().unwrap();
        let version = entry["version"].as_str().unwrap();
        let (status, answer) = ann
            .try_api(&format!("/entries/{id}/publish"), json!({ "version": version }))
            .await;
        assert_eq!(
            (status, answer["error"]["code"].as_str()),
            (422, Some(code)),
            "{answer}"
        );
        let form = [("version", version)];
        let sent = ann.post(&format!("/dashboard/entries/{id}/publish"), &form).await;
        let mut page = ann.get(sent.header("location").unwrap()).await;
        // A page is shown in the builder.
        if let Some(there) = page.header("location").map(str::to_owned) {
            page = ann.get(&there).await;
        }
        page.assert_see(says);
        // The cursor is where the title goes.
        let html = page.text();
        let is_there = html
            .split('<')
            .any(|tag| tag.starts_with("textarea") && tag.contains(" autofocus"));
        assert_eq!(is_there, code == "needs_title", "{html}");
    }
}

/// Every endpoint, from making an entry to deleting it for good.
#[laravel::test]
async fn an_entry_lives_its_whole_life_over_the_api(app: Application) -> laravel::Result<()> {
    let storage = LaravelStore::new();
    let office = Office::open(&storage).await;
    let (ada, ben) = (office.person("editor").await, office.person("editor").await);
    let client = Client::new(app);
    client.sign_in(&ada);

    let page = json!({ "root": [
        { "type": "core/heading", "props": { "text": "Bread", "level": 2 } },
        { "type": "core/paragraph", "props": {
            "text": "Fresh every day ",
            "marks": [{ "type": "bold", "from": 0, "to": 5 }, { "type": "link", "from": 6, "to": 15, "href": "/hours" }],
        } },
        { "type": "core/list", "props": { "ordered": true }, "slots": { "default": [
            { "type": "core/list-item", "props": { "text": "Rye" } },
        ] } },
        { "type": "core/quote", "slots": { "default": [{ "type": "core/paragraph", "props": { "text": "Good" } }] } },
    ] });
    let made = client
        .ok(
            "post",
            "/content/post",
            json!({ "title": " Our bread", "content": page }),
        )
        .await;
    let id = made["id"].as_str().unwrap().to_owned();
    let at = |rest: &str| format!("/entries/{id}{rest}");
    assert_eq!(
        (&made["status"], &made["author"]),
        (&json!("draft"), &json!(ada.user.to_string()))
    );
    assert_eq!(made["title"], " Our bread", "texts are kept as they are sent");
    assert_eq!(made["content"]["root"][1]["props"]["text"], "Fresh every day ");
    let block = |number: usize| made["content"]["root"][number]["id"].clone();

    let edits = json!([
        { "do": "set_title", "title": "Our bread" },
        { "do": "set_slug", "slug": "bread" },
        { "do": "set_parent", "parent": null },
        { "do": "replace_text", "block": block(1), "text": "Baked at night", "marks": [] },
        { "do": "set_marks", "block": block(1), "marks": [{ "type": "italic", "from": 0, "to": 5 }] },
        { "do": "set", "block": block(0), "settings": { "level": 3 } },
        { "do": "insert", "block": { "type": "core/paragraph", "props": { "text": "New" } }, "at": { "start_of": null } },
        { "do": "move", "block": block(3), "at": { "before": block(0) } },
        { "do": "remove", "block": block(2) },
    ]);
    let edited = client
        .ok(
            "post",
            &at("/edits"),
            json!({ "version": made["version"], "edits": edits }),
        )
        .await;
    assert_eq!(edited["inserted"].as_array().unwrap().len(), 1);
    let outline = client.ok("get", &at("/outline"), json!({})).await;
    let types: Vec<_> = outline["outline"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["type"].clone())
        .collect();
    assert_eq!(
        types,
        [
            "core/paragraph",
            "core/quote",
            "core/paragraph",
            "core/heading",
            "core/paragraph"
        ]
    );
    let preview = client.ok("get", &at("/preview"), json!({})).await;
    assert!(
        preview["html"].as_str().unwrap().contains("<em>Baked</em>"),
        "{preview}"
    );

    // Ben is behind. His edit of another part is kept, and the same part is his, and he is told.
    client.sign_in(&ben);
    let edits = json!([{ "do": "replace_text", "block": block(1), "text": "Ben" }]);
    let body = json!({ "version": made["version"], "edits": edits });
    let by_ben = client.ok("post", &at("/edits"), body.clone()).await;
    assert_eq!(by_ben["overwritten"][0]["theirs"]["text"], "Baked at night");
    assert_eq!(by_ben["overwritten"][0]["by"]["user"], ada.user.to_string());
    assert!(by_ben["changed_by_others"].as_array().unwrap().len() > 3);
    client.sign_in(&ai(&ada, "connection-1", Permissions::default()));
    let clash = client.refused("post", &at("/edits"), body, (409, "overtaken")).await;
    assert_eq!(clash["clashes"][0]["theirs"]["text"], "Ben");
    assert_eq!(clash["version"], by_ben["entry"]["version"]);

    client.sign_in(&ada);
    let seen = |json: &Json| json!({ "version": json["version"] });
    client
        .refused("post", &at("/publish"), seen(&made), (409, "overtaken"))
        .await;
    let live = client.ok("post", &at("/publish"), seen(&by_ben["entry"])).await;
    assert_eq!((&live["status"], &live["slug"]), (&json!("publish"), &json!("bread")));
    let body = json!({ "version": live["version"], "edits": [{ "do": "set_title", "title": "Draft" }] });
    let draft = client.ok("post", &at("/edits"), body).await;
    let found = client
        .ok(
            "get",
            "/content/post?search=dRAFT&sort=changed&limit=5&status=publish",
            json!({}),
        )
        .await;
    assert_eq!(found["entries"][0]["title"], "Draft");
    client.ok("post", &at("/discard"), seen(&draft["entry"])).await;
    assert_eq!(client.ok("get", &at(""), json!({})).await["title"], "Our bread");

    let history = client.ok("get", &at("/history"), json!({})).await;
    let changes = history["changes"].as_array().unwrap().clone();
    let actions: Vec<_> = changes
        .iter()
        .map(|change| change["action"].as_str().unwrap())
        .collect();
    assert_eq!(actions, ["discard", "edit", "publish", "edit", "edit", "create"]);
    let path = format!(
        "/compare?from={}&to={}",
        made["version"].as_str().unwrap(),
        live["version"].as_str().unwrap()
    );
    let compared = client.ok("get", &at(&path), json!({})).await;
    assert_eq!(compared["status"], json!({ "was": "draft", "now": "publish" }));
    assert!(
        compared["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|block| block["words"].is_array())
    );

    let undone = client
        .ok("post", &at("/undo"), json!({ "change": changes[2]["change"] }))
        .await;
    assert_eq!(undone["status"], "draft");
    let live = client.ok("post", &at("/publish"), seen(&undone)).await;

    // What a tool does is marked, and a person keeps it or takes it back.
    let tool = ai(&ada, "connection-1", Permissions::default());
    let by_tool = async |version: &Json, text: &str| {
        client.sign_in(&tool);
        let edits = json!([
            { "do": "set_title", "title": text },
            { "do": "replace_text", "block": block(1), "text": text },
            { "do": "remove", "block": block(3) },
        ]);
        let edited = client
            .ok("post", &at("/edits"), json!({ "version": version, "edits": edits }))
            .await;
        edited["entry"].clone()
    };
    let edited = by_tool(&live["version"], "By a tool").await;
    let marks = client.ok("get", &at("/marks"), json!({})).await;
    let places: Vec<_> = marks["marks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|mark| mark["place"].clone())
        .collect();
    let of = |number: usize| json!(format!("block:{}", block(number).as_str().unwrap()));
    assert_eq!(places, [json!("title"), of(1), of(3)]);
    assert_eq!(marks["marks"][0]["by"][0]["tool"], "Claude");
    let on = |version: &Json, places: Json| json!({ "version": version, "places": places });
    client
        .refused(
            "post",
            &at("/marks/keep"),
            on(&edited["version"], json!(null)),
            (403, "refused"),
        )
        .await;
    client.sign_in(&ada);
    let left = client
        .ok("post", &at("/marks/keep"), on(&marks["version"], json!(["title"])))
        .await;
    assert_eq!(left["marks"].as_array().unwrap().len(), 2);
    for wrong in [json!("title"), json!([1]), json!(["heading"]), json!(["block:x"])] {
        client
            .refused(
                "post",
                &at("/marks/undo"),
                on(&marks["version"], wrong),
                (422, "invalid"),
            )
            .await;
    }
    let back = client
        .ok("post", &at("/marks/undo"), on(&marks["version"], json!(null)))
        .await;
    assert_eq!(back["entry"]["title"], "By a tool", "that was kept");
    assert_eq!(back["entry"]["content"], live["content"]);
    let redo = client
        .ok("post", &at("/undo"), json!({ "change": back["change"] }))
        .await;
    assert_eq!(redo["content"], edited["content"]);
    client.ok("post", &at("/unpublish"), json!({})).await;
    client.refused("delete", &at(""), json!({}), (422, "invalid")).await;
    let other = client.ok("post", "/content/page", json!({ "title": "About" })).await;
    client.ok("post", &at("/trash"), json!({})).await;
    client.ok("post", &at("/restore"), json!({})).await;
    client.ok("post", &at("/trash"), json!({})).await;
    client.ok("delete", &at(""), json!({})).await;
    client.refused("get", &at(""), json!({}), (404, "not_found")).await;

    let path = format!("/entries/{}/history", other["id"].as_str().unwrap());
    let change = client.ok("get", &path, json!({})).await["changes"][0]["change"].clone();
    let session = client.ok("post", "/sessions/undo", json!({ "change": change })).await;
    assert_eq!(
        (&session["gone"], &session["entries"][0]["status"]),
        (&json!(1), &json!("trash"))
    );

    let design = client.ok("get", "/design", json!({})).await;
    let change = json!({ "space": { "8": "3rem" }, "color": { "brand": { "light": "#7a4a1f", "dark": "#e0b184" } } });
    let change = json!({ "version": design["version"], "change": change });
    client
        .refused("post", "/design", change.clone(), (403, "refused"))
        .await;
    client.sign_in(&office.person("administrator").await);
    client.ok("post", "/design", change.clone()).await;
    client.refused("post", "/design", change, (409, "read_again")).await;
    client.ok("get", "/elements?language=nb", json!({})).await;

    let front = client.ok("get", "/front-page", json!({})).await;
    assert_eq!((&front["version"], &front["page"]), (&json!(0), &json!(null)));
    let new = json!({ "title": "Welcome" });
    let page = client.ok("post", "/content/page", new).await;
    let choice = |version: i64, page: &Json| json!({ "version": version, "page": page });
    let draft = choice(0, &page["id"]);
    let front = client.ok("post", "/front-page", draft.clone()).await;
    assert_eq!((&front["page"]["id"], &front["version"]), (&page["id"], &json!(1)));
    assert_eq!(
        (&front["page"]["status"], &front["languages"][0]["page"]),
        (&json!("draft"), &json!(null)),
        "visitors get the newest posts until it's published"
    );
    let to = format!("/entries/{}/publish", page["id"].as_str().unwrap());
    client.ok("post", &to, json!({ "version": page["version"] })).await;
    let front = client.ok("get", "/front-page", json!({})).await;
    assert_eq!(front["languages"][0]["page"]["id"], page["id"]);
    client.refused("post", "/front-page", draft, (409, "read_again")).await;
    for wrong in [json!({ "version": 1 }), choice(1, &json!("x")), choice(1, &json!(5))] {
        client.refused("post", "/front-page", wrong, (422, "invalid")).await;
    }
    let front = client.ok("post", "/front-page", choice(1, &json!(null))).await;
    assert_eq!(front["languages"][0]["address"], "/");

    let found = client
        .ok("get", "/pointable?to=posts&search=welc&limit=5", json!({}))
        .await;
    assert_eq!(found["found"][0]["id"], page["id"]);
    let asked = format!("/pointable?to=posts&ids={}", page["id"].as_str().unwrap());
    let found = client.ok("get", &asked, json!({})).await;
    assert_eq!(
        (&found["found"][0]["name"], &found["more"]),
        (&json!("Welcome"), &json!(false))
    );
    let found = client.ok("get", "/pointable?to=users", json!({})).await;
    assert_eq!(found["found"][0]["name"], "administrator");
    for wrong in [
        "",
        "?to=all",
        "?to=posts&ids=x",
        "?to=posts&limit=0",
        "?to=posts&limit=x",
    ] {
        client
            .refused("get", &format!("/pointable{wrong}"), json!({}), (422, "invalid"))
            .await;
    }

    let said = client.ok("get", "/search-engines", json!({})).await;
    let change = json!({ "version": said["version"], "hidden": true, "descriptions": { "en": "Bread since 1920." } });
    let said = client.ok("post", "/search-engines", change.clone()).await;
    assert_eq!(said["descriptions"], json!({ "en": "Bread since 1920." }));
    client
        .refused("post", "/search-engines", change, (409, "read_again"))
        .await;
    for wrong in [
        json!({ "hidden": true }),
        json!({ "version": said["version"], "descriptions": { "xx": "?" } }),
    ] {
        client.refused("post", "/search-engines", wrong, (422, "invalid")).await;
    }

    let elsewhere = |of| {
        matches!(
            of,
            Operation::Pictures(_)
                | Operation::Menus(_)
                | Operation::Icons(_)
                | Operation::Fonts(_)
                | Operation::Types(_)
        )
    };
    let all = ENDPOINTS.iter().filter(|one| !elsewhere(one.operation));
    let all: BTreeSet<_> = all.map(|endpoint| endpoint.name).collect();
    assert_eq!(*client.called.lock().unwrap(), all, "every endpoint is tried");
    Ok(())
}

/// Every endpoint for pictures, and what is wrong in each way.
#[laravel::test]
async fn a_picture_lives_its_whole_life_over_the_api(app: Application) {
    super::media::keep_files_apart();
    let storage = LaravelStore::new();
    let office = Office::open(&storage).await;
    let ada = office.person("author").await;
    let client = Client::new(app);
    client.sign_in(&ada);
    let first = photo(640, 480, 1);
    let (status, sent) = client.send_file("/media?name=Bread.png", first.clone()).await;
    assert_eq!((status, &sent["already"]), (201, &json!(false)));
    let (status, again) = client.send_file("/media", first.clone()).await;
    assert_eq!((status, &again["already"]), (200, &json!(true)));
    let id = sent["picture"]["id"].as_str().unwrap().to_owned();
    let at = |rest: &str| format!("/media/{id}{rest}");
    let edit = json!({ "version": 1, "description": "A loaf", "caption": "Rye", "decorative": false, "name": "Loaf" });
    let changed = client.ok("post", &at("/change"), edit).await;
    assert_eq!(changed["caption"], "Rye");
    let late = json!({ "version": 1, "name": "Bread" });
    client.refused("post", &at("/change"), late, (409, "read_again")).await;
    let (status, _) = client.send_file(&at("/replace"), photo(640, 480, 2)).await;
    assert_eq!(status, 200);
    let details = client.ok("get", &at(""), json!({})).await;
    let earlier = details["earlier"][0]["id"].as_str().unwrap().to_owned();
    assert_eq!(client.file(&at(&format!("/original?earlier={earlier}"))).await, first);
    client.file(&at(&format!("/copies/320.webp?earlier={earlier}"))).await;
    client
        .ok("post", &at("/bring-back"), json!({ "earlier": earlier }))
        .await;
    assert_eq!(client.file(&at("/original")).await, first);
    let (status, moving) = client.send_file(&at("/film"), video("avc1", b"BREAD")).await;
    assert_eq!(
        (status, &moving["picture"]["file"]["film"]["width"]),
        (200, &json!(640))
    );
    let still = client.ok("delete", &at("/film"), json!({})).await;
    assert_eq!(still["file"]["film"], Json::Null);

    let list = client
        .ok(
            "get",
            &format!("/media?search=LOA&uploaded_by={}&limit=5", ada.user),
            json!({}),
        )
        .await;
    assert_eq!(list["pictures"][0]["id"], id.as_str());
    let bare = client.ok("get", "/media?without_description=true", json!({})).await;
    assert_eq!(bare["pictures"], json!([]));
    let uses = client.ok("get", &format!("/media/uses?ids={id}"), json!({})).await;
    assert_eq!(uses["entries"], json!([]));
    client.refused("delete", &at(""), json!({}), (422, "invalid")).await;
    client.ok("post", &at("/trash"), json!({})).await;
    let trash = client.ok("get", "/media?trash=true", json!({})).await;
    assert_eq!(trash["pictures"].as_array().unwrap().len(), 1);
    client.file(&at("/copies/320.webp")).await;
    client.ok("post", &at("/restore"), json!({})).await;
    client.ok("post", &at("/trash"), json!({})).await;
    let space = client.ok("get", "/media/space", json!({})).await;
    assert_eq!((&space["pictures"], &space["in_trash"]), (&json!(0), &json!(1)));
    client.ok("delete", &at(""), json!({})).await;
    client.refused("get", &at(""), json!({}), (404, "not_found")).await;
    let emptied = client.ok("post", "/media/trash/empty", json!({})).await;
    assert_eq!(emptied, json!({ "deleted": 0, "more": false }));

    for (method, path, body) in [
        ("get", "/media?limit=0".to_owned(), json!({})),
        ("get", "/media?trash=yes".to_owned(), json!({})),
        ("get", "/media?uploaded_by=ada".to_owned(), json!({})),
        ("get", "/media?after=x".to_owned(), json!({})),
        ("get", "/media/uses".to_owned(), json!({})),
        ("get", "/media/uses?ids=1,2".to_owned(), json!({})),
        ("post", at("/change"), json!({ "name": "x" })),
        ("post", at("/change"), json!({ "version": 1, "name": 1 })),
        ("post", at("/change"), json!({ "version": 1, "size": 1 })),
        ("post", at("/bring-back"), json!({ "earlier": "x" })),
        ("post", at("/trash"), json!({ "really": true })),
    ] {
        client.refused(method, &path, body, (422, "invalid")).await;
    }
    client.sign_in(&office.person("subscriber").await);
    client.refused("get", "/media", json!({}), (403, "refused")).await;
    let (status, refused) = client.send_file("/media", photo(10, 10, 1)).await;
    assert_eq!((status, &refused["error"]["code"]), (403, &json!("refused")));
    client.sign_in(&ai(&ada, "connection-1", Permissions::default()));
    for endpoint in ENDPOINTS
        .iter()
        .filter(|one| matches!(one.operation, Operation::Pictures(_)))
    {
        assert!(
            client.called.lock().unwrap().contains(endpoint.name),
            "{}",
            endpoint.name
        );
    }
    // An AI tool that may read sees the pictures, and does no more than its connection may.
    client.ok("get", "/media", json!({})).await;
    let (status, refused) = client.send_file("/media", photo(10, 10, 1)).await;
    assert_eq!((status, &refused["error"]["code"]), (403, &json!("refused")));
}

/// Every endpoint for menus, and what is wrong in each way.
#[laravel::test]
async fn a_menu_lives_its_whole_life_over_the_api(app: Application) {
    let storage = LaravelStore::new();
    let office = Office::open(&storage).await;
    let ada = office.person("editor").await;
    let entry = office.post(&ada, "Bread", &["text"]).await;
    let client = Client::new(app);
    client.sign_in(&ada);
    let items = json!([
        { "entry": entry.id.to_string(), "items": [{ "address": "example.com", "names": { "en": "A friend" } }] },
        { "front": true },
    ]);
    let (status, menu) = client
        .call("post", "/menus", json!({ "name": "Main", "items": items }))
        .await;
    assert_eq!((status, &menu["state"]), (201, &json!("draft")));
    assert_eq!(menu["items"][0]["title"], "Bread");
    assert_eq!(menu["items"][0]["left_out"], "not_published");
    assert_eq!(menu["items"][0]["items"][0]["address"], "https://example.com");
    let id = menu["id"].as_str().unwrap().to_owned();
    let at = |rest: &str| format!("/menus/{id}{rest}");
    let front = menu["items"][1]["id"].clone();
    let edit =
        json!({ "version": menu["version"], "name": "Top", "items": [{ "id": front, "names": { "en": "Start" } }] });
    let changed = client.ok("post", &at("/change"), edit).await;
    assert_eq!(
        (&changed["name"], &changed["items"][0]["names"]["en"]),
        (&json!("Top"), &json!("Start"))
    );
    let live = client
        .ok("post", &at("/publish"), json!({ "version": changed["version"] }))
        .await;
    assert_eq!(live["state"], "published");
    let placed = client
        .ok("post", "/menus/places", json!({ "location": "header", "shows": id }))
        .await;
    assert_eq!(placed["places"][0]["shows"], id.as_str());
    assert_eq!(client.ok("get", "/menus/places", json!({})).await, placed);
    let edit = json!({ "version": live["version"], "items": [] });
    let empty = client.ok("post", &at("/change"), edit).await;
    let back = client
        .ok("post", &at("/discard"), json!({ "version": empty["version"] }))
        .await;
    assert_eq!(back["items"], live["items"]);
    let history = client.ok("get", &at("/history"), json!({})).await;
    let change = history["changes"][0]["change"].clone();
    client.ok("post", &at("/undo"), json!({ "change": change })).await;
    assert_eq!(client.ok("get", &at(""), json!({})).await["items"], json!([]));
    let menus = client.ok("get", "/menus", json!({})).await;
    assert_eq!(menus["menus"][0]["state"], "changed");

    client.refused("delete", &at(""), json!({}), (422, "invalid")).await;
    client.ok("post", &at("/trash"), json!({})).await;
    let trash = client.ok("get", "/menus?trash=true", json!({})).await;
    assert_eq!(trash["menus"].as_array().unwrap().len(), 1);
    client.ok("post", &at("/restore"), json!({})).await;
    for (method, path, body) in [
        ("get", "/menus?trash=yes".to_owned(), json!({})),
        ("post", "/menus".to_owned(), json!({ "titel": "x" })),
        (
            "post",
            "/menus".to_owned(),
            json!({ "items": [{ "address": "javascript:alert(1)", "names": { "en": "x" } }] }),
        ),
        (
            "post",
            "/menus/places".to_owned(),
            json!({ "location": "sidebar", "shows": "nothing" }),
        ),
        (
            "post",
            "/menus/places".to_owned(),
            json!({ "location": "header", "shows": "all" }),
        ),
        ("post", "/menus/places".to_owned(), json!({ "location": "header" })),
        ("post", at("/change"), json!({ "name": "x" })),
        ("post", at("/publish"), json!({})),
        ("post", at("/undo"), json!({ "change": "x" })),
    ] {
        client.refused(method, &path, body, (422, "invalid")).await;
    }
    let late = json!({ "version": menu["version"], "items": [{ "id": front, "names": { "en": "Other" } }] });
    client.refused("post", &at("/change"), late, (409, "read_again")).await;
    client.sign_in(&office.person("author").await);
    client.refused("get", "/menus", json!({}), (403, "refused")).await;
    client.sign_in(&ada);
    client.ok("post", &at("/trash"), json!({})).await;
    client.ok("delete", &at(""), json!({})).await;
    client.refused("get", &at(""), json!({}), (404, "not_found")).await;

    let all = ENDPOINTS
        .iter()
        .filter(|one| matches!(one.operation, Operation::Menus(_)));
    let all: BTreeSet<_> = all.map(|endpoint| endpoint.name).collect();
    assert_eq!(*client.called.lock().unwrap(), all, "every endpoint is tried");
}

/// Every endpoint for content types, and what is wrong in each way.
#[laravel::test]
async fn a_content_type_lives_its_whole_life_over_the_api(app: Application) {
    let storage = LaravelStore::new();
    let office = Office::open(&storage).await;
    let ada = office.person("administrator").await;
    let client = Client::new(app);
    client.sign_in(&ada);
    let days = json!({ "type": "repeater", "label": "Days", "add_label": "Add a day", "fields": [
        { "type": "text", "label": "Where" },
        { "type": "rich_text", "label": "What we do" },
        { "type": "relation", "label": "See too", "to": "posts", "only": ["post"], "multiple": true },
    ] });
    let level = json!({ "type": "select", "label": "How hard", "choices": [{ "label": "Easy" }, { "label": "Hard" }] });
    let start = json!({ "label": "Trips", "edits": [
        { "do": "add_field", "field": days },
        { "do": "add_field", "field": level, "at": { "before": "days" } },
        { "do": "add_field", "field": { "type": "flexible_content", "label": "Parts" } },
    ] });
    let (status, made) = client.call("post", "/content-types", start).await;
    assert_eq!(
        (status, &made["name"], &made["is_new"]),
        (201, &json!("trips"), &json!(true))
    );
    assert_eq!(made["made"], json!(["days", "how_hard", "parts"]));
    assert_eq!(made["lacks"], json!([{ "field": "parts", "needs": "kinds" }]));
    assert_eq!(made["fields"][1]["add_label"], "Add a day");
    // What every type has for search engines is from no plugin.
    assert_eq!(made["from_plugins"], json!([]));
    let at = |rest: &str| format!("/content-types/trips{rest}");
    let seen = |json: &Json| json!({ "version": json["version"] });
    client
        .refused("post", &at("/publish"), seen(&made), (422, "invalid"))
        .await;
    // Every edit that there is. A kind of row has no type.
    let kind = json!({ "label": "Tip", "fields": [{ "type": "text", "label": "Says" }] });
    let was = json!({ "label": "Hard to do" });
    let edits = json!({ "edits": [
        { "do": "add_field", "field": kind, "at": { "end_of": "parts" } },
        { "do": "change_field", "field": "how_hard", "set": { "label": "Level", "help": "For most" }, "seen": was },
        { "do": "duplicate_field", "field": "days.where" },
        { "do": "move_field", "field": "parts", "at": { "start_of": null } },
        { "do": "set_type", "label": "Journeys", "hierarchical": false },
    ] });
    let changed = client.ok("post", &at("/change"), edits).await;
    assert_eq!(
        (&changed["name"], &changed["label"]),
        (&json!("trips"), &json!("Journeys"))
    );
    assert_eq!(changed["fields"][0]["layouts"][0]["fields"][0]["name"], "says");
    assert_eq!(
        changed["overwritten"],
        json!([{ "field": "level", "setting": "label", "was": "How hard" }])
    );
    let live = client.ok("post", &at("/publish"), seen(&changed)).await;
    assert_eq!((&live["live"], &live["has_changes"]), (&live["fields"], &json!(false)));
    let entry = json!({ "title": "One", "fields": { "level": "easy", "days": [{ "where": "Bergen" }] } });
    let entry = client.ok("post", "/content/trips", entry).await;

    let less = json!({ "edits": [{ "do": "remove_field", "field": "level" }] });
    let less = client.ok("post", &at("/change"), less).await;
    let effects = client.ok("get", &at("/effects"), json!({})).await;
    assert_eq!(
        effects["effects"],
        json!([{ "field": "level", "label": "Level", "entries": 1, "or_more": false }])
    );
    assert_eq!(less["taken_away"], json!(["level"]));
    let back = json!({ "edits": [{ "do": "bring_back", "field": "level" }] });
    client.ok("post", &at("/change"), back).await;
    let history = client.ok("get", &at("/history"), json!({})).await;
    assert_eq!(history["changes"][0]["did"]["added"], json!(["Level"]));
    let undone = json!({ "change": history["changes"][0]["change"] });
    let undone = client.ok("post", &at("/undo"), undone).await;
    assert_eq!(undone["taken_away"], json!(["level"]));
    client
        .refused("post", &at("/discard"), seen(&less), (409, "read_again"))
        .await;
    let whole = client.ok("post", &at("/discard"), seen(&undone)).await;
    assert_eq!(whole["fields"].as_array().unwrap().len(), 3);
    assert_eq!(client.ok("get", &at(""), json!({})).await["version"], whole["version"]);
    let types = client.ok("get", "/content-types", json!({})).await;
    assert_eq!(types["types"][2]["name"], "trips");

    for (path, body) in [
        ("/content-types".to_owned(), json!({ "edits": [] })),
        ("/content-types".to_owned(), json!({ "label": "x", "name": "x" })),
        ("/content-types".to_owned(), json!({ "label": " " })),
        (at("/change"), json!({ "edits": [{ "do": "paint" }] })),
        (
            at("/change"),
            json!({ "edits": [{ "do": "add_field", "field": { "type": "script" } }] }),
        ),
        (at("/change"), json!({ "edits": [], "version": 1 })),
        (at("/publish"), json!({})),
        (at("/undo"), json!({ "change": "x" })),
    ] {
        client.refused("post", &path, body, (422, "invalid")).await;
    }
    let gone = json!({ "edits": [{ "do": "remove_field", "field": "none" }] });
    client.refused("post", &at("/change"), gone, (409, "read_again")).await;
    client.refused("delete", &at(""), json!({}), (422, "invalid")).await;
    client
        .refused("get", "/content-types/none", json!({}), (404, "not_found"))
        .await;
    client.sign_in(&office.person("editor").await);
    client.refused("get", &at(""), json!({}), (403, "refused")).await;
    client
        .refused("get", "/content-types", json!({}), (403, "refused"))
        .await;
    client.sign_in(&ada);
    let id = entry["id"].as_str().unwrap();
    client.ok("post", &format!("/entries/{id}/trash"), json!({})).await;
    client.ok("delete", &format!("/entries/{id}"), json!({})).await;
    client.ok("delete", &at(""), json!({})).await;
    client.refused("get", &at(""), json!({}), (404, "not_found")).await;

    let is_ours = |one: &&Endpoint| {
        matches!(
            one.operation,
            Operation::Types(_) | Operation::Create | Operation::Trash | Operation::Delete
        )
    };
    let all: BTreeSet<_> = ENDPOINTS.iter().filter(is_ours).map(|endpoint| endpoint.name).collect();
    assert_eq!(*client.called.lock().unwrap(), all, "every endpoint is tried");
}

/// Every endpoint for icon sets, and what is wrong in each way.
#[laravel::test]
async fn an_icon_set_lives_its_whole_life_over_the_api(app: Application) {
    let storage = LaravelStore::new();
    let office = Office::open(&storage).await;
    let ada = office.person("editor").await;
    let client = Client::new(app);
    client.sign_in(&ada);
    let icons = json!([
        { "name": "bell", "svg": line() },
        { "name": "bad", "svg": svg("<script>x</script>") },
        { "name": "bell", "svg": gradient() },
    ]);
    let (status, made) = client
        .call("post", "/icon-sets", json!({ "name": "Signs", "icons": icons }))
        .await;
    assert_eq!((status, &made["set"]["count"]), (201, &json!(1)));
    let left_out = json!([{ "name": "bad", "why": "unsafe" }, { "name": "bell", "why": "same_name" }]);
    assert_eq!(made["left_out"], left_out);
    let id = made["set"]["id"].as_str().unwrap().to_owned();
    let at = |rest: &str| format!("/icon-sets/{id}{rest}");
    let more =
        json!({ "set": id, "icons": [{ "name": "bell", "svg": gradient() }, { "name": "Loaf", "svg": line() }] });
    let more = client.ok("post", "/icon-sets", more).await;
    assert_eq!((&more["changed"], &more["new"][0]["name"]), (&json!(1), &json!("Loaf")));
    let renamed = client.ok("post", &at("/rename"), json!({ "name": "Shop" })).await;
    let sets = client.ok("get", "/icon-sets", json!({})).await;
    assert_eq!(sets["sets"], json!([renamed]));
    let found = client.ok("get", &at("?find=be"), json!({})).await;
    assert_eq!(found["icons"].as_array().unwrap().len(), 1);
    let bell = found["icons"][0]["id"].clone();
    let items = json!([{ "address": "/a", "names": { "en": "A" }, "icon": bell }]);
    let menu = client
        .ok("post", "/menus", json!({ "name": "Main", "items": items }))
        .await;
    let uses = client.ok("get", &at("/uses"), json!({})).await;
    assert_eq!(
        uses,
        json!({ "entries": [], "menus": [{ "id": menu["id"], "name": "Main" }], "design": [], "others": 0 })
    );

    for (method, path, body) in [
        ("post", "/icon-sets".to_owned(), json!({ "name": "x" })),
        ("post", "/icon-sets".to_owned(), json!({ "icons": [] })),
        (
            "post",
            "/icon-sets".to_owned(),
            json!({ "name": "x", "set": id, "icons": [] }),
        ),
        (
            "post",
            "/icon-sets".to_owned(),
            json!({ "name": "x", "icons": [{ "name": "a" }] }),
        ),
        (
            "post",
            "/icon-sets".to_owned(),
            json!({ "name": "x", "icons": [{ "name": "a", "svg": "no" }] }),
        ),
        (
            "post",
            "/icon-sets".to_owned(),
            json!({ "name": "x", "icons": [], "more": 1 }),
        ),
        ("post", at("/rename"), json!({ "name": " " })),
        ("delete", at(""), json!({})),
        ("delete", at("?also_used=yes"), json!({})),
    ] {
        client.refused(method, &path, body, (422, "invalid")).await;
    }
    client.sign_in(&office.person("author").await);
    client.ok("get", &at(""), json!({})).await;
    client
        .refused("post", &at("/rename"), json!({ "name": "Mine" }), (403, "refused"))
        .await;
    client
        .refused("delete", &at("?also_used=true"), json!({}), (403, "refused"))
        .await;
    client.sign_in(&ada);
    client.ok("delete", &at("?also_used=true"), json!({})).await;
    client.refused("get", &at(""), json!({}), (404, "not_found")).await;

    let is_ours = |one: &&Endpoint| matches!(one.operation, Operation::Icons(_) | Operation::Menus(OnMenus::Create));
    let all: BTreeSet<_> = ENDPOINTS.iter().filter(is_ours).map(|endpoint| endpoint.name).collect();
    assert_eq!(*client.called.lock().unwrap(), all, "every endpoint is tried");
}

/// The same for a font: it's a part of the design from when it's brought.
#[laravel::test]
async fn a_font_lives_its_whole_life_over_the_api(app: Application) {
    let storage = LaravelStore::new();
    let office = Office::open(&storage).await;
    let ada = office.person("administrator").await;
    let client = Client::new(app);
    client.sign_in(&ada);
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../fonts/tests/files");
    let file = |name: &str| std::fs::read(format!("{folder}/{name}")).unwrap();
    for name in ["stair-400.ttf", "stair-500.woff"] {
        let (status, made) = client.send_file(&format!("/fonts?file={name}"), file(name)).await;
        assert_eq!((status, &made["font"]), (201, &json!("test-stair")), "{made}");
    }
    let (status, named) = client
        .send_file(
            "/fonts?file=x.woff2&name=Another%20Name&like=serif",
            file("block-400.woff2"),
        )
        .await;
    assert_eq!((status, &named["font"]), (201, &json!("another-name")), "{named}");
    let fonts = client.ok("get", "/fonts", json!({})).await;
    assert_eq!(fonts["fonts"], named["design"]["fonts"]);
    assert_eq!(
        (&fonts["fonts"][0]["like"], &fonts["fonts"][1]["name"]),
        (&json!("serif"), &json!("Test Stair"))
    );
    let change = json!({ "version": named["design"]["version"], "change": { "font": { "text": "test-stair" } } });
    client.ok("post", "/design", change).await;
    let uses = client.ok("get", "/fonts/test-stair/uses", json!({})).await;
    assert_eq!(
        uses,
        json!({ "entries": [], "menus": [], "design": ["font.text"], "others": 0 })
    );
    client
        .refused("delete", "/fonts/test-stair", json!({}), (422, "invalid"))
        .await;
    let one = fonts["fonts"][1]["files"][1]["id"].as_str().unwrap();
    let left = client
        .ok("delete", &format!("/fonts/test-stair?file={one}"), json!({}))
        .await;
    assert_eq!(left["fonts"][1]["files"].as_array().unwrap().len(), 1);
    let (status, wrong) = client.send_file("/fonts?file=x.ttf", b"no".to_vec()).await;
    assert_eq!((status, &wrong["error"]["code"]), (422, &json!("font")));
    client.sign_in(&office.person("editor").await);
    client.ok("get", "/fonts", json!({})).await;
    client
        .refused(
            "delete",
            "/fonts/test-stair?also_used=true",
            json!({}),
            (403, "refused"),
        )
        .await;
    client.sign_in(&ada);
    client.ok("delete", "/fonts/test-stair?also_used=true", json!({})).await;
    let all = ENDPOINTS
        .iter()
        .filter(|one| matches!(one.operation, Operation::Fonts(_)));
    let mut all: BTreeSet<_> = all.map(|endpoint| endpoint.name).collect();
    let changes = ENDPOINTS
        .iter()
        .find(|one| one.path == "/design" && one.method == Method::Post);
    all.extend(changes.map(|endpoint| endpoint.name));
    assert_eq!(*client.called.lock().unwrap(), all, "every endpoint is tried");
}

/// Each thing that can be wrong has an answer of its own, and changes nothing.
#[laravel::test]
async fn what_is_wrong_is_said(app: Application) -> laravel::Result<()> {
    let storage = LaravelStore::new();
    let office = Office::open(&storage).await;
    let (ada, reader) = (office.person("editor").await, office.person("subscriber").await);
    let entry = office.post(&ada, "Bread", &["text"]).await;
    let client = Client::new(app);
    let at = |rest: &str| format!("/entries/{}{rest}", entry.id);
    let version = entry.version.to_string();
    let before = storage.changes_after(Seq::START, 10_000).await?.len();

    client.sign_in(&reader);
    client.refused("get", &at(""), json!({}), (404, "not_found")).await;
    let refusal = client
        .refused("post", "/content/post", json!({ "title": "x" }), (403, "refused"))
        .await;
    assert_eq!(
        (&refusal["action"], &refusal["allowed"]),
        (&json!("create"), &json!(["find"]))
    );
    let tool = ai(&ada, "connection-1", Permissions::default());
    client.sign_in(&tool);
    let refusal = client.refused("delete", &at(""), json!({}), (403, "refused")).await;
    assert!(refusal["reason"].as_str().unwrap().contains("AI tools can't"));
    assert_eq!(
        refusal["allowed"],
        json!(["find", "read", "history", "preview", "create", "edit"])
    );
    let body = json!({ "version": version });
    client.refused("post", &at("/publish"), body, (403, "refused")).await;

    client.sign_in(&ada);
    for (method, path, body) in [
        ("get", "/content/post?limit=0".to_owned(), json!({})),
        ("get", "/content/post?limit=x".to_owned(), json!({})),
        ("get", "/content/post?colour=red".to_owned(), json!({})),
        ("get", "/content/post?limit=1&limit=2".to_owned(), json!({})),
        ("get", "/content/post?status=published".to_owned(), json!({})),
        ("get", "/content/post?after=x".to_owned(), json!({})),
        ("get", "/content/nothing".to_owned(), json!({})),
        ("get", at("?x=1"), json!({})),
        ("get", at("/compare?from=1"), json!({})),
        ("get", at("/compare?from=1&to=99"), json!({})),
        ("post", "/content/post".to_owned(), json!({ "titel": "x" })),
        ("post", "/content/post".to_owned(), json!([])),
        ("post", at("/publish"), json!({})),
        ("post", at("/publish"), json!({ "version": 1 })),
        ("post", at("/publish"), json!({ "version": "1", "force": true })),
        ("post", at("/trash"), json!({ "really": true })),
        ("post", at("/edits"), json!({ "version": version, "edits": [] })),
        (
            "post",
            at("/edits"),
            json!({ "version": version, "edits": [{ "do": "explode" }] }),
        ),
        ("post", at("/undo"), json!({ "change": "x" })),
        (
            "post",
            "/sessions/undo".to_owned(),
            json!({ "change": entry.id.to_string() }),
        ),
    ] {
        let error = client.refused(method, &path, body, (422, "invalid")).await;
        assert!(error["message"].as_str().unwrap().len() > 15, "{error}");
    }
    let fields = json!({ "title": "x", "fields": { "unknown": 1 } });
    let error = client.refused("post", "/content/post", fields, (422, "fields")).await;
    assert_eq!(error["fields"][0]["field"], "unknown");
    client.refused("get", "/entries/1", json!({}), (404, "not_found")).await;

    // A form on another site can't do anything, not even what needs nothing sent along.
    for ty in [
        "application/x-www-form-urlencoded",
        "text/plain",
        "multipart/form-data; boundary=x",
    ] {
        for (method, url) in addresses(&entry.id.to_string()) {
            let request = match method {
                Method::Get => continue,
                Method::Post => client.app.post(&url),
                Method::Delete => client.app.delete(&url),
            };
            let response = request.header("content-type", ty).body("").await;
            // The framework itself refuses a broken multipart body, where it reads one.
            let is_expected = match response.status().as_u16() {
                400 => ty.starts_with("multipart"),
                status => status == 415,
            };
            assert!(is_expected, "{url} {ty} {}", response.status());
        }
        let response = client
            .app
            .post(format!("/api/v1{}", at("")))
            .header("content-type", "application/x-www-form-urlencoded")
            .body("_method=DELETE")
            .await;
        assert!(response.status().is_client_error());
    }
    client.unreadable("{\"title\":", 400).await;
    assert_eq!(storage.changes_after(Seq::START, 10_000).await?.len(), before);
    Ok(())
}

/// The largest page fits through, and more is refused.
#[laravel::test]
async fn the_largest_page_fits(app: Application) -> laravel::Result<()> {
    let storage = LaravelStore::new();
    let office = Office::open(&storage).await;
    let ada = office.person("editor").await;
    let client = Client::new(app);
    client.sign_in(&ada);
    let page = |paragraphs: usize| {
        let text = "a".repeat(49_000);
        let paragraph = json!({ "type": "core/paragraph", "props": { "text": text } });
        json!({ "title": "Long", "content": { "root": vec![paragraph; paragraphs] } })
    };
    client.ok("post", "/content/post", page(42)).await;
    client
        .refused("post", "/content/post", page(60), (422, "invalid"))
        .await;
    let body = page(120).to_string();
    let request = client
        .app
        .post("/api/v1/content/post")
        .header("content-type", "application/json");
    assert_eq!(request.body(body).await.status().as_u16(), 413);
    Ok(())
}

/// The file with the documentation is what the code says.
#[test]
fn the_documentation_is_up_to_date() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/api/openapi.json");
    let now = serde_json::to_string_pretty(&document()).unwrap() + "\n";
    if std::env::var_os("UPDATE_API_DOCS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &now).unwrap();
    }
    let written = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(written == now, "run the command at the top of this file");
}

/// Each operation has one endpoint, with a name of its own, and what it refers to is there.
#[test]
fn the_documentation_holds_together() {
    let names: BTreeSet<_> = ENDPOINTS.iter().map(|endpoint| endpoint.name).collect();
    assert_eq!(names.len(), ENDPOINTS.len());
    for (index, endpoint) in ENDPOINTS.iter().enumerate() {
        let same = |other: &Operation| *other == endpoint.operation;
        assert!(
            !ENDPOINTS[..index].iter().any(|other| same(&other.operation)),
            "{}",
            endpoint.name
        );
    }
    fn refers(json: &Json, found: &mut Vec<String>) {
        match json {
            Json::Object(members) => {
                found.extend(members.get("$ref").and_then(Json::as_str).map(str::to_owned));
                members.values().for_each(|member| refers(member, found));
            }
            Json::Array(items) => items.iter().for_each(|item| refers(item, found)),
            _ => {}
        }
    }
    let document = document();
    let mut found = Vec::new();
    refers(&document, &mut found);
    let used: BTreeSet<&str> = found.iter().map(|name| name.rsplit('/').next().unwrap()).collect();
    let schemas = document["components"]["schemas"].as_object().unwrap();
    assert_eq!(used, schemas.keys().map(String::as_str).collect());
}
