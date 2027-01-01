//! The shop in a site (record 0019): somebody turns it on and writes products, visitors see them on pages, and programs read and
//! write them. What it does with what it's given is tested in `plugins/shop`.

use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use app::plugins::change::Wish;
use aws_lc_rs::hmac;
use componentor_accounts::testing::copies::with_two_copies;
use componentor_core::page::Elements;
use componentor_plugin_package::elements::Own;
use laravel::db::{self, col};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use super::media::keep_files_apart;
use super::photos::photo;
use super::plugins::{World, change, install, shop, stripe};
use super::support::*;
use super::tool::*;
use super::web::{Internet, Says};

/// The page around a product, and what is in it, are right for the site, in both languages.
#[test]
fn its_elements_and_the_page_of_a_product_are_right() {
    let package = World::new().of_folder("shop", b"\0asm\x01\0\0\0");
    let own = Own::read(&package).unwrap();
    let folders: Vec<_> = own.folders(false).collect();
    let set = Elements::built_in().with(&folders).unwrap();
    let page = package.manifest.types["product"].page.clone().unwrap();
    let set = set.with_around("product", &page).unwrap();
    assert!(set.around("product").is_some());
    let [english, norwegian] = ["en", "nb"].map(|language| set.catalog(language, language)["elements"].to_string());
    for (one, other) in [
        ("Sold out", "Utsolgt"),
        ("There is nothing for sale", "Det er ingenting til salgs"),
    ] {
        assert!(english.contains(one) && norwegian.contains(other), "{one}");
    }
}

/// In a database of its own, because MySQL can't undo that a table was made.
#[laravel::test]
async fn products_are_written_shown_and_read_by_programs(_app: Application) -> laravel::Result<()> {
    with_two_copies(app::configure, env!("CARGO_MANIFEST_DIR"), async |app, _| {
        app.scope(async || {
            let (world, internet) = (World::new(), Internet::start().await);
            app.swap(internet.outside());
            app.swap(world.plugins("one"));
            keep_files_apart();
            // Before anybody has set up the site, and then the administrator may do as much with it.
            install(app, &world.of_folder("shop", shop())).await.unwrap();
            let mut ann = ann(app).await;
            let shirt = through_the_api(&mut ann).await;
            of_a_program(&mut ann).await;
            on_pages(&mut ann, &shirt).await;
            two_buy_the_last_one(&mut ann, &world).await;
            install(app, &world.of_folder("stripe", stripe())).await.unwrap();
            paid_at_a_provider(&mut ann, &internet).await;
            off_and_on(&mut ann).await;
            who_says_how_many_there_are(&mut ann, &shirt).await;
        })
        .await;
    })
    .await
}

const API: &str = "/plugins/shop/products";
const OF_API: &str = "http://localhost/api/v1";

/// A program makes one of each, and gives back the id of the one with variations.
async fn through_the_api(ann: &mut Browser<'_>) -> String {
    let bread = json!({
        "name": "Bread", "regular_price": "59.00", "sale_price": "49.50", "sku": "B-1",
        "manage_stock": true, "stock_quantity": 2, "short_description": "Rye, baked today",
    });
    let bread = ann.api(API, bread).await;
    assert_eq!(
        (
            &bread["price"],
            &bread["on_sale"],
            &bread["stock_quantity"],
            &bread["status"]
        ),
        (&json!("49.50"), &json!(true), &json!(2), &json!("publish")),
        "{bread}"
    );
    // The same number once more is fine. Some databases count only the rows that became different.
    let id = bread["id"].as_str().unwrap();
    let again = ann.api(&format!("{API}/{id}"), json!({ "stock_quantity": 2 })).await;
    assert_eq!(again["stock_quantity"], 2, "{again}");
    // Nobody else may have the same number, and the program reads why.
    let (status, no) = ann
        .try_api(API, json!({ "name": "Cake", "regular_price": "10", "sku": "B-1" }))
        .await;
    assert_eq!(status, 422, "{no}");
    let shirt = json!({
        "name": "Shirt", "type": "variable",
        "attributes": [{ "name": "Size", "options": ["Small", "Large"], "visible": true, "variation": true }],
    });
    let shirt = ann.api(API, shirt).await["id"].as_str().unwrap().to_owned();
    for (size, price) in [("Small", "249"), ("Large", "279")] {
        let one = json!({ "regular_price": price, "attributes": [{ "name": "Size", "option": size }] });
        ann.api(&format!("{API}/{shirt}/variations"), one).await;
    }
    let all = ann.get_api(&format!("{API}?orderby=title&order=asc")).await;
    let names: Vec<_> = all.as_array().unwrap().iter().map(|one| &one["name"]).collect();
    assert_eq!(names, ["Bread", "Shirt"]);
    let variations = ann.get_api(&format!("{API}/{shirt}/variations")).await;
    assert_eq!(variations.as_array().unwrap().len(), 2, "{variations}");
    assert_eq!(ann.app.get(format!("/api/v1{API}")).await.status().as_u16(), 401);
    shirt
}

