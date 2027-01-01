//! What plugins have under `/p/<plugin>/` (record 0018, Decision 41): what comes to them, what they can answer, and what
//! they never get. The plugin is the one in `crates/plugin-host/tests/plugin`: it answers with what it got.

use app::plugins::change::Wish;
use app::plugins::settings::{self, Typed};
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair as _};
use base64::prelude::*;
use componentor_plugin_host::Failed;
use componentor_plugin_host::limits::Purpose;
use componentor_plugin_package::Manifest;
use laravel::db;
use laravel::testing::TestRequest;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use super::plugins::{World, change, install, manifest, now};
use super::support::*;

fn shop(slug: &str, permissions: &[&str]) -> Value {
    let mut all = manifest(slug, "1.0.0", permissions);
    all["functions"] = json!({
        "answers": { "example": { "method": "POST", "language": "en" } }, "ask": { "example": { "ask": "now" } },
    });
    all["settings"] = json!([{ "key": "to", "label": "Email", "kind": "text" }]);
    all["hooks"] = json!({ "send_email": { "function": "never sends" } });
    all["elements"] = json!({ "form": {}, "field": {} });
    all["addresses"] = json!({
        "order": { "function": "answers", "takes": "form" }, "reports": { "function": "answers", "takes": "call", "headers": ["x-signature", "x-twice"] },
    });
    all
}

fn elements() -> Vec<(&'static str, Value, &'static str)> {
    let form = "<form to=\"order\">{{ inside }}<button type=\"submit\">Send</button></form>";
    let field = "<label>{{ label }}<input type=\"text\" name=\"{{ element.id }}\"></label>";
    let settings = json!([{ "name": "label", "type": "text", "max": 100 }]);
    vec![
        ("form", json!({ "holds": "anything" }), form),
        ("field", json!({ "settings": settings }), field),
    ]
}

/// What a form sends, with what it got for an answer.
fn send(app: &Application, form: &[(&str, &str)]) -> TestRequest {
    app.post("/p/shop/order")
        .form(form)
        .header("sec-fetch-site", "same-origin")
}

fn between<'a>(text: &'a str, before: &str, after: &str) -> &'a str {
    let (_, rest) = text
        .split_once(before)
        .unwrap_or_else(|| panic!("no {before} in {text}"));
    rest.split_once(after).unwrap().0
}

