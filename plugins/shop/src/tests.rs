use std::collections::BTreeMap;

use componentor_plugin_sdk::api::Asked;
use componentor_plugin_sdk::elements::Asked as Shown;
use componentor_plugin_sdk::entries::Written;
use componentor_plugin_sdk::pages::{self, About, Beside, Done, Part};
use componentor_plugin_sdk::tables::{Changes, Made, table};
use componentor_plugin_sdk::testing::Site;
use componentor_plugin_sdk::types::{Live, Saved, Saving};
use serde_json::{Map, Value, json};

use super::*;

mod buying;

const NOW: i64 = 1_798_000_000_000;

fn site() -> Site {
    Site::new(include_str!("../plugin.json")).at(NOW)
}

fn fields(fields: Value) -> Map<String, Value> {
    fields.as_object().unwrap().clone()
}

/// A T-shirt in two sizes and two colors, of which one isn't sold.
fn shirt() -> Value {
    json!({
        "product_type": "variable", "sku": "shirt", "manage_stock": true,
        "attributes": [
            { "_id": "a", "name": "Size", "options": "Small\nLarge", "variation": true },
            { "_id": "b", "name": "Color", "options": "Red\nBlue", "variation": true },
            { "_id": "c", "name": "Wool", "options": "No", "variation": false },
        ],
        "variations": [
            { "_id": "sr", "options": "Size: small\ncolor: Red", "regular_price": "249", "sku": "shirt-1" },
            { "_id": "lr", "options": "Size: Large\nColor: Red", "regular_price": "279,50", "sale_price": "199", "manage_stock": true },
            { "_id": "any", "options": "Size: Large", "regular_price": "300", "sold_out": true },
            { "_id": "no", "options": "Size: Small\nColor: Blue", "hidden": true },
        ],
    })
}

/// Ask the plugin about something that goes live, and write what it answers as the site does.
fn publish(group: &str, title: &str, written: Value) -> Result<(), String> {
    let live = Live {
        id: format!("entry-{group}"),
        language: "en".to_owned(),
        title: title.to_owned(),
        slug: group.to_owned(),
        published_at: Some(NOW),
        fields: fields(written),
        ..Live::default()
    };
    let saving = Saving {
        group: group.to_owned(),
        ty: "product".to_owned(),
        after: vec![live],
        language: "en".to_owned(),
        ..Saving::default()
    };
    match product::keep(saving).unwrap() {
        Saved::Keep(changes) => {
            assert!(matches!(changes.make().unwrap(), Made::All(_)));
            Ok(())
        }
        Saved::No(why) => Err(why),
    }
}

fn on(group: &str, language: &str) -> Shown {
    let entry = json!({ "id": format!("entry-{group}"), "type": "product", "language": language, "title": "", "address": null });
    let asked = json!({ "element": { "type": "shop/price" }, "language": language, "entry": entry });
    serde_json::from_value(asked).unwrap()
}

/// With the spaces that don't break written as others.
fn plain(value: Value) -> Value {
    serde_json::from_str(&value.to_string().replace('\u{a0}', " ")).unwrap()
}

