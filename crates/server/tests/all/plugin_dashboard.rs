//! Pages of plugins in the dashboard (record 0018, Decision 40): the site draws what they say, for those who may see it.
//! The plugin is the one in `crates/plugin-host/tests/plugin`: its page shows what stands after the `?`.

use app::plugins::change::Wish;
use form_urlencoded::Serializer;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use super::plugins::{World, asking, change, install, manifest};
use super::support::*;

const PAGE: &str = "/dashboard/plugins/shop/pages/orders";

fn shop() -> Value {
    let mut all = manifest("shop", "1.0.0", &["send-email:to"]);
    let asked = json!({ "language": "en", "query": {} });
    all["functions"] = json!({ "page": { "example": asked }, "act": { "example": { "language": "en", "row": null } } });
    all["settings"] = json!([{ "key": "to", "label": "Email", "kind": "text" }]);
    all["pages"] = json!([
        { "key": "orders", "name": { "en": "Orders", "nb": "Bestillinger" }, "icon": "inbox", "function": "page",
          "actions": { "delete": "act", "save": "act" } },
        { "key": "ideas", "name": "Ideas", "icon": "no-such", "function": "page", "needs": "edit_posts" },
    ]);
    all
}

fn at(key: &str, value: &Value) -> String {
    let query = Serializer::new(String::new())
        .append_pair(key, &value.to_string())
        .finish();
    format!("{PAGE}?{query}")
}

fn all_of_it() -> Value {
    let button = json!({ "text": "Delete", "action": "delete", "row": "7", "confirm": "It can’t be undone." });
    json!({ "title": "All <b>", "parts": [
        { "tabs": [
            { "text": "All", "number": 12, "is_here": true }, { "text": "On hold", "query": { "status": "on-hold" }, "number": 0 },
        ] },
        { "heading": "New ones" },
        { "text": "Nobody has seen these." },
        { "numbers": [{ "label": "Today", "number": 12 }] },
        { "facts": [{ "label": "From", "text": "<script>alert(1)</script>" }] },
        { "table": {
            "name": "Orders", "columns": ["From", "When"], "empty": "None yet", "older": { "text": "Older ones", "after": "9" },
            "rows": [{ "cells": ["Bo", { "time": 1_800_000_000_000_i64 }], "opens": "7", "buttons": [button] }],
        } },
        { "table": { "name": "Lost", "columns": ["From"], "empty": "None are lost", "rows": [] } },
        { "form": { "action": "save", "button": "Save it", "row": "7", "fields": [
            { "key": "note", "label": "Note", "kind": "long_text", "value": "Call him", "help": "Only you see it" },
            { "key": "who", "label": "Email", "kind": "email", "required": true },
            { "key": "done", "label": "Done", "kind": "switch", "value": "yes" },
            { "key": "size", "label": "Size", "kind": "choice", "choices": [["s", "Small"], ["l", "Large"]], "value": "l" },
            { "key": "left", "label": "Left", "kind": "number", "value": "5" },
        ] } },
        { "table": {
            "name": "To send", "columns": ["Number", "State"], "empty": "None",
            "rows": [{ "cells": ["1001", { "state": "On hold", "is": "begun" }], "opens": "41" }],
            "picks": [{ "text": "Mark as sent", "action": "save" }],
            "filter": { "button": "Find", "query": { "status": "on-hold" }, "fields": [
                { "key": "search", "label": "Find an order", "value": "10" }, { "key": "from", "label": "From", "kind": "date" },
            ] },
        } },
        { "buttons": [{ "text": "Look again", "action": "save" }] },
        { "link": { "text": "All orders" } },
    ] })
}

