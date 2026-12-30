//! The tools that an open page of the dashboard offers to an AI in the browser (record 0005, decision 39a), and those for building a
//! page, which connected tools have too.

use laravel::db;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::{Value, json};

use crate::mcp::let_ai_publish;
use crate::support::*;
use crate::tool::*;

/// A page that somebody has open, as its script asks the site.
struct Page<'a, 'b> {
    browser: &'b mut Browser<'a>,
    person: String,
}

impl<'a, 'b> Page<'a, 'b> {
    async fn new(browser: &'b mut Browser<'a>, email: &str) -> Self {
        let person = id_of(browser.app, email).await.to_string();
        Self { browser, person }
    }

    async fn offered(&mut self, what: &str) -> Vec<Value> {
        let request = self.browser.app.get(format!("/dashboard/tools?{what}"));
        let request = request
            .header("sec-fetch-site", "same-origin")
            .header("x-person", &self.person);
        let response = self.browser.send(request).await;
        response.assert_ok();
        response.json()["tools"].as_array().unwrap().clone()
    }

    async fn names(&mut self, what: &str) -> Vec<String> {
        let tools = self.offered(what).await;
        tools
            .iter()
            .map(|tool| tool["name"].as_str().unwrap().to_owned())
            .collect()
    }

    async fn send(&mut self, name: &str, body: Value) -> TestResponse {
        let request = self.browser.app.post(format!("/dashboard/tools/{name}")).json(body);
        let request = request
            .header("sec-fetch-site", "same-origin")
            .header("x-person", &self.person);
        self.browser.send(request).await
    }

    async fn call(&mut self, name: &str, arguments: Value) -> Value {
        let response = self.send(name, json!({ "arguments": arguments })).await;
        response.assert_ok();
        response.json()
    }
}

fn has(names: &[String], name: &str) -> bool {
    names.iter().any(|one| one == name)
}

#[laravel::test]
async fn a_page_offers_what_belongs_there_and_what_the_person_may(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    let mut per = invited(&mut ann, ("Per Writer", "per@example.com"), "contributor").await;
    let entry = ann.write("page", "Bread", "Rye").await;
    let at = format!("on=entry&entry={}", entry["id"].as_str().unwrap());

    let mut page = Page::new(&mut ann, ANN.1).await;
    let names = page.names(&at).await;
    for name in [
        "get_content",
        "edit_content",
        "write_page",
        "check_page",
        "trash_content",
        "get_design",
    ] {
        assert!(has(&names, name), "{name} isn't in {names:?}");
    }
    // This site doesn't let AI tools publish, and the last two give out addresses that work without signing in.
    for name in ["publish_content", "get_preview", "get_upload_address"] {
        assert!(!has(&names, name), "{name}");
    }
    assert!(has(&page.names("on=menus").await, "save_menu"));
    assert!(has(&page.names("on=types").await, "change_content_type"));
    assert!(has(&page.names("on=media").await, "trash_picture"));

    let mut page = Page::new(&mut per, "per@example.com").await;
    let names = page.names("on=content").await;
    assert!(
        has(&names, "create_content") && !has(&names, "create_content_type"),
        "{names:?}"
    );
    assert!(!has(&page.names(&at).await, "edit_content"));
    assert!(page.names("on=menus").await.iter().all(|name| name != "save_menu"));
    assert!(page.names("on=types").await.is_empty());
    // What isn't offered is refused too.
    let version = &entry["version"];
    let edits = json!([{ "do": "set_title", "title": "Mine" }]);
    let said = page
        .call(
            "edit_content",
            json!({ "id": entry["id"], "version": version, "edits": edits }),
        )
        .await;
    assert_eq!(said["failed"], true, "{said}");
    let said = page
        .send(
            "trash_content",
            json!({ "arguments": { "id": entry["id"] }, "agreed": true }),
        )
        .await;
    assert_eq!(said.json()["failed"], true);
}