#[test]
fn what_makes_no_sense_never_goes_live() {
    let simple = |more: Value| {
        let mut all = json!({ "product_type": "simple", "regular_price": "249" });
        all.as_object_mut().unwrap().extend(fields(more));
        all
    };
    let variable = |change: &dyn Fn(&mut Value)| {
        let mut all = shirt();
        change(&mut all);
        all
    };
    site().run(|| {
        for (written, says) in [
            (simple(json!({ "regular_price": "cheap" })), "“cheap” isn’t a price"),
            (simple(json!({ "sale_price": "249" })), "must be lower"),
            (
                simple(json!({ "regular_price": null, "sale_price": "5" })),
                "but no price",
            ),
            (
                simple(
                    json!({ "date_on_sale_from": "2026-12-30T10:00:00Z", "date_on_sale_to": "2026-12-30T09:00:00Z" }),
                ),
                "ends before it begins",
            ),
            (
                simple(json!({ "product_type": "external", "external_url": "http://a.example" })),
                "https://",
            ),
            (variable(&|all| all["attributes"] = json!([])), "Use it for variations"),
            (
                variable(&|all| all["attributes"][0]["options"] = json!(" ")),
                "“Size” has no choices",
            ),
            (
                variable(&|all| all["attributes"][1]["name"] = json!("size")),
                "“size” is there twice",
            ),
            (
                variable(&|all| all["variations"][0]["options"] = json!("Size: Huge")),
                "“Size: Huge” isn’t one",
            ),
            (
                variable(&|all| all["variations"][0]["options"] = json!("Wool: No")),
                "“Wool” isn’t an attribute",
            ),
            (
                variable(&|all| all["variations"][2]["options"] = json!("Color: Red\nSize: Large")),
                "“Large, Red” is there twice",
            ),
            (
                variable(&|all| all["variations"][1]["sale_price"] = json!("400")),
                "Large, Red: The price on sale",
            ),
            (
                variable(&|all| all["variations"][0]["sku"] = json!("shirt")),
                "the SKU “shirt”",
            ),
        ] {
            let why = publish("7", "Shirt", written).unwrap_err();
            assert!(why.contains(says), "{says}: {why}");
        }
        assert_eq!(table("products").count().unwrap(), 0);
        publish("7", "Shirt", shirt()).unwrap();
        // The same one again is no other, and somebody else's SKU is.
        publish("7", "Shirt", shirt()).unwrap();
        let why = publish("8", "Cap", simple(json!({ "sku": "shirt-1" }))).unwrap_err();
        assert!(why.contains("“shirt-1”"), "{why}");
        assert_eq!(
            (table("products").count().unwrap(), table("variations").count().unwrap()),
            (1, 4)
        );
    });
}

#[test]
fn visitors_see_what_it_costs_and_whether_it_is_there() {
    let site = site();
    site.run(|| {
        let bread = json!({
            "product_type": "simple", "regular_price": "1249,5", "sale_price": "1000", "manage_stock": true, "weight": 0.5,
            "date_on_sale_to": "2026-12-24T00:00:00Z", "low_stock_amount": 3,
        });
        publish("1", "Bread", bread).unwrap();
        publish("7", "Shirt", shirt()).unwrap();
        let price = |group: &str, language: &str| plain(elements::price(on(group, language)).unwrap());
        assert_eq!(price("1", "nb"), json!({ "price": "1 000,00 kr", "before": "1 249,50 kr", "differs": false }));
        assert_eq!(price("7", "en"), json!({ "price": "NOK 199.00", "before": null, "differs": true }));
        assert_eq!(price("9", "en"), json!({}));

        let says = |group: &str| elements::in_stock(on(group, "en")).unwrap()["text"].clone();
        assert_eq!((says("1"), says("7")), (json!("Sold out"), json!("Sold out")));
        stock::write("1", &[("1".to_owned(), 3)]).unwrap();
        stock::write("7", &[("7".to_owned(), 50), (stock::item("7", "lr"), 1)]).unwrap();
        assert_eq!((says("1"), says("7")), (json!("Only 3 left"), json!("In stock")));

        let choices = plain(elements::choices(on("7", "en")).unwrap());
        assert_eq!(
            choices,
            json!({ "choices": [
                { "name": "Small, Red", "price": "NOK 249.00", "before": null, "stock": "In stock", "is_out": false },
                { "name": "Large, Red", "price": "NOK 199.00", "before": "NOK 279.50", "stock": "Only 1 left", "is_out": false },
                { "name": "Large, Any Color", "price": "NOK 300.00", "before": null, "stock": "Sold out", "is_out": true },
            ] })
        );
        let facts = plain(elements::facts(on("1", "nb")).unwrap());
        assert_eq!(facts, json!({ "facts": [{ "name": "Vekt", "text": "0,5 kg" }] }));
        assert_eq!(elements::buy(on("1", "en")).unwrap(), json!({}));

        let page = home::show(pages::Asked { language: "en".to_owned(), ..pages::Asked::default() }).unwrap();
        let rows = page.parts.iter().rev().find_map(|part| match part {
            Part::Table(table) => Some(serde_json::to_value(&table.rows).unwrap()),
            _ => None,
        });
        assert_eq!(rows.unwrap().as_array().unwrap().len(), 2, "{page:?}");
    });
    // The sale is over.
    site.wait(40 * 24 * 60 * 60 * 1_000);
    site.run(|| {
        let price = plain(elements::price(on("1", "nb")).unwrap());
        assert_eq!(
            price,
            json!({ "price": "1 249,50 kr", "before": null, "differs": false })
        );
    });
}

