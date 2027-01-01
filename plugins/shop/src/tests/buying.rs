//! What happens from the button on a product to an order that is done.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use componentor_plugin_sdk::addresses::{Answer, Came, What};
use componentor_plugin_sdk::api::{Answer as Said, Asked};
use componentor_plugin_sdk::elements::Asked as Shown;
use componentor_plugin_sdk::entries::Listed;
use componentor_plugin_sdk::offers::{Answered, Told};
use componentor_plugin_sdk::pages::{self, Done, Part};
use componentor_plugin_sdk::tables::{Changes, col, table};
use componentor_plugin_sdk::testing::Site;
use componentor_plugin_sdk::times::Due;
use serde_json::{Value, json};

use super::{NOW, plain, publish, shirt, site};
use crate::orders::{NoRefund, Order, heard, pay_back};
use crate::paying::{News, Stands, State};
use crate::{carts, checkout, desk, orders, receipt, tidy, window};

const ANN: &str = "ann";
const BO: &str = "bo";

/// What stands in a form, and who sends it.
fn came(key: &str, from: Option<&str>, fields: &[(&str, &str)]) -> Came {
    let from = from.map(|group| {
        json!({
            "entry": { "id": format!("entry-{group}"), "type": "product", "language": "en", "address": null },
            "title": "Bread", "address": format!("/product/{group}"), "element": { "id": "1", "type": "shop/buy" },
        })
    });
    Came {
        method: "POST".to_owned(),
        language: "en".to_owned(),
        fields: fields
            .iter()
            .map(|(name, value)| ((*name).to_owned(), vec![(*value).to_owned()]))
            .collect(),
        from: from.map(|from| serde_json::from_value(from).unwrap()),
        key: Some(key.to_owned()),
        ..Came::default()
    }
}

fn to(answer: Answer) -> String {
    match answer.what {
        What::Redirect(to) => to,
        other => panic!("{other:?}"),
    }
}

fn element(key: Option<&str>, query: &[(&str, &str)]) -> Shown {
    let query: std::collections::BTreeMap<_, _> = query.iter().copied().collect();
    let asked = json!({ "element": { "type": "shop/x" }, "language": "en", "entry": null, "key": key, "query": query });
    serde_json::from_value(asked).unwrap()
}

fn cart(key: &str) -> Value {
    plain(carts::cart(element(Some(key), &[])).unwrap())
}

fn add(key: &str, group: &str, fields: &[(&str, &str)]) {
    assert_eq!(
        to(carts::add_to_cart(came(key, Some(group), fields)).unwrap()),
        "/p/shop/cart?language=en"
    );
}

fn done(row: Option<&str>, values: &[(&str, &str)]) -> Done {
    Done {
        language: "en".to_owned(),
        row: row.map(str::to_owned),
        values: values
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        ..Done::default()
    }
}

/// Bread for 100, of which there are five, and the shirts. Shipping is 50 in Norway, and free from 1000.
fn open(gateway: &str) {
    let bread = json!({ "product_type": "simple", "regular_price": "100", "manage_stock": true, "sku": "bread" });
    publish("1", "Bread", bread).unwrap();
    publish("7", "Shirt", shirt()).unwrap();
    crate::stock::write("1", &[("1".to_owned(), 5)]).unwrap();
    crate::stock::write("7", &[("7".to_owned(), 9), ("7:lr".to_owned(), 1)]).unwrap();
    let made = desk::rules::save_zone(done(None, &[("name", "Home"), ("countries", "Norway")])).unwrap();
    let zone = made.goes_to.unwrap()["row"].clone();
    let new = format!("{zone}.new");
    for (title, method, cost, minimum) in [
        ("By post", "flat_rate", "50", ""),
        ("Free", "free_shipping", "", "1000"),
    ] {
        let values = [
            ("title", title),
            ("method", method),
            ("cost", cost),
            ("minimum", minimum),
        ];
        let made = desk::rules::save_method(done(Some(&new), &values)).unwrap();
        assert!(!made.is_problem, "{made:?}");
    }
    assert!(
        desk::rules::usual_taxes(done(None, &[]))
            .unwrap()
            .says
            .unwrap()
            .starts_with("4 ")
    );
    let made = desk::rules::turn_payment(done(Some(&format!("{gateway}:on")), &[])).unwrap();
    assert!(!made.is_problem, "{made:?}");
}

fn shop() -> Site {
    site()
        .setting("charges_tax", "yes")
        .setting("orders_to", "owner@example.com")
}

const ADDRESS: &[(&str, &str)] = &[
    ("email", "ann@example.com"),
    ("first-name", "Ann"),
    ("last-name", "Berg"),
    ("address-1", "1 Harbour Street"),
    ("postcode", "0150"),
    ("city", "Oslo"),
    ("country", "NO"),
];

fn place(key: &str, total: &str, more: &[(&str, &str)]) -> String {
    let fields = [ADDRESS, &[("total", total)], more].concat();
    to(checkout::order(came(key, None, &fields)).unwrap())
}

/// The order whose page somebody has come to.
fn order_at(page: &str) -> Order {
    let key = page.split_once("key=").unwrap_or_else(|| panic!("{page}")).1;
    Order::with_key(key.split('&').next().unwrap()).unwrap().unwrap()
}