/// Another program, that Ann has let into the API. It uses what she has switched on, and nothing opens both the API and the MCP
/// server.
async fn of_a_program(ann: &mut Browser<'_>) {
    let app = ann.app;
    shelf(app);
    let metadata = app.get("/.well-known/oauth-protected-resource/api/v1").await.json();
    assert_eq!(metadata["resource"], OF_API);
    let connect = async |ann: &mut Browser<'_>, switches: &[(&str, &str)]| {
        let to = [("resource", Some(OF_API))];
        let page = arrive(ann, &to).await;
        ann.get(&page).await.assert_see("Use what plugins have in the API");
        let code = answer(&ann.post(&page, switches).await)["code"].clone();
        let (status, tokens) = exchange(app, &code, &[("resource", OF_API)]).await;
        assert_eq!(status, 200, "{tokens}");
        Tool::with(app, &tokens)
    };
    let all = [("read", "on"), ("write", "on"), ("plugins", "on"), ("answer", "allow")];
    let program = connect(ann, &all).await;
    let products = format!("/api/v1{API}");
    let list = app.get(&products).token(&program.access).await;
    list.assert_ok().assert_header("x-total", "2");
    let body = json!({ "name": "Tea", "regular_price": "30", "status": "draft" });
    let made = app.post(&products).json(body).token(&program.access).await;
    assert_eq!(made.status(), 201, "{}", made.text());
    let tea = made.json()["id"].as_str().unwrap().to_owned();
    let gone = app
        .delete(format!("{products}/{tea}"))
        .json(json!({}))
        .token(&program.access)
        .await;
    // She hasn't let it trash anything, and that holds here too.
    assert!(gone.text().contains("can't trash this"), "{}", gone.text());
    app.get("/api/v1/content/page").token(&program.access).await.assert_ok();
    assert_eq!(program.request("tools/list", json!({})).await.status(), 401);

    let less = connect(ann, &USUAL).await;
    assert_eq!(app.get(&products).token(&less.access).await.status(), 403);
    let nobody = ann.send(app.get(&products).token("componentor_access_0")).await;
    assert_eq!(nobody.status(), 401);
    nobody.assert_header_contains("www-authenticate", "/oauth-protected-resource/api/v1\"");
}

/// Everybody sees what it costs and whether there is any, on the product's own page and in a list.
async fn on_pages(ann: &mut Browser<'_>, shirt: &str) {
    let app = ann.app;
    let page = app.get("/product/bread").await;
    page.assert_ok()
        .assert_see("Bread</h1>")
        .assert_see("NOK\u{a0}49.50")
        .assert_see("NOK\u{a0}59.00")
        .assert_see("Rye, baked today")
        .assert_see("2 left");
    app.get("/product/shirt")
        .await
        .assert_ok()
        .assert_see("NOK\u{a0}249.00")
        .assert_see("NOK\u{a0}279.00")
        .assert_see("Large");
    let list = json!({ "root": [{ "type": "shop/products", "slots": { "default": [{
        "type": "core/entries", "props": { "type": "product", "number": 12 },
        "slots": { "default": [
            { "type": "core/heading", "props": { "level": 3, "text": "" }, "style": { "from": { "text": "{entry.title}" } } },
            { "type": "shop/price" },
        ] },
    }] } }] });
    let entry = ann
        .api("/content/page", json!({ "title": "Our things", "content": list }))
        .await;
    ann.act(&entry, "publish").await;
    app.get("/our-things")
        .await
        .assert_ok()
        .assert_see(">Shirt</")
        .assert_see("NOK\u{a0}49.50")
        .assert_see("NOK\u{a0}249.00");

    // Where it's written, with its parts, its panel and its own places in the menu.
    let page = ann.get(&format!("/dashboard/entries/{shirt}")).await;
    page.assert_ok()
        .assert_see("<summary>Inventory</summary>")
        .assert_see("<summary>Variations</summary>")
        .assert_see("<h2 id=\"panel-name\">Stock and variations</h2>");
    let home = ann.get("/dashboard/plugins/shop/pages/home").await;
    home.assert_ok().assert_see(">Home<").assert_see("Bread");
    let menu = home.text();
    let (_, menu) = menu.split_once("<li class=\"side-group\">").unwrap();
    let (menu, _) = menu.split_once("</ul></li>").unwrap();
    let places: Vec<_> = menu
        .split("href=\"/dashboard/")
        .skip(1)
        .map(|one| one.split('"').next().unwrap())
        .collect();
    let types = ["", "_attribute", "_brand", "_category", "_tag"].map(|name| format!("content/product{name}"));
    let pages = [
        "home",
        "orders",
        "customers",
        "coupons",
        "shipping",
        "taxes",
        "payments",
    ];
    assert_eq!(places[..7], pages.map(|name| format!("plugins/shop/pages/{name}")));
    assert_eq!(places[7..], types);
}