#[test]
fn an_attribute_of_the_shop_has_its_own_words_in_each_language() {
    site().run(|| {
        let live = |id: &str, language: &str, title: &str, terms: [&str; 2]| Live {
            id: id.to_owned(),
            language: language.to_owned(),
            title: title.to_owned(),
            fields: fields(json!({ "terms": [{ "_id": "s", "name": terms[0] }, { "_id": "l", "name": terms[1] }] })),
            ..Live::default()
        };
        let saving = Saving {
            group: "size".to_owned(),
            ty: "product_attribute".to_owned(),
            after: vec![
                live("size-en", "en", "Size", ["Small", "Large"]),
                live("size-nb", "nb", "Størrelse", ["Liten", "Stor"]),
            ],
            language: "en".to_owned(),
            ..Saving::default()
        };
        let Saved::Keep(changes) = attributes::keep(saving).unwrap() else {
            panic!()
        };
        changes.make().unwrap();
        let product = json!({
            "product_type": "variable", "attributes": [{ "attribute": "size-en", "variation": true }],
            "variations": [{ "_id": "a", "options": "Size: Large", "regular_price": "10" }],
        });
        publish("7", "Shirt", product).unwrap();
        let name = |language: &str| elements::choices(on("7", language)).unwrap()["choices"][0]["name"].clone();
        assert_eq!((name("en"), name("nb")), (json!("Large"), json!("Stor")));
        let facts = elements::facts(on("7", "nb")).unwrap();
        assert_eq!(
            facts,
            json!({ "facts": [{ "name": "Størrelse", "text": "Liten, Stor" }] })
        );
        // One that isn't live can't be used.
        let product = json!({ "attributes": [{ "attribute": "other" }] });
        assert!(publish("8", "Cap", product).unwrap_err().contains("isn’t published"));
    });
}

fn written(id: &str, title: &str, status: &str, all: Value) -> Written {
    Written {
        id: id.to_owned(),
        group: format!("group-{id}"),
        ty: "product".to_owned(),
        language: "en".to_owned(),
        version: "1".to_owned(),
        status: status.to_owned(),
        title: title.to_owned(),
        fields: fields(all),
        ..Written::default()
    }
}

#[test]
fn the_panel_makes_variations_and_counts() {
    let mut start = shirt();
    start["variations"].as_array_mut().unwrap().truncate(2);
    let site = site().with_entries([written("shirt", "Shirt", "draft", start)]);
    let entry = About {
        id: "shirt".to_owned(),
        ..About::default()
    };
    let done = |values: &[(&str, &str)]| Beside {
        what: Done {
            language: "en".to_owned(),
            values: values
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect(),
            ..Done::default()
        },
        entry: Some(entry.clone()),
    };
    site.run(|| {
        let made = panel::make(done(&[])).unwrap();
        assert_eq!(
            made.says.as_deref(),
            Some("2 variations are in the draft. Give them prices.")
        );
        assert_eq!(
            panel::make(done(&[])).unwrap().says.as_deref(),
            Some("Every variation is there already.")
        );
        assert!(
            panel::price(done(&[("price", "x")]))
                .unwrap()
                .wrong
                .contains_key("price")
        );
        panel::price(done(&[("price", "99")])).unwrap();
        assert!(panel::save(done(&[("all", "many")])).unwrap().wrong.contains_key("all"));
        // By the variation itself, wherever somebody has moved it meanwhile.
        panel::save(done(&[("all", "12"), ("of_lr", "3")])).unwrap();
        let stock = stock::Stock::of("group-shirt").unwrap();
        assert_eq!(stock.quantity("group-shirt"), 12);
        assert_eq!(stock.quantity(&stock::item("group-shirt", "lr")), 3);
        // Two are sold while the page is open. Then 5 more come, and nobody writes over the sale.
        stock::write("group-shirt", &[("group-shirt".to_owned(), 10)]).unwrap();
        let mut more = done(&[("all", "17"), ("of_lr", "3")]);
        more.what.seen = [
            ("all".to_owned(), "12".to_owned()),
            ("of_lr".to_owned(), "3".to_owned()),
        ]
        .into();
        panel::save(more).unwrap();
        let stock = stock::Stock::of("group-shirt").unwrap();
        assert_eq!(
            (
                stock.quantity("group-shirt"),
                stock.quantity(&stock::item("group-shirt", "lr"))
            ),
            (15, 3)
        );
        let page = panel::show(Beside {
            what: pages::Asked {
                language: "en".to_owned(),
                ..pages::Asked::default()
            },
            entry: Some(entry.clone()),
        });
        assert!(format!("{:?}", page.unwrap()).contains("\"15\""));
    });
    let entry = site.entries().remove(0);
    let rows: Vec<_> = product::rows(&entry.fields, "variations").collect();
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().all(|row| row["regular_price"] == "99"), "{rows:?}");
}

