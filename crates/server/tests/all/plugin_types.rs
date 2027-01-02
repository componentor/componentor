//! The content types that plugins bring (record 0019, Decision 29): they come and stay, their entries are as all others, and
//! what the plugin keeps about one is written with it or not at all.

use std::collections::BTreeSet;

use app::changes;
use app::plugins::change::{No, Wish, clean_up};
use app::plugins::settings::{self, Typed};
use aws_lc_rs::hmac;
use base64::prelude::*;
use componentor_accounts::testing::copies::with_two_copies;
use componentor_core::Actor;
use componentor_core::content::language::{self, Language};
use componentor_core::ports::Storage as _;
use componentor_plugin_host::limits::Purpose;
use componentor_store_laravel::LaravelStore;
use laravel::db::{self, col};
use laravel::prelude::*;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use super::plugins::{World, asking, change, install, manifest, now, plugins};
use super::support::*;
use super::tool::{Tool, USUAL, shelf};
use super::web::{Internet, Says};

/// A plugin with products, each with a price that it keeps in a table.
fn shop(slug: &str) -> Value {
    let mut all = manifest(slug, "1.0.0", &["write-entries:ware"]);
    all["functions"] = json!({ "tool": { "example": {} }, "keep price": { "example": {
        "group": "0", "type": "ware", "language": "en",
        "after": [{ "id": "0", "language": "en", "title": "Bread", "slug": "bread", "parent": null, "published_at": 0,
                    "fields": { "price": 1 } }],
    } }, "page": { "example": { "language": "en" } }, "act": { "example": { "language": "en", "row": null } } });
    all["tables"] = json!({ "prices": {
        "columns": { "product": { "kind": "text", "required": true }, "price": { "kind": "number" },
                     "languages": { "kind": "number" } },
        "unique": [["product"]],
    } });
    let input = json!({ "question": { "type": "string" } });
    all["tools"] = json!({ "do": { "description": "Does it.", "function": "tool", "changes": true, "input": input } });
    all["types"] = json!({ "ware": {
        "name": { "en": "Wares", "nb": "Varer" }, "icon": "package", "saves": "keep price",
        "fields": [
            { "name": "price", "type": "number", "label": { "en": "Price", "nb": "Pris" }, "same_in_every_language": true },
            { "name": "color", "type": "text", "label": { "en": "Color", "nb": "Farge" } },
        ],
        "panel": { "name": { "en": "Stock", "nb": "Lager" }, "function": "page", "actions": { "do": "act" } },
        "page": [{ "type": "core/content" }, { "type": "core/paragraph", "props": { "text": "Ask us in the stall" } }],
        "sections": [{ "key": "sale", "name": { "en": "Sale", "nb": "Salg" }, "fields": ["price"] }],
    } });
    all
}

/// The price that the plugin has, and in how many languages it's for sale.
async fn kept() -> Vec<(i64, i64)> {
    let table: String = db::table("package_tables").value("real_name").await.unwrap().unwrap();
    db::table(table.as_str())
        .order_by("price")
        .select(["price", "languages"])
        .get()
        .await
        .unwrap()
}

/// Change the draft, and give the entry as it is then.
async fn edit(ann: &mut Browser<'_>, entry: &Value, edits: Value) -> Value {
    let id = entry["id"].as_str().unwrap();
    let edits = json!({ "version": entry["version"], "edits": edits });
    ann.api(&format!("/entries/{id}/edits"), edits).await["entry"].clone()
}

fn price(price: i64) -> Value {
    json!([{ "do": "set_field", "field": "price", "value": price }])
}

async fn try_to_publish(ann: &mut Browser<'_>, entry: &Value) -> String {
    let id = entry["id"].as_str().unwrap();
    let version = json!({ "version": entry["version"] });
    let (status, no) = ann.try_api(&format!("/entries/{id}/publish"), version).await;
    assert_eq!((status, no["error"]["code"].as_str()), (422, Some("stopped")), "{no}");
    no.to_string()
}