/// Somebody who buys, without scripts: they get a page, and send the form on it.
#[derive(Default)]
struct Visitor {
    cookie: Option<String>,
}

fn from(html: &str, form: &str) -> String {
    let html = html.replace("&#x2f;", "/");
    let (_, form) = html
        .split_once(&format!("action=\"/p/shop/{form}\""))
        .unwrap_or_else(|| panic!("no form to {form} in {html}"));
    let (_, from) = form.split_once("name=\"_from\" value=\"").unwrap();
    from.split('"').next().unwrap().to_owned()
}

impl Visitor {
    async fn look(&self, app: &Application, path: &str) -> TestResponse {
        let request = app.get(path);
        match &self.cookie {
            Some(cookie) => request.header("cookie", cookie.clone()).await,
            None => request.await,
        }
    }

    /// Send the form that is on this page, and give where they come to.
    async fn send(&mut self, app: &Application, page: &str, form: &str, fields: &[(&str, &str)]) -> String {
        let html = self.look(app, page).await.text();
        let from = from(&html, form);
        let fields = [&[("_from", from.as_str())], fields].concat();
        let request = app
            .post(format!("/p/shop/{form}"))
            .form(&fields)
            .header("sec-fetch-site", "same-origin");
        let answer = match &self.cookie {
            Some(cookie) => request.header("cookie", cookie.clone()).await,
            None => request.await,
        };
        assert_eq!(answer.status().as_u16(), 303, "{}", answer.text());
        if let Some(cookie) = answer.header("set-cookie") {
            self.cookie = Some(cookie.split(';').next().unwrap().to_owned());
        }
        answer.header("location").unwrap().to_owned()
    }
}

const FORM: &[(&str, &str)] = &[
    ("email", "bo@example.com"),
    ("first-name", "Bo"),
    ("last-name", "Dahl"),
    ("address-1", "1 Harbour Street"),
    ("postcode", "0150"),
    ("city", "Oslo"),
    ("country", "NO"),
];

/// The provider, as this computer plays it: one page to pay on, which somebody has paid on or not.
#[derive(Default)]
struct Till {
    order: String,
    amount: i64,
    is_paid: bool,
    back: Vec<Value>,
}

fn part<'a>(request: &'a str, name: &str) -> Option<&'a str> {
    let body = request.split_once("\r\n\r\n")?.1;
    body.split('&')
        .find_map(|one| one.strip_prefix(name)?.strip_prefix('='))
}

impl Till {
    fn answers(&mut self, request: &str) -> (u16, String) {
        if !request.contains("Bearer rk_test_made_up") {
            return (401, "{}".to_owned());
        }
        if request.starts_with("POST /v1/refunds") {
            let amount = part(request, "amount").unwrap();
            let refund = part(request, "metadata%5Brefund%5D").unwrap();
            self.back.push(
                json!({ "id": "re_1", "status": "succeeded", "amount": amount, "metadata": { "refund": refund } }),
            );
            return (200, self.back.last().unwrap().to_string());
        }
        if request.starts_with("GET /v1/refunds") {
            return (200, json!({ "data": self.back }).to_string());
        }
        if request.starts_with("POST /v1/checkout/sessions ") {
            part(request, "client_reference_id")
                .unwrap()
                .clone_into(&mut self.order);
            let amount = part(request, "line_items%5B0%5D%5Bprice_data%5D%5Bunit_amount%5D");
            self.amount = amount.unwrap().parse().unwrap();
        }
        let intent = self.is_paid.then(|| json!({ "id": "pi_1", "status": "succeeded" }));
        let session = json!({
            "id": "cs_test_1", "client_reference_id": self.order, "status": if self.is_paid { "complete" } else { "open" },
            "payment_status": if self.is_paid { "paid" } else { "unpaid" }, "payment_intent": intent,
            "amount_total": self.amount, "currency": "nok", "url": "https://pay.example/cs_test_1", "livemode": false,
        });
        (200, session.to_string())
    }
}