fn ask(method: &str, path: &str, body: Value) -> (u16, Value) {
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let query: BTreeMap<String, String> = query
        .split('&')
        .filter_map(|one| one.split_once('='))
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect();
    let asked = Asked {
        method: method.to_owned(),
        resource: "products".to_owned(),
        path: path
            .split('/')
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect(),
        query,
        body,
        is_program: false,
        key: None,
        language: "en".to_owned(),
    };
    let answer = if method == "GET" {
        api::read(asked)
    } else {
        api::change(asked)
    };
    let answer = answer.unwrap();
    (answer.status, answer.body)
}

#[test]
fn programs_write_what_people_can() {
    let site = site();
    site.run(|| {
        let bread = json!({
            "name": "Bread", "regular_price": 49.5, "sale_price": "39", "sku": "b-1", "manage_stock": true, "stock_quantity": 7,
            "weight": "0.8", "dimensions": { "length": "30" }, "categories": [{ "id": "c" }], "images": [{ "id": "p" }, { "id": "q" }],
            "price": "sent back", "on_sale": true,
        });
        let (status, made) = ask("POST", "", bread);
        assert_eq!(status, 201, "{made}");
        assert_eq!(made["status"], "publish");
        let is = |name: &str, value: Value| assert_eq!(made[name], value, "{name}");
        is("price", json!("39.00"));
        is("regular_price", json!("49.50"));
        is("on_sale", json!(true));
        is("stock_quantity", json!(7));
        is("stock_status", json!("instock"));
        is("dimensions", json!({ "length": "30", "width": "", "height": "" }));
        is("images", json!([{ "id": "p" }, { "id": "q" }]));
        is("categories", json!([{ "id": "c" }]));
        let id = made["id"].as_str().unwrap();

        let (_, now) = ask("PUT", id, json!({ "sale_price": "", "stock_quantity": 0 }));
        assert_eq!((&now["price"], &now["stock_status"]), (&json!("49.50"), &json!("outofstock")), "{now}");
        for (body, code) in [
            (json!({ "colour": "red" }), "invalid"),
            (json!({ "manage_stock": "yes" }), "invalid"),
            (json!([]), "invalid"),
        ] {
            let (status, said) = ask("PUT", id, body);
            assert_eq!((status, &said["error"]["code"]), (422, &json!(code)), "{said}");
        }
        assert_eq!(ask("POST", "", json!({ "sku": "x" })).0, 422);
        assert_eq!(ask("GET", "nothing", Value::Null).0, 404);
        assert_eq!(ask("GET", "categories", Value::Null), (200, json!([])));

        let (_, all) = ask("POST", "batch", json!({ "create": [{ "name": "Cake" }, {}], "delete": [id] }));
        assert_eq!(all["create"][0]["name"], "Cake");
        assert!(all["create"][1]["error"].is_object(), "{all}");
        assert_eq!(all["delete"][0]["status"], "trash");
        assert_eq!(ask("POST", "batch", json!({ "delete": vec!["x"; 51] })).0, 422);

        let (status, shirt) = ask("POST", "", json!({
            "name": "Shirt", "type": "variable", "status": "draft",
            "attributes": [{ "name": "Size", "options": ["S", "L"], "variation": true }],
        }));
        assert_eq!((status, &shirt["status"]), (201, &json!("draft")), "{shirt}");
        let at = format!("{}/variations", shirt["id"].as_str().unwrap());
        let large = json!({ "regular_price": "10", "attributes": [{ "name": "Size", "option": "L" }], "manage_stock": true, "stock_quantity": 4 });
        let (status, large) = ask("POST", &at, large);
        assert_eq!((status, &large["price"], &large["stock_quantity"]), (201, &json!("10.00"), &json!(4)), "{large}");
        let one = format!("{at}/{}", large["id"].as_str().unwrap());
        let (_, hidden) = ask("PUT", &one, json!({ "status": "private", "stock_quantity": 5 }));
        assert_eq!((&hidden["status"], &hidden["stock_quantity"]), (&json!("private"), &json!(5)));
        assert_eq!(ask("DELETE", &one, Value::Null).0, 200);
        assert_eq!(ask("GET", &one, Value::Null).0, 404);
        assert_eq!(ask("GET", &at, Value::Null), (200, json!([])));
    });
}