#[laravel::test]
async fn a_form_comes_from_its_page_and_nothing_else_does(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    install(
        &app,
        &world.with_elements(&shop("shop", &["network:pay.example"]), &elements()),
    )
    .await
    .unwrap();
    let mut ann = ann(&app).await;
    let content = json!({ "root": [{ "type": "shop/form", "slots": { "default": [
        { "type": "shop/field", "props": { "label": "Your name" } },
    ] } }] });
    let entry = ann
        .api("/content/page", json!({ "title": "Order", "content": content }))
        .await;
    let entry = ann.act(&entry, "publish").await;
    let page = app.get("/order").await;
    let html = page.text();
    let from = between(&html, "name=\"_from\" value=\"", "\"").to_owned();
    let field = between(&html, "type=\"text\" name=\"", "\"").to_owned();
    assert!(
        html.contains("<form method=\"post\" action=\"/p/shop/order\">"),
        "{html}"
    );
    let policy = page.header("content-security-policy").unwrap();
    assert!(
        policy.contains("form-action 'self';") && policy.contains("default-src 'none'"),
        "{policy}"
    );

    // It gets what is on the page, and not who sends it.
    let sent = [
        ("_from", from.as_str()),
        (field.as_str(), "Bo"),
        (field.as_str(), "Eva"),
    ];
    let request = send(&app, &sent).header("cookie", ann.cookie.clone().unwrap());
    let answer = request.await;
    answer.assert_ok();
    assert_eq!(answer.header("set-cookie"), None);
    answer.assert_header("cache-control", "no-store");
    let came: Value = answer.json();
    assert_eq!(came["fields"], json!({ field.as_str(): ["Bo", "Eva"] }));
    assert_eq!(came["from"]["entry"]["id"], entry["id"]);
    assert_eq!(came["from"]["entry"]["address"], "/order");
    assert_eq!(came["from"]["title"], "Order");
    let inside = &came["from"]["element"]["inside"][0];
    assert_eq!(
        (&inside["id"], &inside["props"]["label"]),
        (&json!(field), &json!("Your name"))
    );
    assert_eq!(
        (&came["visitor"], &came["language"], &came["headers"]),
        (&Value::Null, &json!("en"), &json!({}))
    );

    // A page, in the look of the site and as text.
    let answered = async |answer: Value| {
        let answer = answer.to_string();
        send(&app, &[("_from", &from), ("answer", &answer)]).await
    };
    let said = json!({ "page": { "title": "Thanks <b>", "text": ["We bake"], "list": ["Rye"] } });
    let page = answered(said).await;
    page.assert_ok();
    let html = page.text();
    for says in [
        "<h1>Thanks &lt;b&gt;</h1>",
        "<p>We bake</p>",
        "<li>Rye</li>",
        "href=\"/order\"",
        "Back to “Order”",
    ] {
        assert!(html.contains(says), "{says}: {html}");
    }
    page.assert_header("cache-control", "no-store");
    page.assert_header("x-robots-tag", "noindex");
    let wrong = answered(json!({ "status": 422, "page": { "title": "Not yet" } })).await;
    assert_eq!(wrong.status().as_u16(), 422);
    let next = answered(json!({ "redirect": "/order?thanks" })).await;
    assert_eq!(
        (next.status().as_u16(), next.header("location")),
        (303, Some("/order?thanks"))
    );
    // To an approved host it's the visitor who goes, and the page says where.
    let away = answered(json!({ "redirect": "https://pay.example/7?a=b&c" })).await;
    away.assert_ok();
    let html = away.text();
    assert!(
        html.contains("href=\"https://pay.example/7?a=b&amp;c\" rel=\"noreferrer\"")
            && between(&html, "<h1>", "</h1>").contains("pay.example"),
        "{html}"
    );
    // What it can't answer is as if it had failed. Its page says so, with the way back.
    for bad in [
        json!({ "redirect": "//evil.example" }),
        json!({ "redirect": "https://evil.example/" }),
        json!({ "redirect": "https://pay.example.evil.example/" }),
        json!({ "redirect": "javascript:alert(1)" }),
        json!({ "redirect": "/\\evil.example" }),
        json!({ "html": "<script>" }),
        json!({ "status": 302, "text": "x" }),
        json!({ "page": { "title": " " } }),
        json!({ "page": { "title": "x", "text": vec!["y"; 300] } }),
        json!("nothing"),
    ] {
        let page = answered(bad.clone()).await;
        assert_eq!(page.status().as_u16(), 503, "{bad}");
        assert!(page.text().contains("href=\"/order\""));
    }
    // Strangers did that, so the plugin goes on.
    for _ in 0..20 {
        db::table("rate_limits").delete().await.unwrap();
        answered(json!("nothing")).await;
    }
    answered(json!({ "text": "ok" })).await.assert_ok();

    // Only from its own page, and only as it is there now.
    let whole = [("_from", from.as_str())];
    for (request, status) in [
        (
            app.post("/p/shop/order")
                .form(whole)
                .header("sec-fetch-site", "cross-site"),
            403,
        ),
        (send(&app, &[("_from", &from.replace(&from[..8], "00000000"))]), 409),
        (
            send(
                &app,
                &[("_from", &format!("{}/{field}", from.split_once('/').unwrap().0))],
            ),
            409,
        ),
        (send(&app, &[]), 409),
        (app.post("/p/shop/order").json(json!({ "_from": from })), 409),
        (app.get("/p/shop/order"), 404),
        (app.get("/p/shop/other"), 404),
        (app.get("/p/other/order"), 404),
        (app.post("/p/other/order").form(whole), 404),
    ] {
        assert_eq!(request.await.status().as_u16(), status);
    }
    ann.act(&entry, "unpublish").await;
    assert_eq!(send(&app, &whole).await.status().as_u16(), 409);
    // A page can't take the place of a plugin.
    let page = json!({ "title": "P", "slug": "p" });
    let (status, no) = ann.try_api("/content/page", page).await;
    assert_eq!((status, &no["error"]["code"]), (409, &json!("taken")));

    change(&app, Wish::Off("shop".into())).await.unwrap();
    assert_eq!(send(&app, &whole).await.status().as_u16(), 503);
    db::table("rate_limits").delete().await.unwrap();
    change(&app, Wish::On("shop".into())).await.unwrap();
    for number in 0..61 {
        let status = send(&app, &whole).await.status().as_u16();
        assert_eq!(status, if number == 60 { 429 } else { 409 });
    }
}