#[laravel::test]
async fn a_page_of_a_plugin_is_drawn_by_the_site(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let mut ann = ann(&app).await;
    ann.get("/dashboard").await.assert_dont_see("Orders");
    install(&app, &world.ours(&shop(), asking())).await.unwrap();

    // In the menu, with a drawing of the site's.
    let html = ann.get("/dashboard").await.text();
    assert!(html.contains(&format!("href=\"{PAGE}\"")), "{html}");
    let plain = ann.get(PAGE).await;
    plain.assert_ok().assert_see("<h1>Orders</h1>");
    assert!(
        plain.text().contains("&quot;language&quot;:&quot;en&quot;"),
        "{}",
        plain.text()
    );

    let page = ann.get(&at("show", &all_of_it())).await;
    page.assert_ok();
    let html = page.text();
    let main = html.split("<main").nth(1).unwrap();
    for part in [
        "<h1>All &lt;b&gt;</h1>",
        "<h2>New ones</h2>",
        "<p>Nobody has seen these.</p>",
        "<dt>Today</dt><dd>12</dd>",
        "<dt>From</dt><dd>&lt;script&gt;",
        "<caption class=\"hide\">Orders</caption>",
        "<th scope=\"col\" class=\"cell-title\">From</th>",
        "pages/orders?row=7\">Bo</a>",
        "<time",
        "Older ones</a>",
        "<p class=\"help\">None are lost</p>",
        "role=\"alertdialog\"",
        "It can’t be undone.",
        "name=\"row\" value=\"7\"",
        "name=\"do-note\"",
        ">Call him</textarea>",
        "Only you see it",
        "type=\"email\"",
        "name=\"do-done\" value=\"yes\" checked",
        "<option value=\"l\" selected>Large</option>",
        "Look again</button>",
        "href=\"/dashboard/plugins/shop/pages/orders\">All orders</a>",
        "pages/orders\" aria-current=\"page\">All <small>12</small></a>",
        "pages/orders?status=on-hold\">On hold <small>0</small></a>",
        "name=\"was-left\" value=\"5\"",
        "<span class=\"status status-changed\">On hold</span>",
        "name=\"pick\" value=\"41\" data-row",
        "<button class=\"button button-line\" name=\"action\" value=\"save\">Mark as sent</button>",
        "<input type=\"hidden\" name=\"status\" value=\"on-hold\">",
        "type=\"search\" name=\"search\" maxlength=\"200\" value=\"10\"",
    ] {
        assert!(main.contains(part), "{part}: {main}");
    }
    assert!(!main.contains("<script>alert"), "{main}");

    // What it can't draw is a page that says so, and never half of it.
    let many = vec![json!({ "text": "x" }); 51];
    for bad in [
        json!({ "parts": [{ "html": "<b>x</b>" }] }),
        json!({ "parts": [], "script": "x" }),
        json!({ "parts": many }),
        json!({ "parts": [{ "text": "x".repeat(10_001) }] }),
        json!({ "parts": [{ "buttons": [{ "text": "Go", "action": "other" }] }] }),
        json!({ "parts": [{ "buttons": [{ "text": " ", "action": "save" }] }] }),
        json!({ "parts": [{ "table": { "name": "x", "columns": ["a"], "empty": "", "rows": [{ "cells": ["a", "b"] }] } }] }),
        json!({ "parts": [{ "form": { "action": "save", "button": "x", "fields": [{ "key": "A b", "label": "x" }] } }] }),
        json!({ "parts": [{ "form": { "action": "save", "button": "x", "fields": [
            { "key": "a", "label": "x", "kind": "choice" },
        ] } }] }),
        json!("nothing"),
    ] {
        let page = ann.get(&at("show", &bad)).await;
        assert_eq!(page.status().as_u16(), 503, "{bad}");
        page.assert_see("This page can’t be shown right now");
    }

    // Whoever only looks changes nothing.
    let letter = json!({ "ask": "email", "letter": { "to": "to", "subject": "Hi", "text": "Hi" } });
    let page = ann.get(&at("question", &letter)).await;
    assert_eq!(page.status().as_u16(), 503);
    let now = ann.get(&at("question", &json!({ "ask": "now" }))).await;
    now.assert_ok();

    // In the language of the person, and gone with the plugin.
    ann.post("/dashboard/profile/look", &[("language", "nb"), ("theme", "dark")])
        .await;
    let page = ann.get("/dashboard").await.text();
    assert!(page.contains("Bestillinger"), "{page}");
    change(&app, Wish::Off("shop".into())).await.unwrap();
    ann.get(PAGE).await.assert_not_found();
    ann.get("/dashboard").await.assert_dont_see("Bestillinger");
}