/// The hints say what a tool does, and an answer is short.
#[laravel::test]
async fn a_tool_is_told_about_for_browsers(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    let entry = ann.write("page", "Bread", &"Rye and wheat. ".repeat(300)).await;
    let id = entry["id"].as_str().unwrap().to_owned();
    let mut page = Page::new(&mut ann, ANN.1).await;
    let tools = page.offered(&format!("on=entry&entry={id}")).await;
    for tool in &tools {
        let length = |at: &str| {
            tool.pointer(at)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .chars()
                .count()
        };
        assert!(
            length("/name") <= 30 && length("/description") <= 500,
            "{}",
            tool["name"]
        );
        for (name, setting) in tool["inputSchema"]["properties"].as_object().unwrap() {
            let count = setting["description"].as_str().unwrap_or_default().chars().count();
            assert!(count <= 150, "{} {name}: {count}", tool["name"]);
        }
    }
    let hints = |name: &str| tools.iter().find(|tool| tool["name"] == name).unwrap()["annotations"].clone();
    let expected = |reads, asks, others| json!({ "readOnlyHint": reads, "consequentialHint": asks, "untrustedContentHint": others });
    assert_eq!(hints("get_content"), expected(true, false, true));
    assert_eq!(hints("trash_content"), expected(false, true, true));
    assert_eq!(hints("list_elements"), expected(true, false, false));

    let said = page.call("get_content", json!({ "id": id, "view": "text" })).await;
    let parts = said["answer"]["of"].as_u64().unwrap();
    let mut whole = String::new();
    for part in 1..=parts {
        let said = page
            .call("get_content", json!({ "id": id, "view": "text", "part": part }))
            .await;
        let text = said["answer"]["text"].as_str().unwrap();
        assert!(text.chars().count() <= 1_500);
        whole.push_str(text);
    }
    assert!(whole.contains(&"Rye and wheat. ".repeat(200)));
}

#[laravel::test]
async fn only_our_own_page_calls_them_and_only_for_who_is_there(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    invited(&mut ann, ("Per Writer", "per@example.com"), "editor").await;
    let me = id_of(&app, ANN.1).await.to_string();
    let per = id_of(&app, "per@example.com").await.to_string();
    let body = || json!({ "arguments": { "type": "page", "title": "Forged" } });
    let make = || app.post("/dashboard/tools/create_content").json(body());
    for from in ["cross-site", "same-site", "none", ""] {
        let answer = ann
            .send(make().header("x-person", &me).header("sec-fetch-site", from))
            .await;
        assert_eq!(answer.status(), 403, "{from}");
    }
    let mine = |request: TestRequest| request.header("sec-fetch-site", "same-origin");
    assert_eq!(ann.send(mine(make()).header("x-person", &per)).await.status(), 409);
    assert_eq!(ann.send(mine(make())).await.status(), 409);
    let form = app
        .post("/dashboard/tools/create_content")
        .header("content-type", "text/plain")
        .body(body().to_string());
    assert_eq!(ann.send(mine(form).header("x-person", &me)).await.status(), 415);
    let mut nobody = Browser::new(&app).await;
    assert_eq!(nobody.send(mine(make()).header("x-person", &me)).await.status(), 401);
    assert_eq!(count("posts").await, 0);
    let mut page = Page::new(&mut ann, ANN.1).await;
    for name in ["get_preview", "get_upload_address", "add_user"] {
        assert_eq!(page.send(name, json!({})).await.status(), 404, "{name}");
    }
    // No page about people, connections, updates or how somebody gets in has any.
    for path in [
        "/dashboard/users",
        "/dashboard/settings/connections",
        "/dashboard/profile",
        "/dashboard/log",
    ] {
        ann.get(path).await.assert_ok().assert_dont_see("data-tools");
    }
    ann.get("/dashboard/content/page")
        .await
        .assert_see("data-tools=\"content\"");
}

#[laravel::test]
async fn what_is_not_in_a_draft_is_asked_about_first(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    let entry = ann.write("page", "Bread", "Rye").await;
    let (id, version) = (entry["id"].clone(), entry["version"].clone());
    let publish = || json!({ "id": id, "version": version });
    let mut page = Page::new(&mut ann, ANN.1).await;
    // Nobody is asked for something that would be refused, also when the page says that they agreed.
    let said = page.call("publish_content", publish()).await;
    assert_eq!((&said["failed"], &said["asks"]), (&json!(true), &Value::Null));
    let said = page
        .send("publish_content", json!({ "arguments": publish(), "agreed": true }))
        .await
        .json();
    assert_eq!(said["failed"], true);

    let_ai_publish(&mut ann).await;
    let mut page = Page::new(&mut ann, ANN.1).await;
    assert!(has(
        &page.names(&format!("on=entry&entry={}", id.as_str().unwrap())).await,
        "publish_content"
    ));
    let said = page.call("publish_content", publish()).await;
    assert_eq!(said["asks"]["title"], "Publish “Bread”?");
    assert_eq!(said["asks"]["no"], "No");
    app.get("/bread").await.assert_not_found();
    let said = page
        .send("publish_content", json!({ "arguments": publish(), "agreed": true }))
        .await
        .json();
    assert_eq!(said["failed"], false, "{said}");
    app.get("/bread").await.assert_see("Rye");
    let said = page.call("trash_content", json!({ "id": id })).await;
    assert!(
        said["asks"]["text"].as_str().unwrap().contains("Visitors can’t see it"),
        "{said}"
    );
    app.get("/bread").await.assert_ok();
}