#[laravel::test]
async fn others_can_call_and_learn_nothing(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let may = ["read-visitor", "network:pay.example"];
    install(&app, &world.with_elements(&shop("knows", &may), &elements()))
        .await
        .unwrap();
    install(&app, &world.with_elements(&shop("shop", &[]), &elements()))
        .await
        .unwrap();
    let ann = ann(&app).await;
    let cookie = ann.cookie.clone().unwrap();
    let call = |plugin: &str| {
        app.post(format!("/p/{plugin}/reports?a=1&b=%C3%B8"))
            .header("cookie", cookie.clone())
            .header("authorization", "Basic abc")
            .header("x-forwarded-for", "192.0.2.7")
            .header("cf-connecting-ipv6", "2001:db8::7")
            .header("fly-client-ip", "192.0.2.7")
            .header("x-auth-request-email", "ann@example.com")
            .header("cf-access-jwt-assertion", "eyJ")
            .header("x-nobody-has-thought-of", "secret")
            .header("x-signature", "abc")
    };
    let came: Value = call("shop").json(json!({ "who": "me" })).await.json();
    assert_eq!(
        (&came["method"], &came["body"]),
        (&json!("POST"), &json!("{\"who\":\"me\"}"))
    );
    assert_eq!(came["query"], json!({ "a": "1", "b": "ø" }));
    assert_eq!(
        came["headers"],
        json!({ "content-type": "application/json", "x-signature": "abc" })
    );
    let text = came.to_string();
    for never in ["cookie", "Basic", "192.0.2", &cookie] {
        assert!(!text.contains(never), "{never} in {text}");
    }
    assert_eq!(came["visitor"], Value::Null);

    // Who is signed in is only for one that may know, and only from a page of the site.
    let known = |request: TestRequest| async move { request.await.json()["visitor"].clone() };
    let from = |plugin: &str, site: &str| {
        let path = format!("/p/{plugin}/reports");
        app.get(path)
            .header("cookie", cookie.clone())
            .header("sec-fetch-site", site)
    };
    let who = known(from("knows", "same-origin")).await;
    assert_eq!(
        (&who["name"], &who["email"]),
        (&json!("Ann Berg"), &json!("ann@example.com"))
    );
    assert_eq!(known(from("knows", "cross-site")).await, Value::Null);
    assert_eq!(known(from("shop", "same-origin")).await, Value::Null);
    assert_eq!(
        known(call("knows").header("sec-fetch-site", "none")).await,
        Value::Null,
        "a program that sends something is nobody"
    );
    assert_eq!(known(app.get("/p/knows/reports")).await, Value::Null);
    let answer = app.get("/p/knows/reports").await;
    assert_eq!(answer.header("set-cookie"), None);

    // Another website only where it may go.
    for (plugin, to, status) in [
        ("knows", "https://pay.example/now?a", 303),
        ("knows", "https://pay.example.evil.example/", 503),
        ("knows", "https://pay.example@evil.example/", 503),
        ("shop", "https://pay.example/now", 503),
    ] {
        let body = json!({ "answer": { "redirect": to } });
        let answer = app.post(format!("/p/{plugin}/reports")).json(body).await;
        assert_eq!(answer.status().as_u16(), status, "{to}");
    }
    let page = app
        .post("/p/shop/reports")
        .json(json!({ "answer": { "text": "<script>" } }))
        .await;
    page.assert_header("content-type", "text/plain; charset=utf-8");
    assert!(page.header("content-security-policy").unwrap().contains("sandbox"));
}

/// Ask the site through the plugin.
async fn ask(app: &Application, slug: &str, question: Value) -> Result<Value, String> {
    let set = now(app).await;
    match set
        .plugin(slug)
        .unwrap()
        .call(None, Purpose::Saving, "ask", &question)
        .await
    {
        Ok(answer) => Ok(answer),
        Err(Failed::Said(why)) => Err(why),
        Err(other) => panic!("{other}"),
    }
}