#[test]
fn lists_come_from_what_is_live() {
    let entries = [("1", "Bread"), ("2", "Cake"), ("3", "Rolls")];
    let site = site().with_entries(entries.map(|(id, title)| {
        let mut one = written(
            id,
            title,
            "publish",
            json!({ "regular_price": "10", "sku": format!("s{id}") }),
        );
        one.id = format!("entry-{id}");
        one.group = id.to_owned();
        one
    }));
    site.run(|| {
        for (id, title) in entries {
            let price = 40 - 10 * id.parse::<i64>().unwrap();
            let fields = json!({ "regular_price": price.to_string(), "sku": format!("s{id}"), "categories": if id == "3" { json!(["c"]) } else { json!([]) } });
            publish(id, title, fields).unwrap();
        }
        let names = |query: &str| {
            let (_, all) = ask("GET", query, Value::Null);
            let names = all.as_array().unwrap().iter().map(|one| one["name"].as_str().unwrap().to_owned());
            names.collect::<Vec<_>>().join(" ")
        };
        assert_eq!(names("?orderby=title"), "Bread Cake Rolls");
        assert_eq!(names("?orderby=price&order=asc"), "Rolls Cake Bread");
        assert_eq!(names("?orderby=title&per_page=2&page=2"), "Rolls");
        assert_eq!((names("?sku=s2"), names("?category=c")), ("Cake".to_owned(), "Rolls".to_owned()));
        assert_eq!(names("?type=variable"), "");
        let found = tools::find(serde_json::from_value(json!({ "search": "ca" })).unwrap()).unwrap();
        assert_eq!(found["products"][0]["name"], "Cake", "{found}");
    });
}

#[test]
fn what_an_ai_changes_waits_for_a_person() {
    let live = written(
        "1",
        "Bread",
        "publish",
        json!({ "regular_price": "10", "manage_stock": true }),
    );
    site().with_entries([live]).run(|| {
        let save = |given: Value| tools::save(fields(given));
        let now = save(json!({ "id": "1", "regular_price": "12" })).unwrap();
        assert_eq!(
            (&now["regular_price"], &now["has_changes"]),
            (&json!("12.00"), &json!(true))
        );
        let now = save(json!({ "id": "1", "publish": true })).unwrap();
        assert_eq!(now["has_changes"], false);
        assert_eq!(save(json!({ "name": "Cake" })).unwrap()["status"], "draft");
        assert!(save(json!({ "regular_price": "12" })).is_err());
        let set = |given: Value| tools::set_stock(serde_json::from_value(given).unwrap());
        assert_eq!(set(json!({ "id": "1", "quantity": 4 })).unwrap()["is_counted"], true);
        assert!(set(json!({ "id": "1", "variation": "x", "quantity": 4 })).is_err());
        assert_eq!(
            tools::get(serde_json::from_value(json!({ "id": "1" })).unwrap()).unwrap()["stock_quantity"],
            4
        );
    });
}