/// A change of the open page is worked out and not made. The page makes it, and says that a tool did.
#[laravel::test]
async fn a_change_of_the_open_page_is_made_by_the_page(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    let entry = ann.write("page", "Bread", "Rye").await;
    let (id, version) = (entry["id"].as_str().unwrap().to_owned(), entry["version"].clone());
    let block = entry["content"]["root"][0]["id"].clone();
    let edits = json!([{ "do": "replace_text", "block": block, "text": "Wheat" }]);
    let mut page = Page::new(&mut ann, ANN.1).await;
    let arguments = json!({ "id": id, "version": version, "edits": edits });
    let said = page
        .send("edit_content", json!({ "arguments": arguments, "open": true }))
        .await
        .json();
    assert_eq!(said["plan"]["before"], version);
    assert_eq!(said["plan"]["entry"]["content"]["root"][0]["props"]["text"], "Wheat");
    let now = page.call("get_content", json!({ "id": id })).await;
    assert_eq!(
        (&now["answer"]["version"], &now["answer"]["outline"][0]["text"]),
        (&version, &json!("Rye"))
    );

    let save = json!({ "window": INVENTED, "number": 1, "seen": { "elements": [entry["content"]["root"][0]] }, "by_ai": true });
    let made = ann
        .api(
            &format!("/entries/{id}/edits"),
            json!({ "version": version, "edits": edits, "save": save }),
        )
        .await;
    // The same one once more is the same one.
    let again = ann
        .api(
            &format!("/entries/{id}/edits"),
            json!({ "version": version, "edits": edits, "save": save }),
        )
        .await;
    assert_eq!(made["entry"]["version"], again["entry"]["version"]);
    ann.get(&format!("/dashboard/entries/{id}/history"))
        .await
        .assert_see("Tool in the browser")
        .assert_see("Ann Berg");
    ann.get("/dashboard/log").await.assert_see("Tool in the browser");
    let answer = ann
        .send(
            app.get(format!("/api/v1/entries/{id}/marks"))
                .header("sec-fetch-site", "same-origin"),
        )
        .await;
    let marks: Value = answer.json();
    assert_eq!(marks["marks"][0]["by"][0]["kind"], "mcp_client", "{marks}");
}

const INVENTED: &str = "0197a000-0000-4000-8000-000000000000";

/// A tool finds the setting, and visitors get the section once there's something in its list.
#[laravel::test]
async fn a_tool_lets_a_section_hide_while_its_list_is_empty(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    let page = ann.write("page", "Bread", "Rye").await;
    let claude = Tool::connect(&mut ann, &USUAL).await;
    let list = claude.call("list_elements", json!({ "element": "entries" })).await;
    assert!(list.to_string().contains("hide-section"), "{list}");
    let text = "<paragraph>We bake</paragraph>\n<section><heading level=\"2\">Read more</heading>\
                <entries hide-section><heading level=\"3\" from.text=\"{entry.title}\"/></entries></section>";
    let written = json!({ "id": page["id"], "version": page["version"], "text": text });
    claude.call("write_page", written).await;
    let page = claude
        .call("get_content", json!({ "id": page["id"], "view": "text" }))
        .await;
    assert!(page["text"].as_str().unwrap().contains("hide-section"), "{page}");
    ann.act(&page, "publish").await;
    app.get("/bread")
        .await
        .assert_see("We bake")
        .assert_dont_see("Read more</h2>");
    let post = ann.write("post", "Oats", "All about oats").await;
    ann.act(&post, "publish").await;
    app.get("/bread").await.assert_see("Read more</h2>").assert_see("Oats");
}