/// It has a database of its own, because some of them commit when a table is made.
#[laravel::test]
async fn entries_of_a_plugin_are_as_all_others_and_its_rows_go_with_them(_app: Application) -> laravel::Result<()> {
    with_two_copies(app::configure, env!("CARGO_MANIFEST_DIR"), async |app, _| {
        app.scope(|| entries(app)).await;
    })
    .await
}

async fn entries(app: &Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let mut ann = ann(app).await;
    // The site has something else with the name.
    let page = ann.write("page", "Ware", "Ours").await;
    ann.act(&page, "publish").await;
    let no = install(app, &world.ours(&shop("stall"), asking())).await.unwrap_err();
    let No::Failed(why) = no else { panic!("{no:?}") };
    assert_eq!(why.what, "types");
    assert!(why.detail.contains("a page has this address"), "{}", why.detail);
    assert_eq!((count("post_types").await, count("installed_packages").await), (0, 0));
    let row = db::table("posts").filter(col("slug").eq("ware"));
    row.update(db::values! { slug: "ours" }).await.unwrap();
    install(app, &world.ours(&shop("stall"), asking())).await.unwrap();

    ann.post("/dashboard/profile/look", &[("language", "nb"), ("theme", "")])
        .await;
    ann.get("/dashboard").await.assert_see(">Varer<");
    let ware = ann.write("ware", "Bread", "Rye").await;
    let id = ware["id"].as_str().unwrap().to_owned();
    let page = ann.get(&format!("/dashboard/entries/{id}")).await;
    page.assert_ok()
        .assert_see("<summary>Salg</summary>")
        .assert_see(">Pris</label>")
        .assert_see(">Farge</label>");
    in_the_panel(&mut ann, &id).await;
    // The person reads why, and nothing was written.
    let no = try_to_publish(&mut ann, &ware).await;
    assert!(no.contains("it has no price (nb)"), "{no}");
    let ware = edit(&mut ann, &ware, price(40)).await;
    assert_eq!(kept().await, [], "a draft isn't for sale");
    let ware = ann.act(&ware, "publish").await;
    assert_eq!(kept().await, [(40, 1)]);
    app.get("/ware/bread")
        .await
        .assert_ok()
        .assert_see("Ask us in the stall");

    // What the plugin wants can't be written, or it fails: then the entry isn't either.
    let mut now = ware;
    for title in ["Too much", "Broken"] {
        now = edit(&mut ann, &now, json!([{ "do": "set_title", "title": title }])).await;
        try_to_publish(&mut ann, &now).await;
        app.get("/ware/bread").await.assert_ok().assert_see("Bread</h1>");
    }
    now = ann.act(&now, "discard").await;

    // Off: what is live stays as it is, and people go on writing.
    change(app, Wish::Off("stall".into())).await.unwrap();
    app.get("/ware/bread")
        .await
        .assert_ok()
        .assert_see("Ask us in the stall");
    now = edit(&mut ann, &now, price(45)).await;
    try_to_publish(&mut ann, &now).await;
    let said = ann.post(&format!("/dashboard/entries/{id}/trash"), &[]).await;
    ann.follow(&said).await.assert_see("er slått av");
    change(app, Wish::On("stall".into())).await.unwrap();
    assert_eq!(kept().await, [(40, 1)]);
    let ware = ann.act(&now, "publish").await;
    assert_eq!(kept().await, [(45, 1)]);

    // In a second language it's still one ware, and the last one that goes takes the price with it.
    let vare = second_language(&mut ann, &ware).await;
    assert_eq!(kept().await, [(45, 2)]);
    let vare = edit(&mut ann, &vare, price(50)).await;
    ann.act(&vare, "publish").await;
    assert_eq!(kept().await, [(50, 2)]);
    ann.act(&ware, "trash").await;
    assert_eq!(kept().await, [(50, 1)]);
    ann.act(&vare, "unpublish").await;
    assert_eq!(kept().await, []);

    let mut eve = by_the_plugin(&mut ann).await;
    with_others(&world, &mut ann, &mut eve).await;

    // Another plugin can't have the same type. When this one is gone for good, it's the site's own.
    let no = install(app, &world.ours(&shop("another"), asking())).await;
    assert!(matches!(&no, Err(No::Failed(why)) if why.what == "types"), "{no:?}");
    change(app, Wish::Remove("stall".into())).await.unwrap();
    let source = async || {
        let row = db::table("post_types").filter(col("name").eq("ware"));
        row.value::<String>("source").await.unwrap().unwrap()
    };
    assert_eq!(source().await, "plugin:stall");
    app.travel(31.days());
    clean_up(plugins(app).await).await.unwrap();
    assert_eq!(source().await, "admin");
}