/// What the provider sends when something has happened there.
async fn hears(app: &Application, secret: &str) -> u16 {
    let body = json!({
        "type": "checkout.session.completed", "livemode": false, "data": { "object": { "id": "cs_test_1" } },
    })
    .to_string();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
    let tag = hmac::sign(&key, format!("{now}.{body}").as_bytes());
    let tag: String = tag.as_ref().iter().map(|byte| format!("{byte:02x}")).collect();
    let request = app
        .post("/p/stripe/webhook")
        .json(serde_json::from_str::<Value>(&body).unwrap())
        .header("stripe-signature", format!("t={now},v1={tag}"));
    request.await.status().as_u16()
}

/// Somebody pays with the other plugin. It counts when the provider says so, and only once, and a person pays it back.
async fn paid_at_a_provider(ann: &mut Browser<'_>, internet: &Internet) {
    const SETTINGS: &str = "/dashboard/plugins/stripe/settings";
    let app = ann.app;
    let till = Arc::new(Mutex::new(Till::default()));
    internet.name("api.stripe.com", &[internet.servers().0]);
    for path in ["", "/cs_test_1", "/cs_test_1/expire"].map(|end| format!("/v1/checkout/sessions{end}")) {
        let till = Arc::clone(&till);
        internet.page(
            &path,
            Says::Plays(Arc::new(move |request| till.lock().unwrap().answers(request))),
        );
    }
    let refunds = Arc::clone(&till);
    let refunds = Says::Plays(Arc::new(move |request| refunds.lock().unwrap().answers(request)));
    internet.page("/v1/refunds", refunds);

    let gateway = "/plugins/shop/payment_gateways/stripe";
    let (status, no) = ann.try_api(gateway, json!({ "enabled": true })).await;
    assert_eq!(status, 409, "it has no key yet: {no}");
    ann.sign_in().await;
    let live = [("set-secret_key", "sk_live_made_up")];
    ann.post(SETTINGS, &live)
        .await
        .assert_see("This is another kind of key");
    let keys = [
        ("set-secret_key", "rk_test_made_up"),
        ("set-webhook_secret", "whsec_made_up"),
    ];
    ann.post(SETTINGS, &keys).await.assert_redirect_to(SETTINGS);
    ann.api(gateway, json!({ "enabled": true })).await;
    let bread = ann.get_api(&format!("{API}?sku=B-1")).await[0]["id"].clone();
    let bread = format!("{API}/{}", bread.as_str().unwrap());
    ann.api(&bread, json!({ "stock_quantity": 1 })).await;

    let mut visitor = Visitor::default();
    let cart = visitor.send(app, "/product/bread", "add", &[("quantity", "1")]).await;
    assert_eq!(cart, "/p/shop/cart?language=en");
    let form = [FORM, &[("payment", "stripe"), ("total", "4950"), ("agrees", "yes")]].concat();
    let order = visitor.send(app, "/p/shop/checkout?language=en", "place", &form).await;
    assert!(order.starts_with("/p/shop/order?key="), "{order}");
    app.get(&order)
        .await
        .assert_see("This order waits for payment")
        .assert_see("href=\"https://pay.example/cs_test_1\"");
    assert_eq!(ann.get_api(&bread).await["stock_quantity"], 0, "it's held meanwhile");

    // Nothing that isn't signed counts, and what is signed only makes the plugin ask.
    till.lock().unwrap().is_paid = true;
    assert_eq!(hears(app, "whsec_wrong").await, 400);
    app.get(&order).await.assert_see("This order waits for payment");
    for _ in 0..2 {
        assert_eq!(hears(app, "whsec_made_up").await, 200);
    }
    app.get(&order).await.assert_see("Thank you for your order!");
    let paid = &ann.get_api("/plugins/shop/orders?status=processing").await[0];
    assert_eq!(
        (&paid["total"], &paid["transaction_id"]),
        (&json!("49.50"), &json!("pi_1")),
        "{paid}"
    );
    let id = paid["id"].as_str().unwrap().to_owned();
    let refunds = format!("/plugins/shop/orders/{id}/refunds");
    ann.api(&refunds, json!({ "amount": "49.50" })).await;
    assert_eq!(till.lock().unwrap().back.len(), 1);
    assert_eq!(till.lock().unwrap().back[0]["amount"], "4950");
    let back = ann.get_api(&format!("/plugins/shop/orders/{id}")).await;
    assert_eq!(back["status"], "refunded", "{back}");
    ann.api(&bread, json!({ "stock_quantity": 0 })).await;
}