/// The tools for building, over an ordinary connection.
#[laravel::test]
async fn a_tool_writes_a_page_as_text_and_checks_it(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    let page = ann.write("page", "Bread", "Rye").await;
    let id = &page["id"];
    let claude = Tool::connect(&mut ann, &USUAL).await;
    let elements = claude.call("list_elements", json!({})).await;
    assert!(
        elements["elements"]
            .as_array()
            .unwrap()
            .iter()
            .any(|one| one["name"] == "button")
    );
    let button = claude.call("list_elements", json!({ "element": "button" })).await;
    assert!(button["example"].as_str().unwrap().contains("<button"), "{button}");
    let design = claude.call("get_design", json!({})).await;
    assert!(design["tokens"]["color"].is_object(), "{design}");
    let got = claude.call("get_content", json!({ "id": id, "view": "text" })).await;
    // Each section that is made already is one that a tool may use as it is.
    for section in design["ready_sections"].as_array().unwrap() {
        let ready = claude.call("get_design", json!({ "section": section })).await;
        let arguments = json!({ "id": id, "version": page["version"], "text": ready["text"], "try": true });
        claude.call("write_page", arguments).await;
    }
    let welcome = claude.call("get_design", json!({ "section": "welcome" })).await;
    let text = format!(
        "{}\n{}",
        got["text"].as_str().unwrap(),
        welcome["text"].as_str().unwrap()
    );
    let write =
        |text: &str, only_try: bool| json!({ "id": id, "version": page["version"], "text": text, "try": only_try });
    let tried = claude.call("write_page", write(&text, true)).await;
    assert!(!tried["inserted"].as_array().unwrap().is_empty(), "{tried}");
    let same = claude.call("get_content", json!({ "id": id })).await;
    assert_eq!(same["version"], page["version"]);
    let wrong = claude
        .try_call("write_page", write("<paragraph>One</paragraph>\n<nothing/>", false))
        .await
        .unwrap_err();
    assert!(wrong.to_string().contains("line 2"), "{wrong}");
    claude.call("write_page", write(&text, false)).await;
    let now = claude.call("get_content", json!({ "id": id })).await;
    // What stays keeps its id.
    assert_eq!(now["outline"][0]["id"], page["content"]["root"][0]["id"]);
    let skips = "<heading level=\"2\">One</heading>\n<heading level=\"4\">Two</heading>\n<paragraph></paragraph>";
    let written = json!({ "id": id, "version": now["version"], "text": skips });
    claude.call("write_page", written).await;
    let checked = claude.call("check_page", json!({ "id": id })).await;
    let about: Vec<_> = checked["advice"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|one| one["about"].as_str())
        .collect();
    assert!(about.contains(&"headings"), "{checked}");

    // On a Norwegian site, what a tool puts in is Norwegian too.
    let main = db::table("options").filter(db::col("name").eq("main_language"));
    main.update(db::values! { value: "\"nb\"" }).await.unwrap();
    let button = claude.call("list_elements", json!({ "element": "button" })).await;
    assert!(
        button["example"].as_str().unwrap().contains("Bestill en kake"),
        "{button}"
    );
}

/// Whoever may change the design may let a tool in their browser work on the template that they have open, and nobody else.
#[laravel::test]
async fn a_page_with_a_template_offers_the_same_tools(app: Application) {
    shelf(&app);
    let mut ann = ann(&app).await;
    let mut eva = invited(&mut ann, ("Eva Editor", "eva@example.com"), "editor").await;
    let header = json!({ "title": "Header", "fields": { "part": "header" }, "content": { "root": [] } });
    let header = ann.api("/content/_template", header).await;
    let at = format!("on=entry&entry={}", header["id"].as_str().unwrap());
    let mut page = Page::new(&mut ann, ANN.1).await;
    let names = page.names(&at).await;
    for name in ["edit_content", "write_page", "check_page", "get_design"] {
        assert!(has(&names, name), "{name} isn't in {names:?}");
    }
    let said = page.call("get_site", json!({})).await;
    assert!(said.to_string().contains("_template"), "{said}");
    let mut page = Page::new(&mut eva, "eva@example.com").await;
    assert!(!has(&page.names(&at).await, "edit_content"));
    let said = page.call("get_content", json!({ "id": header["id"] })).await;
    assert_eq!(said["failed"], true, "{said}");
}