/// The same ware in Norwegian, live.
async fn second_language(ann: &mut Browser<'_>, ware: &Value) -> Value {
    let storage = LaravelStore::new();
    let mut builder = changes::by(Actor::system()).unwrap();
    let mut nb = Language::new(changes::new_id().unwrap(), "nb".parse().unwrap(), "Norsk");
    nb.visible = true;
    language::add(&storage, &mut builder, &nb).await.unwrap();
    storage.apply(&builder.build()).await.unwrap();
    let new = json!({ "title": "Brød", "language": "nb", "translation_of": ware["id"] });
    let vare = ann.api("/content/ware", new).await;
    ann.act(&vare, "publish").await
}

/// What the plugin has beside the entry: it knows which one, and can do something about it.
async fn in_the_panel(ann: &mut Browser<'_>, id: &str) {
    let at = format!("/dashboard/entries/{id}");
    let page = ann.get(&at).await;
    page.assert_see("<h2 id=\"panel-name\">Lager</h2>")
        .assert_see(&format!("&quot;id&quot;:&quot;{id}&quot;"));
    let form = json!({ "parts": [{ "form": { "action": "do", "button": "Save", "row": null, "fields": [
        { "key": "left", "label": "Left", "value": "3", "help": null },
    ] } }] });
    let query = format!(
        "?show={}",
        form_urlencoded::byte_serialize(form.to_string().as_bytes()).collect::<String>()
    );
    let page = ann.get(&format!("{at}{query}")).await;
    page.assert_see(&format!("action=\"{at}/panel?show="))
        .assert_see("name=\"do-left\" value=\"3\"");
    let said = ann
        .post(&format!("{at}/panel"), &[("action", "do"), ("do-left", "4")])
        .await;
    said.assert_redirect_to(&at);
    ann.follow(&said).await.assert_see("&quot;left&quot;:&quot;4&quot;");
    let wrong = json!({ "wrong": { "left": "Too many" } }).to_string();
    let form = [("action", "do"), ("do-left", "9"), ("do-outcome", wrong.as_str())];
    let page = ann.post(&format!("{at}/panel{query}"), &form).await;
    assert_eq!(page.status(), 422);
    page.assert_see("Too many").assert_see("name=\"do-left\" value=\"9\"");
    assert_eq!(
        ann.post(&format!("{at}/panel"), &[("action", "other")]).await.status(),
        404
    );
}

