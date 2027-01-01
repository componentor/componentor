use std::cell::RefCell;
use std::rc::Rc;

use componentor_plugin_sdk::network::{NoAnswer, Request, Response};
use componentor_plugin_sdk::testing::Site;

use super::*;

const NOW: i64 = 1_798_000_000_000;

/// Stripe, as this computer plays it.
#[derive(Default)]
struct Stripe {
    asked: RefCell<Vec<Request>>,
    says: RefCell<Vec<Result<(u16, Value), NoAnswer>>>,
    told: RefCell<Vec<Value>>,
}

impl Stripe {
    fn will(&self, status: u16, body: Value) {
        self.says.borrow_mut().push(Ok((status, body)));
    }

    fn last(&self) -> String {
        let asked = self.asked.borrow();
        let last = asked.last().unwrap();
        format!(
            "{:?} {} {:?} {:?} {:?}",
            last.method,
            last.path.join("/"),
            last.query,
            last.headers,
            last.body
        )
    }
}

fn site() -> (Site, Rc<Stripe>) {
    let stripe = Rc::new(Stripe::default());
    let (there, hearing) = (Rc::clone(&stripe), Rc::clone(&stripe));
    let site = Site::new(include_str!("../plugin.json"))
        .at(NOW)
        .secret("secret_key", "rk_test_made_up")
        .secret("webhook_secret", "whsec_made_up")
        .signed(true)
        .server("api.stripe.com", move |request| {
            there.asked.borrow_mut().push(request.clone());
            let said = there.says.borrow_mut().remove(0);
            said.map(|(status, body)| Response {
                status,
                headers: Vec::new(),
                body: body.to_string(),
            })
        })
        .hears("shop:payment", move |about| {
            hearing.told.borrow_mut().push(about.clone());
            Ok(json!({ "counts": true }))
        });
    (site, stripe)
}

fn session(status: &str, paid: &str, intent: Value) -> Value {
    json!({
        "id": "cs_test_1", "object": "checkout.session", "client_reference_id": "o1", "status": status, "payment_status": paid,
        "amount_total": 55_700, "currency": "nok", "payment_intent": intent, "url": "https://checkout.stripe.com/c/pay/cs_test_1",
        "livemode": false,
    })
}

fn ask(what: &str, more: Value) -> Result<Value, String> {
    let mut asked = json!({
        "do": what, "order": "o1", "number": 1001, "attempt": 1, "amount": 55_700, "currency": "NOK", "language": "nb",
        "email": "ann@example.com", "back_to": "https://a.example/p/shop/order?key=k&language=nb", "until": NOW + 3_600_000,
        "payment": "cs_test_1", "transaction": "pi_1",
    });
    asked.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    payment(serde_json::from_value(asked).unwrap()).map_err(|why| why.to_string())
}

#[test]
fn a_page_to_pay_on_is_made_once_and_costs_what_the_order_costs() {
    let (site, stripe) = site();
    site.run(|| {
        assert_eq!(ask("about", json!({})).unwrap()["is_ready"], true);
        stripe.will(200, session("open", "unpaid", Value::Null));
        let stands = ask("start", json!({})).unwrap();
        assert_eq!(
            (&stands["state"], &stands["link"]),
            (&json!("open"), &json!("https://checkout.stripe.com/c/pay/cs_test_1"))
        );
        let sent = stripe.last();
        for part in [
            "Post v1/checkout/sessions",
            "idempotency-key",
            "o1-1",
            "unit_amount%5D=55700",
            "currency%5D=nok",
            "locale=nb",
            "customer_email=ann%40example.com",
            "expires_at=1798003600",
            "success_url=https%3A%2F%2Fa.example%2Fp%2Fshop%2Forder%3Fkey%3Dk%26language%3Dnb",
        ] {
            assert!(sent.contains(part), "{part}: {sent}");
        }
        assert!(
            !sent.contains("payment_method_types") && !sent.contains("made_up"),
            "{sent}"
        );
        // Icelandic kronur have two more digits there.
        stripe.will(
            200,
            json!({ "id": "cs_test_1", "client_reference_id": "o1", "amount_total": 500_000, "currency": "isk" }),
        );
        assert_eq!(
            ask("start", json!({ "amount": 5_000, "currency": "ISK" })).unwrap()["amount"],
            5_000
        );
        assert!(stripe.last().contains("unit_amount%5D=500000"));

        for (said, begins) in [
            (Ok((401, json!({}))), "Stripe: the secret key isn't right"),
            (
                Ok((400, json!({ "error": { "message": "Too small." } }))),
                "Stripe: Too small.",
            ),
            (Ok((500, json!({}))), "unknown: "),
            (Ok((409, json!({}))), "unknown: "),
            (Err(NoAnswer::TimedOut), "unknown: "),
            (
                Ok((200, json!({ "id": "cs_live_1", "livemode": true }))),
                "Stripe: this is about real money",
            ),
            (
                Ok((200, json!({ "id": "cs_test_1", "client_reference_id": "o2" }))),
                "Stripe: the payment belongs to another order",
            ),
        ] {
            stripe.says.borrow_mut().push(said);
            let why = ask("start", json!({})).unwrap_err();
            assert!(why.starts_with(begins), "{why}");
        }
        assert!(ask("start", json!({ "back_to": null })).is_err());
        assert!(
            ask("look", json!({ "payment": "cs_live_1" })).is_err(),
            "and Stripe isn't even asked"
        );
    });
}