#[laravel::test]
async fn a_plugin_writes_only_to_the_owner(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let _ann = ann(&app).await;
    let about = shop("shop", &["send-email:to"]);
    let letter = |to: &str, subject: &str| json!({ "ask": "email", "letter": { "to": to, "subject": subject, "text": "Rye, please" } });
    install(&app, &world.with_elements(&about, &elements())).await.unwrap();
    // Nobody has typed an address yet.
    assert_eq!(ask(&app, "shop", letter("to", "Hi")).await, Ok(json!(false)));
    let about = Manifest::read(about.to_string().as_bytes(), app::contact::VERSION.parse().unwrap()).unwrap();
    let save = async |to: &str| {
        let values = [("to".to_owned(), to.to_owned())].into();
        let typed = Typed {
            values,
            ..Typed::default()
        };
        settings::save("shop", &about, &typed).await.unwrap()
    };
    assert_eq!(save("ann").await.unwrap_err()["to"].as_str(), "not-an-email");
    save(" Ann@Example.com ").await.unwrap();
    assert_eq!(ask(&app, "shop", letter("to", "Hi")).await, Ok(json!(true)));
    let whys = async || -> Vec<Option<String>> { db::table("outgoing_emails").pluck("why").await.unwrap() };
    while whys().await.iter().all(Option::is_none) {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let sent = whys().await.remove(0).unwrap();
    assert!(
        sent.starts_with("ann@example.com|Hi|Rye, please\n\n-- \nThis email is from the plugin “The shop” on "),
        "{sent}"
    );

    assert!(
        ask(&app, "shop", letter("ann@example.com", "Hi"))
            .await
            .unwrap_err()
            .contains("isn't allowed")
    );
    assert!(
        ask(&app, "shop", letter("to", "Hi\nBcc: x@example.com"))
            .await
            .unwrap_err()
            .contains("one line")
    );
    // One that may not, and one that wants too much.
    install(&app, &world.with_elements(&shop("other", &[]), &elements()))
        .await
        .unwrap();
    assert!(
        ask(&app, "other", letter("to", "Hi"))
            .await
            .unwrap_err()
            .contains("isn't allowed `send-email:to`")
    );
    let mut last = Ok(json!(true));
    for _ in 0..100 {
        last = ask(&app, "shop", letter("to", "Hi")).await;
    }
    assert!(last.unwrap_err().contains("too many"));
}

#[laravel::test]
async fn the_site_checks_signatures(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    install(&app, &world.with_elements(&shop("shop", &[]), &elements()))
        .await
        .unwrap();
    let random = SystemRandom::new();
    let key = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_ASN1_SIGNING).unwrap();
    // The key as others give it: a `SubjectPublicKeyInfo`.
    let mut public = BASE64_STANDARD.decode("MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAE").unwrap();
    public.extend(&key.public_key().as_ref()[1..]);
    let public = BASE64_STANDARD.encode(public);
    let signature = BASE64_STANDARD.encode(key.sign(&random, "1700ø".as_bytes()).unwrap());
    let is_right = async |key: &str, text: &str, signature: &str| {
        let question = json!({ "ask": "signed", "public_key": key, "text": text, "signature": signature });
        ask(&app, "shop", question).await.unwrap()
    };
    assert_eq!(is_right(&public, "1700ø", &signature).await, json!(true));
    for (key, text, signature) in [
        (public.as_str(), "1701ø", signature.as_str()),
        (&public, "1700ø", "AAAA"),
        (&public, "1700ø", "not base64"),
        ("AAAA", "1700ø", &signature),
        ("", "1700ø", &signature),
    ] {
        assert_eq!(is_right(key, text, signature).await, json!(false));
    }
}