/// Two put the last bread in their carts, and press the button at the same moment. One gets it, and the other is told.
async fn two_buy_the_last_one(ann: &mut Browser<'_>, world: &World) {
    let app = ann.app;
    let form = [FORM, &[("total", "9900"), ("agrees", "yes")]].concat();
    let page = app.get("/product/bread").await.text();
    assert!(
        !page.contains("/p/shop/add"),
        "nobody can buy before an administrator has opened"
    );
    let zone = ann
        .api(
            "/plugins/shop/shipping/zones",
            json!({ "name": "Home", "countries": "Norway" }),
        )
        .await;
    let methods = format!("/plugins/shop/shipping/zones/{}/methods", zone["id"].as_str().unwrap());
    ann.api(&methods, json!({ "title": "By post", "cost": "0" })).await;
    ann.api("/plugins/shop/payment_gateways/invoice", json!({ "enabled": true }))
        .await;

    // What it looks like in the cart, and what people agree to. The owner chooses both among what the site has.
    let photo = ann.upload("bread.jpg", photo(640, 480, 1)).await;
    let bread = ann.get_api(&format!("{API}?sku=B-1")).await[0]["id"].clone();
    let bread = format!("{API}/{}", bread.as_str().unwrap());
    ann.api(&bread, json!({ "images": [{ "id": photo["id"] }] })).await;
    let settings = "/dashboard/plugins/shop/settings";
    ann.sign_in().await;
    let draft = ann.write("page", "Returns", "Within 14 days").await;
    let returns = draft["translation_group"].as_str().unwrap().to_owned();
    let page = ann.get(settings).await;
    page.assert_ok().assert_see(">Our things</option>");
    assert!(!page.text().contains(">Returns</option>"), "nobody can open it yet");
    let no = ann.post(settings, &[("set-returns_page", &returns)]).await;
    no.assert_see("Choose one of these.");
    ann.act(&draft, "publish").await;
    let terms = ann.write("page", "Terms", "What we agree on").await;
    let terms = ann.act(&terms, "publish").await;
    let chosen = [
        ("set-returns_page", returns.as_str()),
        ("set-terms_page", terms["translation_group"].as_str().unwrap()),
    ];
    ann.post(settings, &chosen).await.assert_redirect_to(settings);
    let page = ann.get(settings).await.text();
    assert!(
        page.contains(&format!("<option value=\"{returns}\" selected>Returns</option>")),
        "{page}"
    );

    let (mut one, mut other) = (Visitor::default(), Visitor::default());
    for visitor in [&mut one, &mut other] {
        let to = visitor.send(app, "/product/bread", "add", &[("quantity", "2")]).await;
        assert_eq!(to, "/p/shop/cart?language=en");
        visitor
            .look(app, &to)
            .await
            .assert_ok()
            .assert_see("Bread is in the cart.")
            .assert_see("<span class=\"picture\"><img src=\"/media/")
            .assert_see("NOK\u{a0}99.00");
    }
    let checkout = "/p/shop/checkout?language=en";
    // What is typed stays, and says what is missing.
    let back = one
        .send(app, checkout, "place", &[("city", "Oslo"), ("total", "9900")])
        .await;
    one.look(app, &back)
        .await
        .assert_see("value=\"Oslo\"")
        .assert_see("This must be filled in.")
        .assert_see("<a href=\"/terms\">terms of sale</a>")
        .assert_see("<a href=\"/returns\">Returns and the right to cancel</a>")
        .assert_see("You must agree to this before you order.");
    // One that visitors can't open is asked about no more, and people can order.
    let terms = ann.act(&terms, "unpublish").await;
    let page = one.look(app, checkout).await.text();
    assert!(!page.contains("terms of sale") && page.contains("/returns"), "{page}");
    ann.get(settings).await.assert_see("The page you chose before");
    ann.act(&terms, "publish").await;
    let (first, second) = tokio::join!(
        one.send(app, checkout, "place", &form),
        other.send(app, checkout, "place", &form)
    );
    let (order, no) = if first.starts_with("/p/shop/order") {
        (first, second)
    } else {
        (second, first)
    };
    assert!(order.starts_with("/p/shop/order?key="), "{order}");
    assert_eq!(no, "/p/shop/cart?language=en");
    let page = app.get(&order).await;
    page.assert_ok()
        .assert_see("Thank you for your order!")
        .assert_see("1001")
        .assert_see("Bo Dahl");
    page.assert_header("cache-control", "private, no-store");
    only_for_whoever_it_is_for(ann, &order).await;
    let orders = ann.get_api("/plugins/shop/orders").await;
    assert_eq!(orders.as_array().unwrap().len(), 1, "{orders}");
    let bread = ann.get_api(&format!("{API}?sku=B-1")).await;
    assert_eq!(bread[0]["stock_quantity"], 0, "{bread}");

    // In the dashboard, and somebody presses a button there.
    let list = ann.get("/dashboard/plugins/shop/pages/orders").await;
    list.assert_ok().assert_see("1001 Bo Dahl").assert_see("On hold");
    let id = orders[0]["id"].as_str().unwrap();
    let at = format!("/dashboard/plugins/shop/pages/orders?row={id}");
    ann.get(&at)
        .await
        .assert_ok()
        .assert_see("Order 1001")
        .assert_see("bo@example.com");
    let done = ann
        .api(&format!("/plugins/shop/orders/{id}"), json!({ "status": "completed" }))
        .await;
    assert_eq!(done["status"], "completed", "{done}");
    // It's turned off and becomes a newer one while somebody has something in the cart, and then that's there again.
    change(app, Wish::Off("shop".into())).await.unwrap();
    assert_eq!(one.look(app, "/p/shop/cart").await.status().as_u16(), 404);
    change(app, Wish::On("shop".into())).await.unwrap();
    install(app, &world.of_folder_as("shop", shop(), "99.0.0"))
        .await
        .unwrap();
    let mut texts = Vec::new();
    for visitor in [&one, &other] {
        texts.push(visitor.look(app, "/p/shop/cart?language=en").await.text());
    }
    let has = |what: &str| texts.iter().filter(|text| text.contains(what)).count();
    assert_eq!(
        (has("The cart is empty."), has("Sold out. Take it out.")),
        (1, 1),
        "{texts:?}"
    );
}