#[test]
fn how_it_stands_is_what_stripe_says() {
    let (site, stripe) = site();
    site.run(|| {
        for (status, paid, intent, state) in [
            ("open", "unpaid", Value::Null, "open"),
            (
                "complete",
                "paid",
                json!({ "id": "pi_1", "status": "succeeded" }),
                "paid",
            ),
            (
                "complete",
                "unpaid",
                json!({ "id": "pi_1", "status": "processing" }),
                "open",
            ),
            (
                "complete",
                "unpaid",
                json!({ "id": "pi_1", "status": "requires_payment_method" }),
                "closed",
            ),
            ("expired", "unpaid", Value::Null, "closed"),
        ] {
            stripe.will(200, session(status, paid, intent));
            assert_eq!(ask("look", json!({})).unwrap()["state"], state, "{status} {paid}");
        }
        // It can't be stopped any more, because somebody has just paid.
        stripe.will(400, json!({ "error": { "message": "Only open ones can expire." } }));
        stripe.will(
            200,
            session("complete", "paid", json!({ "id": "pi_1", "status": "succeeded" })),
        );
        let stands = ask("stop", json!({})).unwrap();
        assert_eq!(
            (&stands["state"], &stands["transaction"]),
            (&json!("paid"), &json!("pi_1"))
        );
        assert_eq!(
            (&stands["amount"], &stands["currency"]),
            (&json!(55_700), &json!("NOK"))
        );
    });
}

#[test]
fn money_goes_back_once() {
    let (site, stripe) = site();
    site.run(|| {
        let back = || ask("refund", json!({ "refund": "r1", "back": 5_000 }));
        stripe.will(
            200,
            json!({ "data": [{ "id": "re_0", "status": "succeeded", "metadata": { "refund": "r0" } }] }),
        );
        stripe.will(200, json!({ "id": "re_1", "status": "succeeded" }));
        assert_eq!(back().unwrap()["transaction"], "re_1");
        assert!(
            stripe.last().contains("amount=5000") && stripe.last().contains("\"r1\""),
            "{}",
            stripe.last()
        );
        let asked = stripe.asked.borrow().len();
        // Two days later, when Stripe has forgotten the key.
        stripe.will(
            200,
            json!({ "data": [{ "id": "re_1", "status": "succeeded", "metadata": { "refund": "r1" } }] }),
        );
        assert_eq!(back().unwrap()["transaction"], "re_1");
        assert_eq!(stripe.asked.borrow().len(), asked + 1);
        stripe.will(200, json!({ "data": [] }));
        stripe.will(200, json!({ "id": "re_2", "status": "failed" }));
        assert!(back().unwrap_err().starts_with("Stripe: "));
        stripe.will(503, json!({}));
        assert!(back().unwrap_err().starts_with("unknown: "));
    });
}

fn came(body: Value, signature: &str) -> Came {
    Came {
        method: "POST".to_owned(),
        body: body.to_string(),
        headers: [("stripe-signature".to_owned(), signature.to_owned())].into(),
        ..Came::default()
    }
}

fn event(kind: &str, live: bool) -> Value {
    json!({ "id": "evt_1", "type": kind, "livemode": live, "data": { "object": { "id": "cs_test_1" } } })
}

#[test]
fn a_webhook_only_says_that_there_is_something_to_read() {
    let (site, stripe) = site();
    let now = NOW / 1_000;
    let right = format!("t={now},v1=ab,v0=cd");
    site.run(|| {
        for (body, signature) in [
            (event("checkout.session.completed", false), String::new()),
            (event("checkout.session.completed", false), format!("t={},v1=ab", now - 301)),
            (event("checkout.session.completed", false), format!("t={now},v0=ab")),
            (event("checkout.session.completed", true), right.clone()),
            (json!([]), right.clone()),
        ] {
            assert_eq!(webhook(came(body, &signature)).unwrap().status, 400, "{signature}");
        }
        assert_eq!(webhook(came(event("customer.created", false), &right)).unwrap().status, 200);
        assert!(stripe.asked.borrow().is_empty() && stripe.told.borrow().is_empty());
        // Its own words about the payment don't count: Stripe is asked.
        stripe.will(200, session("complete", "paid", json!({ "id": "pi_1", "status": "succeeded" })));
        assert_eq!(webhook(came(event("checkout.session.completed", false), &right)).unwrap().status, 200);
        assert_eq!(
            stripe.told.borrow()[0],
            json!({
                "order": "o1", "state": "paid", "payment": "cs_test_1", "transaction": "pi_1", "amount": 55_700, "currency": "NOK",
                "link": "https://checkout.stripe.com/c/pay/cs_test_1",
            })
        );
        stripe.says.borrow_mut().push(Err(NoAnswer::TimedOut));
        assert_eq!(webhook(came(event("checkout.session.expired", false), &right)).unwrap().status, 503);
    });
    let forged = Site::new(include_str!("../plugin.json"))
        .at(NOW)
        .secret("secret_key", "rk_test_a")
        .secret("webhook_secret", "whsec_a");
    forged.run(|| {
        assert_eq!(
            webhook(came(event("checkout.session.completed", false), &right))
                .unwrap()
                .status,
            400
        );
    });
}

/// Before anybody has typed a key.
#[test]
fn every_function_works_in_a_new_site() {
    Site::new(include_str!("../plugin.json")).try_examples(call_by_name);
}