#[laravel::test]
async fn a_button_and_a_form_reach_the_plugin(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    install(&app, &world.ours(&shop(), asking())).await.unwrap();
    let mut ann = ann(&app).await;
    let page = at("show", &all_of_it());

    // It gets what was typed, and says what came of it.
    let typed = [
        ("action", "save"),
        ("row", "7"),
        ("do-note", "Hi"),
        ("do-done", "no"),
        ("do-done", "yes"),
        ("was-left", "5"),
        ("pick", "41"),
        ("other", "x"),
    ];
    let done = ann.post(&page, &typed).await;
    done.assert_redirect_to(&page);
    let html = ann.follow(&done).await.text();
    let said = html.replace("&quot;", "\"");
    assert!(
        said.contains(
            r#"{"language":"en","row":"7","values":{"done":"yes","note":"Hi"},"seen":{"left":"5"},"picked":["41"]}"#
        ),
        "{html}"
    );

    let act = async |ann: &mut Browser<'_>, outcome: Value, more: &[(&str, &str)]| {
        let outcome = outcome.to_string();
        let form = [&[("action", "save"), ("do-outcome", outcome.as_str())], more].concat();
        ann.post(&page, &form).await
    };
    let gone = json!({ "says": "It’s gone", "goes_to": {} });
    let done = act(&mut ann, gone, &[]).await;
    done.assert_redirect_to(PAGE);
    ann.follow(&done).await.assert_see("It’s gone");
    let next = act(&mut ann, json!({ "goes_to": { "after": "a&b" } }), &[]).await;
    next.assert_redirect_to(format!("{PAGE}?after=a%26b"));

    // What is wrong is said at its field, and nothing that was typed is lost.
    let wrong = json!({ "wrong": { "who": "That’s no address" } });
    let again = act(&mut ann, wrong, &[("row", "7"), ("do-who", "bo@"), ("do-note", "Mine")]).await;
    assert_eq!(again.status().as_u16(), 422);
    let html = again.text();
    for part in [
        "That’s no address",
        "value=\"bo@\"",
        ">Mine</textarea>",
        "aria-invalid=\"true\"",
    ] {
        assert!(html.contains(part), "{part}: {html}");
    }

    // A plugin that fails has done nothing that the page knows of. An action that isn't there is no page.
    let failed = act(&mut ann, json!({ "says": 5 }), &[]).await;
    ann.follow(&failed).await.assert_see("The plugin couldn’t do that");
    let other = ann.post(&page, &[("action", "other")]).await;
    other.assert_not_found();
    let site = app
        .post(PAGE)
        .form([("action", "save")])
        .header("sec-fetch-site", "cross-site");
    assert_eq!(ann.send(site).await.status().as_u16(), 403);
}

#[laravel::test]
async fn a_page_is_only_for_those_with_its_right(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    install(&app, &world.ours(&shop(), asking())).await.unwrap();
    let mut ann = ann(&app).await;
    let mut bo = invited(&mut ann, BO, "author").await;
    let menu = bo.get("/dashboard").await.text();
    assert!(menu.contains("Ideas") && !menu.contains("Orders"), "{menu}");
    bo.get("/dashboard/plugins/shop/pages/ideas").await.assert_ok();
    for answer in [bo.get(PAGE).await, bo.post(PAGE, &[("action", "delete")]).await] {
        assert_eq!(answer.status().as_u16(), 403);
    }
    let mut nobody = Browser::new(&app).await;
    assert_eq!(nobody.get(PAGE).await.status().as_u16(), 303);
    assert_eq!(nobody.post(PAGE, &[("action", "delete")]).await.status().as_u16(), 303);
    ann.get("/dashboard/plugins/shop/pages/none").await.assert_not_found();
}