/// How many there are counts at once, for all languages of a product, so it takes the right to publish those that visitors see.
#[test]
fn only_who_may_publish_a_product_says_how_many_there_are() {
    let may = |actions: &[&str]| actions.iter().map(|&action| action.to_owned()).collect::<Vec<_>>();
    let entry = |id: &str, group: &str, language: &str, status: &str, allowed: &[&str]| Written {
        group: group.to_owned(),
        language: language.to_owned(),
        allowed: may(allowed),
        ..written(
            id,
            "Shirt",
            status,
            json!({
                "product_type": "variable", "manage_stock": true,
                "variations": [{ "_id": "lr", "options": "Size: Large", "manage_stock": true }],
            }),
        )
    };
    let (reads, writes, all) = (&["read"][..], &["read", "edit"][..], &["read", "edit", "publish"][..]);
    let entries = [
        // Somebody else's, which visitors see in two languages.
        entry("theirs", "one", "en", "publish", reads),
        // Their own translation of it, also when they may publish that.
        entry("mine", "one", "nb", "draft", all),
        entry("also", "one", "sv", "publish", all),
        // Their own, which nobody sees yet, and somebody else's.
        entry("new", "two", "en", "draft", writes),
        entry("other", "three", "en", "draft", reads),
        // Their own, which is live, and which they may or may not publish.
        entry("live", "four", "en", "publish", all),
        entry("no", "five", "en", "publish", reads),
    ];
    let site = site().with_entries(entries.clone());
    site.run(|| {
        for one in entries.iter().filter(|one| one.status == "publish") {
            let row = Changes::new().insert("product_pages", |row| {
                let row = row.set("entry", one.id.as_str()).set("product", one.group.as_str());
                row.set("language", one.language.as_str())
            });
            row.make().unwrap();
        }
        for one in &entries {
            let may = ["new", "live"].contains(&one.id.as_str());
            let (id, group) = (one.id.as_str(), one.group.as_str());
            let now = || {
                let stock = stock::Stock::of(group).unwrap();
                (stock.quantity(group), stock.quantity(&stock::item(group, "lr")))
            };
            stock::write(group, &[(group.to_owned(), 7), (stock::item(group, "lr"), 7)]).unwrap();
            // An AI tool.
            let tool = |given: Value| tools::set_stock(serde_json::from_value(given).unwrap());
            for given in [
                json!({ "id": id, "quantity": 1 }),
                json!({ "id": id, "variation": "lr", "quantity": 1 }),
            ] {
                let said = tool(given);
                assert_eq!(said.is_ok(), may, "{id}: {said:?}");
            }
            assert_eq!(now(), if may { (1, 1) } else { (7, 7) }, "{id}");
            // A program. What else it sends isn't written either.
            let program = |path: &[&str]| {
                let body = json!({ "stock_quantity": 2, "sku": "S" });
                api::change(Asked {
                    method: "PUT".to_owned(),
                    resource: "products".to_owned(),
                    path: path.iter().map(|&part| part.to_owned()).collect(),
                    body,
                    language: "en".to_owned(),
                    ..Asked::default()
                })
                .unwrap()
            };
            for path in [&[id, "variations", "lr"][..], &[id][..]] {
                let said = program(path);
                assert_eq!(said.status, if may { 200 } else { 403 }, "{id}: {said:?}");
            }
            assert_eq!(now(), if may { (2, 2) } else { (7, 7) }, "{id}");
            if !may {
                let kept = site.entries().into_iter().find(|kept| kept.id == *id).unwrap();
                assert_eq!(kept.fields, one.fields);
            }
            // The panel beside it.
            let beside = Some(About {
                id: id.to_owned(),
                ..About::default()
            });
            let typed = Done {
                language: "en".to_owned(),
                values: [("all".to_owned(), "3".to_owned()), ("of_lr".to_owned(), "3".to_owned())].into(),
                ..Done::default()
            };
            let said = panel::save(Beside {
                what: typed,
                entry: beside.clone(),
            });
            assert_eq!(said.unwrap().is_problem, !may, "{id}");
            assert_eq!(now(), if may { (5, 5) } else { (7, 7) }, "{id}");
            let page = panel::show(Beside {
                what: pages::Asked {
                    language: "en".to_owned(),
                    ..pages::Asked::default()
                },
                entry: beside,
            });
            let page = format!("{:?}", page.unwrap());
            assert_eq!(page.contains("Save the number"), may, "{id}: {page}");
        }
    });
}

/// The site does this before it installs the shop, when there is nothing in it yet.
#[test]
fn every_function_works_in_an_empty_shop() {
    site().try_examples(call_by_name);
}