/// The plugin writes entries for whoever uses it: as much as that person may, and with its name in the history.
async fn by_the_plugin<'a>(ann: &mut Browser<'a>) -> Browser<'a> {
    // Somebody presses its button beside one entry, and it writes another.
    let beside = ann.write("ware", "Beside", "Rye").await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let new = json!({ "create": { "title": "Cake", "fields": { "price": 70 } } });
    press(ann, &beside, &new)
        .await
        .assert_see("&quot;status&quot;:&quot;draft&quot;");
    let cakes = ann.get_api("/content/ware?search=cake").await;
    let id = cakes["entries"][0]["id"].as_str().unwrap().to_owned();
    let cake = async |ann: &mut Browser<'_>| ann.get_api(&format!("/entries/{id}")).await;
    let now = cake(ann).await;
    press(ann, &beside, &json!({ "edit": [id, now["version"], price(75)] })).await;
    // It's asked about its own price while it publishes.
    let now = cake(ann).await;
    press(ann, &beside, &json!({ "publish": [id, now["version"]] })).await;
    assert_eq!(cake(ann).await["status"], "publish");
    assert_eq!(kept().await, [(75, 1)]);
    let changes = ann.get(&format!("/dashboard/entries/{id}/history")).await;
    changes.assert_ok().assert_see("The stall");

    // Those who may not do it themselves can't have it done for them.
    let mut eve = invited(ann, ("Eve", "eve@example.com"), "contributor").await;
    let hers = eve.write("ware", "Hers", "Rye").await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let trash = json!({ "trash": id });
    press(&mut eve, &hers, &trash).await.assert_see("The plugin couldn");

    // An AI does it by the rules for AI, and sees no entry of another type.
    let page = ann.write("page", "About", "Us").await;
    let _shelf = shelf(ann.app);
    let claude = Tool::connect(ann, &USUAL).await;
    ann.post("/dashboard/plugins/stall/tools", &[("tool", "do")]).await;
    let ask = |work: &Value| json!({ "question": question(work) });
    let found = claude
        .call("stall__do", ask(&json!({ "find": { "search": "cake" } })))
        .await;
    assert_eq!(found["answer"]["entries"][0]["id"], id.as_str(), "{found}");
    for no in [trash, json!({ "get": page["id"] })] {
        let said = claude.try_call("stall__do", ask(&no)).await;
        assert!(said.is_err(), "{no}: {said:?}");
    }
    assert_eq!(kept().await, [(75, 1)]);
    eve
}

/// Two plugins that work together: one sells, and one knows a way to pay.
fn market() -> [Value; 2] {
    let mut market = manifest(
        "market",
        "1.0.0",
        &["email-people:customers", "webhook:tell", "remember-visitors"],
    );
    let asked = json!({ "method": "GET", "resource": "orders", "language": "en" });
    market["functions"] = json!({
        "ask": { "example": { "ask": "others", "hook": "ways", "about": null, "only": null } },
        "resource": { "example": asked }, "due": { "example": { "name": "carts", "at": 0 } },
        "tool": { "example": {} },
    });
    market["tables"] = json!({
        "customers": { "columns": { "who": { "kind": "text", "person": true }, "name": { "kind": "text" } } },
        "done": { "columns": { "name": { "kind": "text" }, "at": { "kind": "time" } } },
    });
    market["settings"] = json!([
        { "key": "tell", "label": "Tell these", "kind": "text" },
        { "key": "tell_key", "label": "Secret", "kind": "secret", "for": ["webhook:tell"] },
        { "key": "signs", "label": "Signing key", "kind": "secret", "checks": true, "begins_with": ["test_"] },
    ]);
    market["hears"] = json!({ "paid": { "name": { "en": "Payments", "nb": "Betalinger" }, "function": "tool" } });
    market["api"] = json!({
        "orders": { "reads": "resource", "changes": "resource", "needs": "manage_options" },
        "open": { "reads": "resource", "needs": "edit_posts" },
        "window": { "reads": "resource", "changes": "resource", "open": true },
    });
    market["times"] =
        json!({ "carts": { "function": "due", "every": 60 }, "nightly": { "function": "due", "at": "03:30" } });
    market["offers"] = json!({ "ways": { "name": { "en": "Ways to pay", "nb": "Betalingsmåter" } } });
    let mut pay = manifest("pay", "1.0.0", &[]);
    pay["functions"] = json!({ "tool": { "example": {} }, "ask": { "example": { "ask": "tell", "what": "market:paid", "about": null } } });
    pay["tells"] = json!(["market:paid", "market:lost", "nobody:paid"]);
    pay["offers"] = json!({ "more": { "name": "More" } });
    pay["hooks"] = json!({ "market:ways": { "function": "tool" }, "send_email": { "function": "never sends" } });
    [market, pay]
}