/// Around every page, and once for each entry of a list.
#[laravel::test]
async fn a_form_in_a_template_or_a_list_says_where_it_was(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    install(&app, &world.with_elements(&shop("shop", &[]), &elements()))
        .await
        .unwrap();
    let mut ann = ann(&app).await;
    let rye = ann.write("post", "Rye", "Bread").await;
    let rye = ann.act(&rye, "publish").await;
    let form = |label: &str| json!({ "type": "shop/form", "slots": { "default": [{ "type": "shop/field", "props": { "label": label } }] } });
    let section = |inside: Value| json!({ "root": [{ "type": "core/section", "slots": { "default": inside } }] });
    let footer = json!({ "title": "Ours", "fields": { "part": "footer" }, "content": section(json!([form("Below")])) });
    let footer = ann.api("/content/_template", footer).await;
    let footer = ann.act(&footer, "publish").await;
    let list = json!({ "type": "core/entries", "props": { "type": "post" }, "slots": { "default": [form("In it")] } });
    let page = json!({ "title": "Order", "content": section(json!([list])) });
    let page = ann.api("/content/page", page).await;
    ann.act(&page, "publish").await;
    let about = json!({ "title": "About us", "content": section(json!([])) });
    let about = ann.api("/content/page", about).await;
    let about = ann.act(&about, "publish").await;

    let froms = async |path: &str| -> Vec<String> {
        let html = app.get(path).await.text().replace("&#x2f;", "/");
        let parts = html.split("name=\"_from\" value=\"").skip(1);
        parts.map(|part| part.split_once('"').unwrap().0.to_owned()).collect()
    };
    let order = froms("/order").await;
    assert_eq!(order.len(), 2, "{order:?}");
    let came = async |from: &str| -> Value {
        let answer = send(&app, &[("_from", from)]).await;
        answer.assert_ok();
        answer.json()["from"].clone()
    };
    let label = |from: &Value| from["element"]["inside"][0]["props"]["label"].clone();
    // The one in the list is about the bread.
    let listed = came(&order[0]).await;
    assert_eq!((&listed["entry"]["id"], label(&listed)), (&rye["id"], json!("In it")));
    // The one below is on the page where somebody reads.
    let below = came(&order[1]).await;
    assert_eq!(
        (&below["entry"]["address"], label(&below)),
        (&json!("/order"), json!("Below"))
    );
    // And where there's no entry, it's the site.
    let front = froms("/").await;
    let below = came(&front[0]).await;
    assert_eq!((&below["entry"], label(&below)), (&Value::Null, json!("Below")));
    let page = json!({ "page": { "title": "Thanks" } }).to_string();
    for (from, back) in [
        (&order[0], "href=\"/order\""),
        (&order[1], "href=\"/order\""),
        (&front[0], "href=\"/\""),
    ] {
        let html = send(&app, &[("_from", from), ("answer", &page)]).await.text();
        assert!(html.contains(back), "{from}: {html}");
    }

    // Only where it is now. The list has posts, so nobody can say that a page was in it, also one that everybody sees.
    let id = page_id(&order[0]);
    let element = order[0].rsplit_once('/').unwrap().1;
    for wrong in [
        format!("{id}/{}/{element}", about["id"].as_str().unwrap()),
        format!("{id}/{id}/{element}"),
        format!("{id}/{element}"),
        order[1].replace(&id, "00000000"),
    ] {
        assert_eq!(send(&app, &[("_from", &wrong)]).await.status().as_u16(), 409, "{wrong}");
    }
    ann.act(&footer, "unpublish").await;
    ann.act(&rye, "unpublish").await;
    for from in &order {
        assert_eq!(send(&app, &[("_from", from)]).await.status().as_u16(), 409, "{from}");
    }
}

fn page_id(from: &str) -> String {
    from.split('/').next().unwrap().to_owned()
}