/// An order is for whoever has its key, and for those who may run the site.
async fn only_for_whoever_it_is_for(ann: &mut Browser<'_>, page: &str) {
    let app = ann.app;
    let id = ann.get_api("/plugins/shop/orders").await[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (_, key) = page.split_once("key=").unwrap();
    let key = key.split('&').next().unwrap();
    let other: String = key.chars().rev().collect();
    for wrong in [other.as_str(), &key[..63], id.as_str(), "1001", "%25", ""] {
        let page = app.get(format!("/p/shop/order?key={wrong}&language=en")).await;
        page.assert_see("There is no order here.");
        for part in ["1001", "Bo Dahl", "bo@example.com", "Harbour", "99.00"] {
            page.assert_dont_see(part);
        }
    }
    let mut bo = invited(ann, BO, "editor").await;
    bo.sign_in().await;
    for resource in [
        "orders",
        "customers",
        &format!("orders/{id}"),
        &format!("orders/{id}/notes"),
    ] {
        let path = format!("/api/v1/plugins/shop/{resource}");
        app.get(&path).await.assert_status(401);
        let request = app.get(&path).header("sec-fetch-site", "same-origin");
        bo.send(request).await.assert_status(403);
    }
    let change = bo
        .try_api(&format!("/plugins/shop/orders/{id}"), json!({ "status": "completed" }))
        .await;
    assert_eq!(change.0, 403, "{change:?}");
    for page in ["orders", "customers"] {
        bo.get(&format!("/dashboard/plugins/shop/pages/{page}?row={id}"))
            .await
            .assert_status(403);
    }
    let list = ann.get_api("/plugins/shop/orders").await;
    assert_eq!(list[0]["status"], "on-hold", "{list}");
}

/// What visitors see stays as it is, and nobody can change what is live. Then it goes on where it was.
async fn off_and_on(ann: &mut Browser<'_>) {
    let app = ann.app;
    change(app, Wish::Off("shop".into())).await.unwrap();
    for path in ["/product/bread", "/our-things"] {
        app.get(path).await.assert_ok().assert_see("NOK\u{a0}49.50");
    }
    assert_eq!(ann.send(app.get(format!("/api/v1{API}"))).await.status().as_u16(), 404);
    // A site that was set up while the plugin came has nobody who may do anything with its products. It comes right by itself.
    db::table("role_capabilities")
        .filter(col("capability").ends_with("_products"))
        .delete()
        .await
        .unwrap();
    change(app, Wish::On("shop".into())).await.unwrap();
    ann.api(API, json!({ "name": "Cake", "regular_price": "10" })).await;
    app.get("/product/bread").await.assert_ok().assert_see("NOK\u{a0}49.50");
    assert_eq!(ann.get_api(API).await.as_array().unwrap().len(), 3);
}

/// How many there are counts at once, so it takes the right to publish that product, whichever way somebody comes.
async fn who_says_how_many_there_are(ann: &mut Browser<'_>, shirt: &str) {
    let app = ann.app;
    ann.sign_in().await;
    ann.post("/dashboard/plugins/shop/tools", &[("tool", "set_stock")])
        .await;
    let bread = ann.get_api(&format!("{API}?sku=B-1")).await[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let bread_at = format!("{API}/{bread}");
    ann.api(&bread_at, json!({ "stock_quantity": 7 })).await;
    let variation = ann.get_api(&format!("{API}/{shirt}/variations")).await[0]["id"].clone();
    let variation_at = format!("{API}/{shirt}/variations/{}", variation.as_str().unwrap());
    ann.api(&variation_at, json!({ "manage_stock": true, "stock_quantity": 7 }))
        .await;
    for (who, role) in [
        (("Eve", "eve@example.com"), "contributor"),
        (("Tom", "tom@example.com"), "author"),
    ] {
        let mut other = invited(ann, who, role).await;
        for path in [&bread_at, &variation_at] {
            let (status, no) = other.try_api(path, json!({ "stock_quantity": 0 })).await;
            assert_eq!((status, &no["error"]["code"]), (403, &json!("refused")), "{role}: {no}");
        }
        let panel = format!("/dashboard/entries/{bread}/panel");
        other.post(&panel, &[("action", "save"), ("do-all", "0")]).await;
        let tool = Tool::connect(&mut other, &USUAL).await;
        for given in [
            json!({ "id": bread, "quantity": 0 }),
            json!({ "id": shirt, "variation": variation, "quantity": 0 }),
        ] {
            tool.try_call("shop__set_stock", given).await.unwrap_err();
        }
        for path in [&bread_at, &variation_at] {
            let now = ann.get_api(path).await;
            assert_eq!(now["stock_quantity"], 7, "{role}: {now}");
        }
        // One of their own is theirs to count: a contributor's waits for somebody to publish it.
        let own = json!({ "name": role, "regular_price": "10", "manage_stock": true, "stock_quantity": 4 });
        let (status, made) = other.try_api(API, own).await;
        let id = if role == "author" {
            assert_eq!(status, 201, "{made}");
            made["id"].clone()
        } else {
            assert_eq!(
                (status, &made["error"]["code"]),
                (422, &json!("not_published")),
                "{made}"
            );
            made["error"]["id"].clone()
        };
        let at = format!("{API}/{}", id.as_str().unwrap());
        let (status, now) = other.try_api(&at, json!({ "stock_quantity": 5 })).await;
        assert_eq!((status, &now["stock_quantity"]), (200, &json!(5)), "{now}");
    }
    // An AI that may not publish doesn't either, whoever it's for. Ann does it in the panel.
    let claude = Tool::connect(ann, &USUAL).await;
    let no = claude
        .try_call("shop__set_stock", json!({ "id": bread, "quantity": 0 }))
        .await
        .unwrap_err();
    assert!(no.as_str().unwrap().contains("may publish this product"), "{no}");
    let panel = format!("/dashboard/entries/{bread}/panel");
    ann.post(&panel, &[("action", "save"), ("do-all", "9"), ("was-all", "7")])
        .await;
    assert_eq!(ann.get_api(&bread_at).await["stock_quantity"], 9);
    app.get("/product/bread").await.assert_ok();
}