/// What a plugin does with programs, people, other systems, other plugins, and by itself.
async fn with_others(world: &World, ann: &mut Browser<'_>, eve: &mut Browser<'_>) {
    let app = ann.app;
    let internet = Internet::start().await;
    app.swap(internet.outside());
    let [market, pay] = market();
    install(app, &world.ours(&market, asking())).await.unwrap();
    let page = ann.get("/dashboard/plugins").await;
    for says in [
        "Sende e-post til personer den har i denne tabellen sin",
        "Sende ting til adresser du skriver i innstillingene",
        "Betalingsmåter",
        "En adresse der alle kan bruke den, også uten å logge inn: /api/v1/plugins/market/window",
        "Noe andre utvidelser kan fortelle den",
    ] {
        page.assert_see(says);
    }
    let ask_by = async |slug: &str, question: Value| {
        let set = now(app).await;
        let plugin = set.plugin(slug).unwrap();
        let said = plugin.call(None, Purpose::Background, "ask", &question).await;
        said.map_err(|error| error.to_string())
    };
    let ask = async |question: Value| ask_by("market", question).await;

    // In the site's API: with its sign-in, and the rights that each part needs.
    let got = ann.get_api("/plugins/market/orders/7/notes?page=2").await;
    let came = json!({ "method": "GET", "resource": "orders", "path": ["7", "notes"], "query": { "page": "2" }, "body": null, "is_program": false, "key": null, "language": "nb" });
    assert_eq!(got, came);
    let list = ann.send(app.get("/api/v1/plugins/market/open")).await;
    assert_eq!(
        (list.header("x-total"), list.header("x-total-pages")),
        (Some("41"), Some("5"))
    );
    for (body, status) in [
        (json!({ "answer": { "status": 201, "body": { "id": 7 } } }), 201),
        (json!({ "answer": { "status": 404, "body": {} } }), 404),
        (json!({ "answer": { "status": 302 } }), 503),
        (json!({ "answer": "nothing" }), 503),
    ] {
        assert_eq!(
            ann.try_api("/plugins/market/orders", body.clone()).await.0,
            status,
            "{body}"
        );
    }
    assert_eq!(eve.get_api("/plugins/market/open").await["resource"], "open");
    for (path, status) in [("orders", 403), ("open", 405), ("else", 404)] {
        let said = eve.try_api(&format!("/plugins/market/{path}"), json!({})).await;
        assert_eq!(said.0, status, "{path}: {}", said.1);
    }
    assert_eq!(app.get("/api/v1/plugins/market/open").await.status().as_u16(), 401);
    in_the_window(app).await;

    // At its times, and once for all that were missed.
    let plugins = plugins(app).await;
    assert_eq!(plugins.do_due_now().await.unwrap(), 0);
    // To the middle of a day, so that an hour more isn't past 03:30.
    let later = laravel::now().checked_add(3.days()).unwrap();
    app.travel_to(
        later
            .with()
            .time(laravel::time::civil::time(12, 0, 0, 0))
            .build()
            .unwrap(),
    );
    assert_eq!(plugins.do_due_now().await.unwrap(), 2);
    assert_eq!(plugins.do_due_now().await.unwrap(), 0);
    app.travel(61.minutes());
    assert_eq!(plugins.do_due_now().await.unwrap(), 1);
    let done = json!({ "ask": "groups", "rows": { "table": "done" }, "groups": { "by": { "same": "name" } } });
    let done = ask(done).await.unwrap();
    assert_eq!(
        done,
        json!([{ "by": "carts", "count": 2, "sums": [] }, { "by": "nightly", "count": 1, "sums": [] }])
    );

    // Nobody answers its hook, and then somebody does.
    let others =
        |about: Value, only: Option<&str>| json!({ "ask": "others", "hook": "ways", "about": about, "only": only });
    assert_eq!(ask(others(json!({}), None)).await, Ok(json!([])));
    install(app, &world.ours(&pay, asking())).await.unwrap();
    let answer = |said: Value| Ok(json!([{ "plugin": "pay", "name": "The pay", "said": said }]));
    let to_no = json!({ "country": "NO" });
    assert_eq!(ask(others(to_no.clone(), None)).await, answer(json!({ "Ok": to_no })));
    assert_eq!(ask(others(to_no, Some("someone"))).await, Ok(json!([])));
    let in_turn = json!({ "ask": "others", "hook": "more", "about": null, "only": null }).to_string();
    let said = ask(others(json!({ "question": in_turn }), Some("pay"))).await.unwrap();
    assert!(said.to_string().contains("can't ask others"), "{said}");
    assert!(
        ask(json!({ "ask": "others", "hook": "more", "about": null, "only": null }))
            .await
            .is_err()
    );

    // One tells the other. The site says which one it is, and nobody has to be there.
    let tell = |what: &str, about: Value| json!({ "ask": "tell", "what": what, "about": about });
    let told = ask_by("pay", tell("market:paid", json!({ "by": "me" }))).await;
    let heard = json!({ "by": "pay", "about": { "by": "me" } });
    assert_eq!(
        told,
        Ok(json!({ "plugin": "market", "name": "The market", "said": { "Ok": heard } }))
    );
    for nobody in ["market:lost", "nobody:paid"] {
        assert_eq!(ask_by("pay", tell(nobody, json!(1))).await, Ok(Value::Null), "{nobody}");
    }
    assert!(ask_by("pay", tell("market:else", json!(1))).await.is_err());
    let in_turn = json!({ "question": tell("market:paid", json!(1)).to_string() });
    let said = ask(others(in_turn, Some("pay"))).await.unwrap();
    assert!(said.to_string().contains("can't tell others"), "{said}");

    // An email to somebody in its table. The plugin gives the row, and the site finds the address.
    let row =
        |who: &str| json!({ "insert": { "table": "customers", "set": { "values": { "who": who, "name": who } } } });
    let made = ask(json!({ "ask": "change", "changes": [row("Cy@Example.com"), row("nobody")] }))
        .await
        .unwrap();
    let letter = |row: &Value, column: &str| {
        let letter =
            json!({ "table": "customers", "row": row, "column": column, "subject": "Your order", "text": "Thanks" });
        json!({ "ask": "email-to-person", "letter": letter })
    };
    db::table("outgoing_emails").delete().await.unwrap();
    assert_eq!(ask(letter(&made["all"][0], "who")).await, Ok(json!(true)));
    assert_eq!(ask(letter(&made["all"][1], "who")).await, Ok(json!(false)));
    assert!(ask(letter(&made["all"][0], "name")).await.is_err());
    assert!(ask(letter(&json!("7"), "who")).await.is_err());
    let queued = db::table("outgoing_emails").count().await.unwrap();
    assert_eq!(queued, 1);

    // To the addresses that somebody has typed, signed, and never inside the network.
    internet.name("hooks.example", &[internet.servers().0]);
    internet.page("/told", Says::Status(204));
    let about = now(app).await.plugin("market").unwrap().manifest().unwrap().clone();
    let type_in = async |tell: &str| {
        let values = [("tell", tell), ("tell_key", "a secret"), ("signs", "test_abc")];
        let values = values.map(|(key, value)| (key.to_owned(), value.to_owned()));
        let typed = Typed {
            values: values.into(),
            forget: BTreeSet::new(),
        };
        settings::save("market", &about, &typed).await.unwrap()
    };
    assert!(type_in("http://hooks.example/told").await.is_err());
    let live = Typed {
        values: [("signs".to_owned(), "live_abc".to_owned())].into(),
        forget: BTreeSet::new(),
    };
    let no = settings::save("market", &about, &live).await.unwrap().unwrap_err();
    assert_eq!(no["signs"].as_str(), "not-this-kind");
    let addresses = "https://hooks.example/told https://inside.example/told";
    type_in(addresses).await.unwrap();
    let message =
        json!({ "to": "tell", "topic": "order.created", "id": "7", "body": { "total": 4900 }, "secret": "tell_key" });
    let sent = ask(json!({ "ask": "webhook", "message": message })).await.unwrap();
    assert_eq!(
        sent[0],
        json!({ "address": "https://hooks.example/told", "status": { "Ok": 204 } })
    );
    assert!(sent[1]["status"]["Err"].is_string(), "{sent}");
    assert_eq!(internet.visits_inside(), 0);
    let asked = internet.asked().pop().unwrap();
    let key = hmac::Key::new(hmac::HMAC_SHA256, b"a secret");
    let signature = BASE64_STANDARD.encode(hmac::sign(&key, b"{\"total\":4900}"));
    for part in [
        "POST /told",
        "x-webhook-topic: order.created",
        "x-webhook-id: 7",
        &format!("x-webhook-signature: {signature}"),
        "\r\n\r\n{\"total\":4900}",
    ] {
        assert!(asked.contains(part), "{part}: {asked}");
    }

    // A signature that the site checks with a secret that the plugin never sees.
    let hexed = |tag: hmac::Tag| {
        tag.as_ref()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    let right = hexed(hmac::sign(
        &hmac::Key::new(hmac::HMAC_SHA256, b"test_abc"),
        "1700.ø".as_bytes(),
    ));
    for (key, text, signature, is_right) in [
        ("signs", "1700.ø", right.as_str(), Some(true)),
        ("signs", "1701.ø", &right, Some(false)),
        ("signs", "1700.ø", &right[2..], Some(false)),
        ("signs", "1700.ø", "nø", Some(false)),
        ("tell_key", "1700.ø", &right, None),
    ] {
        let said = ask(json!({ "ask": "signed-with", "key": key, "text": text, "signature": signature })).await;
        assert_eq!(said.ok(), is_right.map(Value::from), "{key} {text} {signature}");
    }
    let site = ask(json!({ "ask": "site" })).await.unwrap();
    assert!(site["name"].is_string() && site["language"] == "en", "{site}");
    let guess = async || {
        ask(json!({ "ask": "random" }))
            .await
            .unwrap()
            .as_str()
            .unwrap()
            .to_owned()
    };
    let one = guess().await;
    assert!(one.len() == 64 && one != guess().await);
}

/// What is for everybody, such as a cart that another website shows. A token says whose it is, and a cookie says nothing there.
async fn in_the_window(app: &Application) {
    let path = "/api/v1/plugins/market/window";
    let first = app.get(path).header("cookie", "visitor-market=0").await;
    let came: Value = first.assert_ok().json();
    let key = |came: &Value| came["key"].as_str().unwrap().to_owned();
    assert_eq!((key(&came).len(), &came["is_program"]), (64, &json!(true)));
    assert_eq!(first.header("visitor-token"), None);
    let remember = json!({ "answer": { "status": 200, "body": {}, "remember": true } });
    let answer = app.post(path).json(remember.clone()).await;
    let token = answer.header("visitor-token").unwrap().to_owned();
    let known = async |token: &str| key(&app.get(path).header("visitor-token", token).await.json());
    let own = known(&token).await;
    assert_eq!(known(&token).await, own);
    assert!(own != token && known("1").await != own, "one that can't be is nobody's");
    // Only there.
    let ann = "/api/v1/plugins/market/orders";
    assert_eq!(
        app.post(ann)
            .json(remember)
            .header("visitor-token", token)
            .await
            .status(),
        401
    );
}

fn question(work: &Value) -> String {
    json!({ "ask": "entries", "type": "ware", "work": work }).to_string()
}

/// The page after somebody has pressed the plugin's button beside an entry.
async fn press(browser: &mut Browser<'_>, beside: &str, work: &Value) -> TestResponse {
    let form = [("action", "do"), ("do-question", &*question(work))];
    let said = browser.post(&format!("/dashboard/entries/{beside}/panel"), &form).await;
    browser.follow(&said).await
}