/// A plugin with pages of its own, that knows visitors again who have sent it something.
#[laravel::test]
async fn a_plugin_has_pages_and_knows_visitors_again(app: Application) {
    let world = World::new();
    app.swap(world.plugins("one"));
    let form = json!({ "type": "shop/form", "slots": { "default": [
        { "type": "shop/field", "props": { "label": "How many" } }, { "type": "shop/mine" },
    ] } });
    let mut all = shop("shop", &["remember-visitors"]);
    let example = json!({ "element": { "type": "shop/mine" }, "language": "en", "entry": null });
    all["functions"]["gives"] = json!({ "example": example });
    all["elements"]["mine"] = json!({ "function": "gives", "remembers": true });
    all["addresses"]["cart"] = json!({ "title": { "en": "Your cart", "nb": "Handlekurven" }, "page": [form] });
    all["types"] = json!({ "ware": { "name": { "en": "Wares", "nb": "Varer" }, "icon": "package", "page": [{ "type": "core/content" }, form] } });
    let elements_of_the_other = elements();
    let mut elements = elements();
    elements.push((
        "mine",
        json!({ "given": { "said": "text", "name": "text", "page": "text" }, "example": { "given": { "name": "Bo" } } }),
        "<p>Known as {{ given.name }}.</p>",
    ));
    let mut ann = ann(&app).await;
    install(&app, &world.with_elements(&all, &elements)).await.unwrap();
    let bread = ann.write("ware", "Bread", "Rye").await;
    let bread = ann.act(&bread, "publish").await;

    let from = |html: &str| between(&html.replace("&#x2f;", "/"), "name=\"_from\" value=\"", "\"").to_owned();
    let page = app.get("/p/shop/cart").await;
    page.assert_ok();
    page.assert_header("x-robots-tag", "noindex");
    assert_eq!(page.header("set-cookie"), None, "nobody is known for looking");
    let html = page.text();
    assert!(
        html.contains("<title>Your cart") && html.contains("Known as ."),
        "{html}"
    );
    let norwegian = app.get("/p/shop/cart?language=nb").await.text();
    assert!(norwegian.contains("<title>"), "{norwegian}");
    let (cart, ware) = (from(&html), from(&app.get("/ware/bread").await.text()));
    assert!(cart.starts_with("~shop.cart@en/"), "{cart}");
    assert!(
        ware.starts_with(&format!("~ware@{}/", bread["id"].as_str().unwrap())),
        "{ware}"
    );

    // What came says which page it was, and where that is.
    let came: Value = send(&app, &[("_from", &cart)]).await.json();
    assert_eq!(
        (&came["from"]["entry"], &came["from"]["title"]),
        (&Value::Null, &json!("Your cart"))
    );
    assert_eq!(came["from"]["address"], "/p/shop/cart?language=en");
    let came: Value = send(&app, &[("_from", &ware)]).await.json();
    assert_eq!(
        (&came["from"]["entry"]["id"], &came["from"]["address"]),
        (&bread["id"], &json!("/ware/bread"))
    );
    // A made-up place is none.
    let element = cart.rsplit_once('/').unwrap().1;
    for wrong in [
        format!("~shop.other@en/{element}"),
        format!("~other.cart@en/{element}"),
        cart.replace("@en", &format!("@{}", bread["id"].as_str().unwrap())),
        ware.replace("~ware", "~page"),
        cart.replace("~shop.cart", "~ware"),
    ] {
        let status = send(&app, &[("_from", &wrong)]).await.status().as_u16();
        assert_eq!(status, 409, "{wrong}");
    }

    // The key is new each time, until the plugin wants to know them again.
    let first = came["key"].as_str().unwrap().to_owned();
    assert_eq!(first.len(), 64);
    let ask = [("_from", ware.as_str())];
    assert_ne!(send(&app, &ask).await.json()["key"], first.as_str());
    let remember = json!({ "text": "ok", "remember": true }).to_string();
    let answer = send(&app, &[ask[0], ("answer", &remember)]).await;
    answer.assert_ok();
    let Some(cookie) = answer.header("set-cookie").map(str::to_owned) else {
        panic!("no cookie: {:?} {}", answer.headers(), answer.text());
    };
    assert!(
        cookie.contains("visitor-shop=") && cookie.contains("; HttpOnly; SameSite=Lax"),
        "{cookie}"
    );
    let cookie = cookie.split(';').next().unwrap().to_owned();
    let known = send(&app, &ask).header("cookie", cookie.clone()).await;
    let key = known.json()["key"].as_str().unwrap().to_owned();
    assert_eq!(known.header("set-cookie"), None);
    assert!(!cookie.contains(&key), "the plugin doesn't get the cookie itself");
    assert_eq!(
        send(&app, &ask).header("cookie", cookie.clone()).await.json()["key"],
        key.as_str()
    );

    // Their page has something of their own, which no cache gives to others. Everybody else's is the same.
    let own = app.get("/ware/bread").header("cookie", cookie.clone()).await;
    assert!(own.text().contains(&format!("Known as {key}.")), "{}", own.text());
    own.assert_header("cache-control", "private, no-store");
    let others = app.get("/ware/bread").await;
    assert!(others.text().contains("Known as ."));
    assert!(
        others
            .header("vary")
            .unwrap_or_default()
            .to_lowercase()
            .contains("cookie")
    );
    let page = app.get("/p/shop/cart").header("cookie", cookie.clone()).await.text();
    assert!(page.contains(&key), "{page}");

    // One that may not know anybody gets no key, and can't ask for it.
    install(&app, &world.with_elements(&shop("other", &[]), &elements_of_the_other))
        .await
        .unwrap();
    let called: Value = app
        .post("/p/other/reports")
        .header("cookie", cookie)
        .json(json!({}))
        .await
        .json();
    assert_eq!(called["key"], Value::Null);
    let body = json!({ "answer": { "text": "ok", "remember": true } });
    let answer = app.post("/p/other/reports").json(body).await;
    assert_eq!(answer.status().as_u16(), 503);
}