fn left(item: &str) -> i64 {
    table("stock").filter(col("item").is(item)).sum("quantity").unwrap()
}

#[test]
fn somebody_buys_on_invoice_and_the_shop_sends_it() {
    let site = shop();
    site.run(|| {
        let buy = |group: &str| plain(crate::elements::buy(super::on(group, "en")).unwrap());
        publish(
            "1",
            "Bread",
            json!({ "product_type": "simple", "regular_price": "100" }),
        )
        .unwrap();
        assert_eq!(buy("1"), json!({}), "nobody can buy before there is a way to pay");
        open("invoice");
        assert_eq!(buy("1"), json!({ "can_buy": true, "has_quantity": true }));
        let kinds = buy("7")["kinds"].clone();
        let names: Vec<_> = kinds
            .as_array()
            .unwrap()
            .iter()
            .map(|one| (one["name"].as_str().unwrap(), one["is_out"] == true))
            .collect();
        // The one for any color is there for the color that has none of its own.
        assert_eq!(
            names,
            [("Small, Red", false), ("Large, Red", false), ("Large, Blue", true)]
        );
        let red = kinds[1]["value"].as_str().unwrap();

        add(ANN, "1", &[("quantity", "2")]);
        add(ANN, "1", &[("quantity", "1")]);
        add(ANN, "7", &[("quantity", "1"), ("kind", red)]);
        assert_eq!(cart(ANN)["said"], "Bread is in the cart.");
        let form = checkout::checkout(element(Some(ANN), &[])).unwrap();
        assert_eq!(form["said"], "", "only the cart says what is about the cart");
        add(ANN, "7", &[("quantity", "1"), ("kind", "nonsense")]);
        let now = cart(ANN);
        assert_eq!(
            (&now["said"], &now["is_fine"]),
            (&json!("Choose which one you want."), &json!(false))
        );
        let lines: Vec<_> = now["lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|one| (one["quantity"].clone(), one["total"].clone()))
            .collect();
        assert_eq!(
            lines,
            [(json!("3"), json!("NOK 300.00")), (json!("1"), json!("NOK 199.00"))]
        );
        assert_eq!(now["lines"][1]["options"], "Size: Large, Color: Red");
        let sums = |now: &Value| -> Vec<String> {
            let all = now["totals"].as_array().unwrap().iter();
            all.map(|one| format!("{} {}", one["name"].as_str().unwrap(), one["amount"].as_str().unwrap()))
                .collect()
        };
        assert_eq!(
            sums(&now),
            [
                "Subtotal NOK 499.00",
                "By post NOK 50.00",
                "Total NOK 549.00",
                "Of which VAT 25% NOK 109.80"
            ]
        );
        let small = carts::small_cart(element(Some(ANN), &[])).unwrap();
        assert_eq!(
            (
                &small["count"],
                carts::small_cart(element(None, &[])).unwrap()["count"].clone()
            ),
            (&json!("4"), Value::Null)
        );

        // A coupon, and one that there isn't.
        let coupon = [
            ("code", "Summer"),
            ("discount_type", "percent"),
            ("amount", "10"),
            ("usage_limit", "1"),
        ];
        assert!(!desk::rules::save_coupon(done(None, &coupon)).unwrap().is_problem);
        let change = |fields: &[(&str, &str)]| carts::change_cart(came(ANN, None, fields)).unwrap();
        change(&[("code", "winter")]);
        assert_eq!(cart(ANN)["coupon_wrong"], "There is no such coupon.");
        change(&[("code", " SUMMER ")]);
        assert!(
            sums(&cart(ANN)).contains(&"Coupon summer −NOK 49.90".to_owned()),
            "{}",
            cart(ANN)
        );

        // Somebody presses the button with nothing filled in, and what they have typed is still there.
        let back =
            to(checkout::order(came(ANN, None, &[("email", "ann@"), ("city", "Oslo"), ("total", "1")])).unwrap());
        assert_eq!(back, "/p/shop/checkout?language=en");
        let form = checkout::checkout(element(Some(ANN), &[])).unwrap();
        assert_eq!(
            (&form["city"], &form["email"], &form["city_wrong"]),
            (&json!("Oslo"), &json!("ann@"), &Value::Null)
        );
        assert!(
            form["email_wrong"].is_string() && form["first_name_wrong"].is_string(),
            "{form}"
        );
        assert_eq!(form["total"], "49910");
        // What they saw costs something else.
        assert_eq!(place(ANN, "54900", &[]), "/p/shop/checkout?language=en");
        let form = checkout::checkout(element(Some(ANN), &[])).unwrap();
        assert!(form["said"].as_str().unwrap().contains("another one now"), "{form}");
        assert_eq!(
            cart(ANN)["said"],
            "",
            "and only the checkout what is about the checkout"
        );
        assert_eq!(table("orders").count().unwrap(), 0);

        let page = place(
            ANN,
            "49910",
            &[("note", "Ring the bell"), ("to-city", "Bergen"), ("to-country", "NO")],
        );
        assert_eq!(page, "/p/shop/checkout?language=en", "a second address must be whole");
        let page = place(ANN, "49910", &[("note", "Ring the bell"), ("payment", "invoice")]);
        let order = order_at(&page);
        assert_eq!(
            (order.number, order.status.as_str(), order.total, order.total_tax),
            (Some(1001), "on-hold", 49_910, 9_982)
        );
        // They press it twice, and come to the same order.
        assert_eq!(place(ANN, "49910", &[]), page);
        assert_eq!((left("1"), left("7:lr"), left("7")), (2, 0, 9));
        assert_eq!(cart(ANN)["has_lines"], false);
        let seen = plain(receipt::show_order(element(None, &[("key", &order.key)])).unwrap());
        assert_eq!(
            (&seen["number"], &seen["is_open"], &seen["how"][0]["text"]),
            (&json!("1001"), &json!(false), &json!("Pay NOK 499.10"))
        );
        assert_eq!(
            receipt::show_order(element(None, &[("key", &order.order)])).unwrap()["is_there"],
            false
        );

        // The coupon was for one.
        add(BO, "1", &[]);
        carts::change_cart(came(BO, None, &[("code", "summer")])).unwrap();
        assert_eq!(cart(BO)["coupons"][0]["problem"], "This coupon can’t be used any more.");
        assert_eq!(place(BO, "1", &[]), "/p/shop/cart?language=en");

        // The money comes, and it's sent. Then it comes back.
        let press = |what: &str| desk::orders::turn(done(Some(&format!("{}:{what}", order.order)), &[])).unwrap();
        assert_eq!(press("paid").says.unwrap(), "The order is now: To be sent.");
        assert!(press("paid").is_problem);
        assert!(!press("completed").is_problem);
        assert!(press("cancelled").is_problem, "what is sent can't be cancelled");
        let back = |amount: &str, restock: &str| {
            let values = [("amount", amount), ("reason", "Too small"), ("restock", restock)];
            desk::orders::pay_back(done(Some(&order.order), &values)).unwrap()
        };
        assert!(back("500", "no").wrong.contains_key("amount"));
        assert!(!back("99,10", "yes").is_problem);
        assert_eq!(left("1"), 2, "only when all of it goes back");
        assert!(!back("400", "yes").is_problem);
        assert_eq!((left("1"), left("7:lr")), (5, 1));
        let after = Order::find(&order.order).unwrap().unwrap();
        assert_eq!((after.status.as_str(), after.refunded), ("refunded", 49_910));
        let refunds = after.refunds().unwrap();
        assert_eq!(refunds.iter().map(|one| one.total_tax).sum::<i64>(), order.total_tax);
        assert!(back("1", "no").wrong.contains_key("amount"));
        desk::orders::note(done(
            Some(&order.order),
            &[("text", "Sorry about that"), ("for_customer", "yes")],
        ))
        .unwrap();

        let opened = |row: &str| {
            desk::orders::show(pages::Asked {
                language: "en".to_owned(),
                query: [("row".to_owned(), row.to_owned())].into(),
            })
        };
        let page = opened(&order.order).unwrap();
        assert_eq!(page.title.unwrap(), "Order 1001");
        let list = opened("").unwrap();
        assert!(
            matches!(&list.parts[0], Part::Tabs(tabs) if tabs.len() == 2 && tabs[1].text == "Paid back"),
            "{list:?}"
        );
        let who = desk::customers::show(pages::Asked {
            language: "en".to_owned(),
            ..pages::Asked::default()
        })
        .unwrap();
        assert!(format!("{who:?}").contains("ann@example.com"), "{who:?}");
    });
    let subjects: Vec<_> = site
        .letters_to()
        .into_iter()
        .map(|(to, letter)| (to, letter.subject))
        .collect();
    let to_ann = |subject: &str| ("ann@example.com".to_owned(), format!("{subject} – The stall"));
    assert_eq!(
        subjects,
        [
            to_ann("Your order 1001"),
            to_ann("Your order 1001"),
            to_ann("Your order 1001 is done"),
            to_ann("Money back for order 1001"),
            to_ann("Money back for order 1001"),
            to_ann("About your order 1001"),
        ]
    );
    // Nobody knows yet whose address it is. When the money has come, the shop knows who it writes to.
    let first = &site.letters_to()[0].1.text;
    for typed in ["Ann", "Berg", "Harbour", "ann@example.com", "Ring the bell"] {
        assert!(!first.contains(typed), "{typed}: {first}");
    }
    let second = &site.letters_to()[1].1.text;
    for typed in ["Hello Ann!", "Ann Berg", "1 Harbour Street", "Note: Ring the bell"] {
        assert!(second.contains(typed), "{typed}: {second}");
    }
    for part in [
        "Hello!",
        "3 × Bread",
        "Shirt (Size: Large, Color: Red)",
        "Total: ",
        "Pay NOK",
        "order 1001",
        "https://stall.example/p/shop/order?key=",
    ] {
        assert!(first.contains(part), "{part}: {first}");
    }
    assert_eq!(site.letters().len(), 1);
    assert!(site.letters()[0].text.contains("Ring the bell"));
}

#[test]
fn the_last_one_is_sold_once_and_a_cart_says_what_has_changed() {
    let site = shop();
    site.run(|| {
        open("invoice");
        add(ANN, "1", &[("quantity", "5")]);
        add(BO, "1", &[("quantity", "3")]);
        assert_eq!(cart(BO)["checkout"], "/p/shop/checkout?language=en");
        let first = order_at(&place(ANN, "55000", &[]));
        assert_eq!(left("1"), 0);
        assert_eq!(place(BO, "35000", &[]), "/p/shop/cart?language=en");
        assert_eq!(cart(BO)["lines"][0]["problem"], "Sold out. Take it out.");
        assert_eq!(cart(BO)["checkout"], Value::Null);
        // It's free again when the first one is cancelled, once.
        let cancel = done(Some(&format!("{}:cancelled", first.order)), &[]);
        assert!(!desk::orders::turn(cancel.clone()).unwrap().is_problem);
        assert!(desk::orders::turn(cancel).unwrap().is_problem);
        assert_eq!(left("1"), 5);
        let second = order_at(&place(BO, "35000", &[]));
        assert_eq!((second.number, left("1")), (Some(1002), 2));
        // The first one can't come back: there aren't five.
        let again = desk::orders::turn(done(Some(&format!("{}:processing", first.order)), &[])).unwrap();
        assert_eq!(again.says.unwrap(), "The things are sold to others by now.");

        // A new price is the one that counts, and what isn't for sale any more is said.
        add(ANN, "1", &[]);
        let dearer = json!({ "product_type": "simple", "regular_price": "120", "manage_stock": true });
        publish("1", "Bread", dearer).unwrap();
        assert!(cart(ANN)["totals"][0]["amount"].as_str().unwrap().contains("120.00"));
        componentor_plugin_sdk::tables::Changes::new()
            .delete(table("products").filter(col("product").is("1")))
            .make()
            .unwrap();
        assert!(cart(ANN)["lines"][0]["problem"].as_str().unwrap().contains("any more"));
        let line = cart(ANN)["lines"][0]["id"].as_str().unwrap().to_owned();
        carts::change_cart(came(ANN, None, &[("remove", &line)])).unwrap();
        assert_eq!(cart(ANN)["has_lines"], false);
    });
}

/// Another plugin that takes payments, as the shop sees it.
#[derive(Default)]
struct Bank {
    says: RefCell<Value>,
    asked: RefCell<Vec<Value>>,
    is_silent: Cell<bool>,
}

fn with_bank(site: Site) -> (Site, Rc<Bank>) {
    let bank = Rc::new(Bank::default());
    let there = Rc::clone(&bank);
    let site = site.others("payment", move |about| {
        let said = if about["do"] == "about" {
            json!({ "title": { "en": "Card" }, "is_ready": true, "is_test": true })
        } else {
            there.asked.borrow_mut().push(about.clone());
            if there.is_silent.get() {
                return vec![Answered {
                    plugin: "bank".into(),
                    name: "Bank".into(),
                    said: Err("unknown: no answer".into()),
                }];
            }
            there.says.borrow().clone()
        };
        let said = if said["no"].is_string() {
            Err(said["no"].as_str().unwrap().to_owned())
        } else {
            Ok(said)
        };
        vec![Answered {
            plugin: "bank".into(),
            name: "Bank".into(),
            said,
        }]
    });
    (site, bank)
}

fn open_payment() -> Value {
    json!({ "state": "open", "payment": "pay-1", "link": "https://bank.example/pay-1" })
}

fn news(order: &Order, stands: Stands) -> bool {
    heard(
        "bank",
        &News {
            order: order.order.clone(),
            stands,
        },
    )
    .unwrap()
}

fn paid(order: &Order, transaction: &str, amount: i64) -> Stands {
    Stands {
        state: State::Paid,
        payment: Some("pay-1".to_owned()),
        transaction: Some(transaction.to_owned()),
        amount: Some(amount),
        currency: Some(order.currency.to_lowercase()),
        ..Stands::default()
    }
}

fn find(order: &Order) -> Order {
    Order::find(&order.order).unwrap().unwrap()
}

#[test]
fn a_provider_can_say_the_same_twice_late_or_in_the_wrong_order() {
    let (site, bank) = with_bank(shop());
    site.run(|| {
        open("bank");
        *bank.says.borrow_mut() = open_payment();
        add(ANN, "1", &[("quantity", "2")]);
        let order = order_at(&place(ANN, "25000", &[]));
        assert_eq!((order.status.as_str(), left("1")), ("pending", 3));
        assert_eq!(bank.asked.borrow()[0]["amount"], 25_000);
        let seen = receipt::show_order(element(None, &[("key", &order.key)])).unwrap();
        assert_eq!(
            (&seen["pay"], &seen["is_open"]),
            (&json!("https://bank.example/pay-1"), &json!(true))
        );

        // Nobody else can say it, and neither can an older payment close it.
        assert!(
            heard(
                "other",
                &News {
                    order: order.order.clone(),
                    stands: paid(&order, "t", 25_000)
                }
            )
            .is_err()
        );
        let closed = |payment: &str| Stands {
            state: State::Closed,
            payment: Some(payment.to_owned()),
            ..Stands::default()
        };
        assert!(!news(&order, closed("pay-0")));
        assert!(news(&order, paid(&order, "t-1", 25_000)));
        assert!(!news(&order, paid(&order, "t-1", 25_000)));
        // It's closed at the provider because it's paid, and that comes late.
        assert!(!news(&order, closed("pay-1")));
        let now = find(&order);
        assert_eq!(
            (now.status.as_str(), now.transaction_id.as_deref(), left("1")),
            ("processing", Some("t-1"), 3)
        );
        let notes = now.notes().unwrap().len();
        // A second payment is only noted, once.
        assert!(!news(&order, paid(&order, "t-2", 25_000)));
        assert!(!news(&order, paid(&order, "t-2", 25_000)));
        assert_eq!(find(&order).notes().unwrap().len(), notes + 1);

        // Another amount than it costs is nothing that is sent by itself.
        add(ANN, "1", &[]);
        let order = order_at(&place(ANN, "15000", &[]));
        assert!(news(&order, paid(&order, "t-3", 1)));
        assert_eq!(find(&order).status, "on-hold");

        // Nobody pays in time. The things go to somebody else, and then the money comes after all.
        add(ANN, "1", &[("quantity", "2")]);
        let late = order_at(&place(ANN, "25000", &[]));
        assert_eq!(left("1"), 0);
        site.wait(61 * 60_000);
        let come = || tidy(Due::default()).unwrap();
        bank.is_silent.set(true);
        come();
        assert_eq!(find(&late).status, "pending", "nobody knows whether it's paid");
        bank.is_silent.set(false);
        *bank.says.borrow_mut() = json!({ "state": "closed", "payment": "pay-1" });
        come();
        come();
        assert_eq!((find(&late).status.as_str(), left("1")), ("cancelled", 2));
        *bank.says.borrow_mut() = open_payment();
        add(BO, "1", &[]);
        let other = order_at(&place(BO, "15000", &[]));
        assert!(news(&late, paid(&late, "t-4", 25_000)));
        assert!(!news(&late, paid(&late, "t-4", 25_000)));
        let now = find(&late);
        assert_eq!(
            (now.status.as_str(), now.holds_stock, now.is_paid(), left("1")),
            ("on-hold", false, true, 1)
        );

        // The customer comes back before the provider has told anything.
        *bank.says.borrow_mut() =
            json!({ "state": "paid", "payment": "pay-1", "transaction": "t-5", "amount": 15_000, "currency": "NOK" });
        let back = to(receipt::pay(came(BO, None, &[("order", &other.key)])).unwrap());
        assert_eq!(back, other.page());
        assert_eq!(find(&other).status, "processing");
        assert!(matches!(
            receipt::pay(came(BO, None, &[("order", "x")])).unwrap().what,
            What::Page(_)
        ));

        // Money back, when nobody answers: it's asked for once more with the same name, and written once.
        bank.is_silent.set(true);
        assert!(matches!(
            pay_back(&other.order, 5_000, "", false).unwrap(),
            Err(NoRefund::Said(_))
        ));
        bank.is_silent.set(false);
        *bank.says.borrow_mut() = json!({ "transaction": "back-1" });
        come();
        let asked: Vec<Value> = bank
            .asked
            .borrow()
            .iter()
            .filter(|one| one["do"] == "refund")
            .map(|one| one["refund"].clone())
            .collect();
        assert_eq!((asked.len(), asked[0] == asked[1]), (2, true));
        come();
        let now = find(&other);
        assert_eq!(
            (now.refunded, now.refunds().unwrap()[0].status.as_str()),
            (5_000, "completed")
        );
        // And when it says no, nothing is paid back.
        *bank.says.borrow_mut() = json!({ "no": "The card is closed." });
        assert_eq!(
            pay_back(&other.order, 5_000, "", false).unwrap(),
            Err(NoRefund::Said("The card is closed.".to_owned()))
        );
        assert_eq!(find(&other).refunded, 5_000);
    });
    assert!(
        site.letters_to()
            .iter()
            .all(|(_, letter)| !letter.text.contains("is cancelled")),
        "nobody asked for a letter about that"
    );
}

#[test]
fn a_payment_that_did_not_start_can_be_tried_again() {
    let (site, bank) = with_bank(shop());
    site.run(|| {
        open("bank");
        *bank.says.borrow_mut() = json!({ "no": "The key is wrong." });
        add(ANN, "1", &[]);
        let order = order_at(&place(ANN, "15000", &[]));
        assert_eq!(
            (order.status.as_str(), order.payment_link.as_deref()),
            ("pending", None)
        );
        *bank.says.borrow_mut() = open_payment();
        receipt::pay(came(ANN, None, &[("order", &order.key)])).unwrap();
        assert_eq!(find(&order).payment_link.as_deref(), Some("https://bank.example/pay-1"));
        let tries: Vec<_> = bank.asked.borrow().iter().map(|one| one["attempt"].clone()).collect();
        assert_eq!(tries, [json!(1), json!(2)]);
        // The shop cancels it. Then the provider is told to stop first, and says that it was paid a moment ago.
        *bank.says.borrow_mut() =
            json!({ "state": "paid", "payment": "pay-1", "transaction": "t", "amount": 15_000, "currency": "nok" });
        let cancel = done(Some(&format!("{}:cancelled", order.order)), &[]);
        assert!(desk::orders::turn(cancel).unwrap().is_problem);
        assert_eq!(find(&order).status, "processing");
        assert_eq!(bank.asked.borrow().last().unwrap()["do"], "stop");
    });
}

/// The owner writes both pages. The shop only leads to them, and asks people whether they agree when there are terms.
#[test]
fn the_checkout_and_the_letters_lead_to_the_terms() {
    let page = |id: &str, language: &str, address: &str| Listed {
        id: id.to_owned(),
        address: address.to_owned(),
        language: language.to_owned(),
        ..Listed::default()
    };
    let pages = [
        page("t", "en", "/terms"),
        page("t", "nb", "/nb/vilkar"),
        page("r", "en", "/returns"),
    ];
    let form = || checkout::checkout(element(Some(ANN), &[])).unwrap();
    let hint = || {
        let home = crate::home::show(serde_json::from_value(json!({ "language": "en" })).unwrap()).unwrap();
        serde_json::to_string(&home).unwrap()
    };
    let without = shop();
    without.run(|| {
        open("invoice");
        add(ANN, "1", &[]);
        assert_eq!((&form()["terms"], &form()["returns"]), (&Value::Null, &Value::Null));
        assert!(place(ANN, "15000", &[]).starts_with("/p/shop/order?key="));
        assert!(hint().contains("about terms and returns"), "{}", hint());
    });
    assert!(!without.letters_to()[0].1.text.contains("Terms of sale"));

    let site = shop().published("page", pages);
    let site = site.setting("terms_page", "t").setting("returns_page", "r");
    site.run(|| {
        open("invoice");
        add(ANN, "1", &[]);
        assert_eq!(
            (&form()["terms"], &form()["returns"]),
            (&json!("/terms"), &json!("/returns"))
        );
        assert_eq!(place(ANN, "15000", &[]), "/p/shop/checkout?language=en");
        assert_eq!(form()["agrees_wrong"], "You must agree to this before you order.");
        assert!(place(ANN, "15000", &[("agrees", "yes")]).starts_with("/p/shop/order?key="));
        assert!(!hint().contains("about terms and returns"), "{}", hint());
    });
    let letter = &site.letters_to()[0].1.text;
    let links =
        "Terms of sale: https://stall.example/terms\nReturns and the right to cancel: https://stall.example/returns";
    assert!(letter.contains(links), "{letter}");
}

/// Anybody can order on invoice, or something that is free, with the address of somebody else.
#[test]
fn nobody_sends_their_own_words_to_a_stranger_through_the_shop() {
    const EVIL: &str = "https://evil.example";
    let typed = [
        ("email", "ann@example.com"),
        ("first-name", EVIL),
        ("last-name", EVIL),
        ("company", EVIL),
        ("address-1", EVIL),
        ("address-2", EVIL),
        ("postcode", "0150"),
        ("city", EVIL),
        ("country", "NO"),
        ("phone", EVIL),
        ("note", EVIL),
    ];
    for (language, hello) in [("en", "Hello!"), ("nb", "Hei!")] {
        for (product, total, begins) in [("1", "15000", orders::ON_HOLD), ("9", "0", orders::PROCESSING)] {
            for end in [orders::COMPLETED, orders::CANCELLED] {
                let site = shop();
                site.run(|| {
                    open("invoice");
                    let free = json!({ "product_type": "simple", "regular_price": "0", "virtual": true });
                    publish("9", "Booklet", free).unwrap();
                    add(ANN, product, &[]);
                    let fields = [&typed[..], &[("total", total)]].concat();
                    let form = Came {
                        language: language.to_owned(),
                        ..came(ANN, None, &fields)
                    };
                    let order = order_at(&to(checkout::order(form).unwrap()));
                    assert_eq!((order.status.as_str(), order.has_money()), (begins, false));
                    orders::add_note(&order, "We have a question.", true).unwrap();
                    let back = pay_back(&order.order, 100, "", false).unwrap();
                    assert!(
                        matches!(back, Err(NoRefund::NotPaid | NoRefund::TooMuch(0))),
                        "{back:?}"
                    );
                    orders::by_hand(&order.order, end, "").unwrap().unwrap();
                });
                let letters = site.letters_to();
                assert_eq!(letters.len(), 3, "{letters:?}");
                for (to, letter) in letters {
                    let all = format!("{}\n{}", letter.subject, letter.text);
                    assert_eq!(to, "ann@example.com");
                    assert!(!all.contains("evil"), "{all}");
                    assert!(letter.text.starts_with(hello), "{all}");
                    assert!(all.contains("https://stall.example/p/shop/order?key="), "{all}");
                }
                // The owner sees what somebody has typed.
                assert!(site.letters().iter().all(|letter| letter.text.contains(EVIL)));
            }
        }
    }
}

/// The language of an order is in the link to it, so a program can't write anything there.
#[test]
fn a_program_orders_only_in_a_language_that_the_shop_has() {
    for (wanted, is) in [("nb", "nb"), ("en https://evil.example", "en"), ("", "en")] {
        let site = shop();
        site.run(|| {
            open("invoice");
            let norwegian = Changes::new().insert("product_pages", |row| {
                let row = row.set("entry", "entry-nb").set("product", "1");
                row.set("language", "nb").set("title", "Brød")
            });
            norwegian.make().unwrap();
            let post = |resource: &str, path: &str, body: Value| {
                window::write(Asked {
                    method: "POST".to_owned(),
                    resource: resource.to_owned(),
                    path: path
                        .split('/')
                        .filter(|part| !part.is_empty())
                        .map(str::to_owned)
                        .collect(),
                    body,
                    language: "en".to_owned(),
                    key: Some(ANN.to_owned()),
                    query: [("language".to_owned(), wanted.to_owned())].into(),
                    ..Asked::default()
                })
                .unwrap()
            };
            assert_eq!(post("cart", "add-item", json!({ "id": "1" })).status, 201);
            let address = json!({
                "first_name": "Ann", "last_name": "Berg", "address_1": "1 Harbour Street", "postcode": "0150",
                "city": "Oslo", "country": "NO", "email": "ann@example.com",
            });
            let made = post(
                "checkout",
                "",
                json!({ "billing_address": address, "payment_method": "invoice" }),
            );
            assert_eq!(made.status, 201, "{made:?}");
            let order = Order::find(made.body["order_id"].as_str().unwrap()).unwrap().unwrap();
            assert_eq!(order.language, is);
        });
        let letter = &site.letters_to()[0].1.text;
        assert!(!letter.contains("evil"), "{letter}");
    }
}

/// The one of the variation if it has its own, and otherwise the one of the product.
#[test]
fn a_cart_shows_what_things_look_like() {
    shop().run(|| {
        open("invoice");
        let mut shirt = shirt();
        shirt["main_picture"] = json!({ "picture": "all", "description": "A shirt" });
        shirt["variations"][1]["picture"] = json!({ "picture": "red" });
        publish("7", "Shirt", shirt).unwrap();
        let kinds = crate::elements::buy(super::on("7", "en")).unwrap()["kinds"].clone();
        for kind in [0, 1] {
            add(ANN, "7", &[("kind", kinds[kind]["value"].as_str().unwrap())]);
        }
        add(ANN, "1", &[]);
        let checkout = checkout::checkout(element(Some(ANN), &[])).unwrap();
        for shown in [&cart(ANN), &checkout] {
            let lines = shown["lines"].as_array().unwrap();
            let pictures: Vec<_> = lines.iter().map(|line| &line["picture"]).collect();
            assert_eq!(pictures, [&json!("all"), &json!("red"), &Value::Null]);
        }
    });
}

#[test]
fn letters_that_could_not_be_sent_are_sent_later() {
    let site = shop().without_email();
    site.run(|| {
        open("invoice");
        add(ANN, "1", &[]);
        place(ANN, "15000", &[]);
        assert_eq!(
            table("order_emails")
                .filter(col("sent").is_empty(true))
                .count()
                .unwrap(),
            2
        );
        site.wait(5 * 60_000);
        tidy(Due::default()).unwrap();
        assert_eq!(
            table("order_emails")
                .filter(col("sent").is_empty(true))
                .count()
                .unwrap(),
            2
        );
        // Carts that nobody uses are forgotten.
        site.wait(31 * 24 * 60 * 60_000);
        tidy(Due::default()).unwrap();
        assert_eq!(
            (table("carts").count().unwrap(), table("orders").count().unwrap()),
            (0, 1)
        );
    });
}

fn call(key: &str, method: &str, path: &str, body: Value) -> Said {
    let (resource, path) = path.split_once('/').unwrap_or((path, ""));
    let asked = Asked {
        method: method.to_owned(),
        resource: resource.to_owned(),
        path: path
            .split('/')
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect(),
        body,
        language: "en".to_owned(),
        key: Some(key.to_owned()),
        ..Asked::default()
    };
    match (resource, method) {
        ("cart" | "checkout", "GET") => window::read(asked),
        ("cart" | "checkout", _) => window::write(asked),
        ("orders", "GET") => crate::admin::read_orders(asked),
        ("orders", _) => crate::admin::change_orders(asked),
        ("customers", _) => crate::admin::read_people(asked),
        (_, "GET") => crate::admin::read_rules(asked),
        _ => crate::admin::change_rules(asked),
    }
    .unwrap()
}

#[test]
fn a_shop_window_and_an_office_use_the_api() {
    let site = shop();
    site.run(|| {
        open("invoice");
        let put = |body: Value| call(ANN, "POST", "cart/add-item", body);
        let said = put(json!({ "id": "entry-1", "quantity": 2 }));
        assert_eq!((said.status, said.remember, &said.body["items"][0]["prices"]["price"]), (201, true, &json!(10_000)));
        assert_eq!(put(json!({ "id": "7", "variation": [{ "attribute": "size", "value": "large" }] })).status, 422);
        let shirt = put(json!({ "id": "7", "variation": [{ "attribute": "size", "value": "large" }, { "attribute": "Color", "value": "Red" }] }));
        assert_eq!((shirt.status, &shirt.body["items"][1]["variation_id"]), (201, &json!("lr")));
        assert_eq!(put(json!({ "id": "7", "variation_id": "sr" })).body["items_count"], 4);
        assert_eq!(put(json!({ "id": "7", "variation_id": "no" })).status, 422);
        assert_eq!(put(json!({ "id": "1", "quantity": 0 })).status, 422);
        let key = shirt.body["items"][1]["key"].clone();
        assert_eq!(call(ANN, "POST", "cart/remove-item", json!({ "key": key })).body["items_count"], 3);
        assert_eq!(call(ANN, "POST", "cart/apply-coupon", json!({ "code": "x" })).status, 422);
        assert_eq!(call(BO, "GET", "cart", Value::Null).body["items_count"], 0, "it's somebody else's");

        let address = json!({
            "first_name": "Ann", "last_name": "Berg", "address_1": "1 Harbour Street", "postcode": "0150", "city": "Oslo",
            "country": "no", "email": "ann@example.com",
        });
        let wrong = call(ANN, "POST", "checkout", json!({ "billing_address": { "country": "SE" } }));
        assert_eq!((wrong.status, wrong.body["error"]["fields"]["country"].as_str()), (422, Some("The shop doesn’t send to Sweden.")));
        let seen = call(ANN, "POST", "cart/update-customer", json!({ "billing_address": address }));
        let total = seen.body["totals"]["total_price"].clone();
        assert_eq!(total, 49_900);
        let made = call(ANN, "POST", "checkout", json!({ "payment_method": "invoice", "total": total }));
        assert_eq!((made.status, &made.body["status"]), (201, &json!("on-hold")), "{made:?}");
        assert!(made.body["order_url"].as_str().unwrap().starts_with("https://stall.example/p/shop/order?key="));
        let id = made.body["order_id"].as_str().unwrap();

        let orders = call("", "GET", "orders", Value::Null);
        assert_eq!((orders.total, &orders.body[0]["total"], &orders.body[0]["billing"]["city"]), (Some((1, 1)), &json!("499.00"), &json!("Oslo")));
        assert_eq!(orders.body[0]["line_items"].as_array().unwrap().len(), 2);
        let at = format!("orders/{id}");
        assert_eq!(call("", "PUT", &at, json!({ "status": "refunded" })).status, 422);
        assert_eq!(call("", "PUT", &at, json!({ "status": "completed" })).body["status"], "completed");
        assert_eq!(call("", "POST", &format!("{at}/notes"), json!({ "note": "Sent" })).status, 201);
        assert_eq!(call("", "POST", &format!("{at}/refunds"), json!({ "amount": "10" })).status, 422, "it isn't paid");
        assert_eq!(call("", "GET", "customers", Value::Null).body[0]["orders_count"], 1);

        // Everything that is decided can be decided from here too.
        let zone = call("", "POST", "shipping/zones", json!({ "name": "Rest" }));
        assert_eq!((zone.status, &zone.body["countries"]), (201, &json!([])));
        assert_eq!(call("", "POST", "shipping/zones", json!({ "name": "Rest" })).status, 422);
        let methods = format!("shipping/zones/{}/methods", zone.body["id"].as_str().unwrap());
        let way = call("", "POST", &methods, json!({ "title": "Far", "cost": 249.5 }));
        assert_eq!((way.status, &way.body["cost"]), (201, &json!("249.50")));
        let one = format!("{methods}/{}", way.body["id"].as_str().unwrap());
        assert_eq!(call("", "PUT", &one, json!({ "cost": "10" })).body["title"], "Far");
        assert_eq!(call("", "DELETE", &one, Value::Null).status, 200);
        assert_eq!(call("", "GET", &one, Value::Null).status, 404);
        let coupon = call("", "POST", "coupons", json!({ "code": "New", "discount_type": "fixed_cart", "amount": "50", "date_expires": "2027-01-31" }));
        assert_eq!((&coupon.body["code"], &coupon.body["date_expires"]), (&json!("new"), &json!("2027-01-31")));
        assert_eq!(call("", "POST", "coupons", json!({ "code": "NEW", "amount": "5" })).status, 422);
        assert_eq!(call("", "GET", "taxes", Value::Null).body.as_array().unwrap().len(), 4);
        assert_eq!(call("", "PUT", "payment_gateways/invoice", json!({ "enabled": false })).body["enabled"], false);
        assert_eq!(put(json!({ "id": "1" })).status, 422, "nobody can buy now");
        let program = Asked {
            method: "PUT".to_owned(),
            resource: "payment_gateways".to_owned(),
            path: vec!["invoice".to_owned()],
            body: json!({ "enabled": true }),
            is_program: true,
            ..Asked::default()
        };
        assert_eq!(crate::admin::change_rules(program).unwrap().status, 403);
        assert!(NOW > 0 && orders::STATES.len() == 7);
    });
}

#[test]
fn what_a_provider_tells_is_read_as_it_is_written() {
    let (site, bank) = with_bank(shop());
    site.run(|| {
        open("bank");
        *bank.says.borrow_mut() = open_payment();
        add(ANN, "1", &[]);
        let order = order_at(&place(ANN, "15000", &[]));
        let about =
            json!({ "order": order.order, "state": "paid", "transaction": "t", "amount": 15_000, "currency": "nok" });
        let told = |by: &str| {
            crate::paid(Told {
                by: by.to_owned(),
                about: about.clone(),
            })
        };
        assert!(told("other").is_err());
        assert_eq!(told("bank").unwrap()["counts"], true);
        assert_eq!(told("bank").unwrap()["counts"], false);
    });
}
