//! What is said to Stripe and what it answers: only the parts that the plugin needs.

use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::network::{Request, Response, secret, words};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

const HOST: &str = "api.stripe.com";
/// What the answers look like is the same for as long as this is.
const VERSION: &str = "2026-12-16.endive";

/// Why it isn't done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum No {
    /// Stripe says no.
    Said(String),
    /// Nobody knows whether it's done. Asking the same once more is safe.
    Unknown(String),
}

type Said<T> = Result<Result<T, No>, Error>;

/// Stripe counts in the smallest unit, as the shop does. Only Icelandic kronur have two decimals there that are always zero.
pub fn to_stripe(amount: i64, currency: &str) -> i64 {
    if currency.eq_ignore_ascii_case("isk") {
        amount.saturating_mul(100)
    } else {
        amount
    }
}

fn from_stripe(amount: i64, currency: &str) -> i64 {
    if currency.eq_ignore_ascii_case("isk") {
        amount / 100
    } else {
        amount
    }
}

/// The names and values of a form, as it's sent.
fn encoded(form: &[(&str, String)]) -> String {
    let encode = |text: &str| -> String {
        text.bytes()
            .map(|byte| match byte {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => char::from(byte).to_string(),
                _ => format!("%{byte:02X}"),
            })
            .collect()
    };
    let all = form
        .iter()
        .map(|(name, value)| format!("{}={}", encode(name), encode(value)));
    all.collect::<Vec<_>>().join("&")
}

fn send<T: DeserializeOwned>(request: Request) -> Said<T> {
    let request = request
        .header("authorization", words!["Bearer ", secret("secret_key")])
        .header("stripe-version", VERSION);
    Ok(match request.send()? {
        Ok(answer) => read(&answer),
        // Also when nothing was sent: it may work in a moment, and the same once more does no harm.
        Err(why) => Err(No::Unknown(why.to_string())),
    })
}

fn read<T: DeserializeOwned>(answer: &Response) -> Result<T, No> {
    let body: Value = serde_json::from_str(&answer.body).unwrap_or_default();
    match answer.status {
        200..=299 if body["livemode"] == true => Err(No::Said(
            "this is about real money, and the plugin is only for testing".to_owned(),
        )),
        200..=299 => {
            serde_json::from_value(body).map_err(|why| No::Unknown(format!("the answer can't be read: {why}")))
        }
        401 => Err(No::Said("the secret key isn't right".to_owned())),
        403 => Err(No::Said("the secret key may not do this".to_owned())),
        // Another request with the same key is on its way, or there were too many, or something is broken there.
        status @ (409 | 429 | 500..) => Err(No::Unknown(format!("it answered {status}"))),
        _ => {
            let why = body["error"]["message"].as_str().unwrap_or("it says no");
            Err(No::Said(why.chars().take(250).collect()))
        }
    }
}

/// A page of Stripe where one order can be paid.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Session {
    pub id: String,
    pub client_reference_id: Option<String>,
    /// `open`, `complete` or `expired`.
    status: Option<String>,
    /// `paid`, `unpaid` or `no_payment_required`.
    #[serde(default)]
    payment_status: String,
    amount_total: Option<i64>,
    currency: Option<String>,
    payment_intent: Option<Intent>,
    url: Option<String>,
}

/// The payment itself. It's only an id when nobody has asked for more.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum Intent {
    Id(String),
    Whole { id: String, status: String },
}

impl Session {
    /// How it stands, in the words of the shop.
    pub fn stands(&self) -> Value {
        let (transaction, failed) = match &self.payment_intent {
            Some(Intent::Id(id)) => (Some(id), false),
            Some(Intent::Whole { id, status }) => (
                Some(id),
                matches!(status.as_str(), "requires_payment_method" | "canceled"),
            ),
            None => (None, false),
        };
        let status = self.status.as_deref().unwrap_or_default();
        // Some ways to pay take days. Then it's complete here, and neither paid nor failed.
        let state = if self.payment_status == "paid" {
            "paid"
        } else if status == "expired" || (status == "complete" && failed) {
            "closed"
        } else {
            "open"
        };
        let currency = self.currency.clone().unwrap_or_default();
        json!({
            "state": state, "payment": self.id, "transaction": transaction, "link": self.url,
            "amount": self.amount_total.map(|amount| from_stripe(amount, &currency)), "currency": currency.to_uppercase(),
        })
    }
}

/// Nobody can make the plugin ask for something else than a session for testing.
fn is_session(id: &str) -> bool {
    id.starts_with("cs_test_") && id.len() < 200 && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn no_session<T>() -> Said<T> {
    Ok(Err(No::Said("this isn't a payment for testing".to_owned())))
}

/// Make a page to pay on. The same key gives the same page, however often it's sent.
pub fn start(key: &str, form: &[(&str, String)]) -> Said<Session> {
    let request = Request::post(HOST, ["v1", "checkout", "sessions"])
        .header("idempotency-key", key)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(encoded(form));
    send(request)
}

pub fn look(id: &str) -> Said<Session> {
    if !is_session(id) {
        return no_session();
    }
    send(Request::get(HOST, ["v1", "checkout", "sessions", id]).query("expand[]", "payment_intent"))
}

/// Nobody can pay there after this. When somebody has, or is just doing it, that is how it stands.
pub fn stop(id: &str) -> Said<Session> {
    if !is_session(id) {
        return no_session();
    }
    let request = Request::post(HOST, ["v1", "checkout", "sessions", id, "expire"])
        .header("content-type", "application/x-www-form-urlencoded")
        .body("expand[]=payment_intent");
    match send(request)? {
        Err(No::Said(_)) => look(id),
        other => Ok(other),
    }
}

#[derive(Debug, Deserialize)]
struct Refund {
    id: String,
    status: Option<String>,
    #[serde(default)]
    metadata: Metadata,
}

#[derive(Debug, Default, Deserialize)]
struct Metadata {
    refund: Option<String>,
}

impl Refund {
    fn done(self) -> Result<String, No> {
        match self.status.as_deref() {
            Some("failed" | "canceled") => Err(No::Said("the money couldn't be sent back".to_owned())),
            _ => Ok(self.id),
        }
    }
}

/// Pay some of it back. Stripe only remembers a key for a day, so it's looked for first.
pub fn refund(payment: &str, refund: &str, amount: i64) -> Said<String> {
    #[derive(Deserialize)]
    struct All {
        data: Vec<Refund>,
    }
    let all = Request::get(HOST, ["v1", "refunds"])
        .query("payment_intent", payment)
        .query("limit", "100");
    let all: All = match send(all)? {
        Ok(all) => all,
        Err(no) => return Ok(Err(no)),
    };
    if let Some(done) = all
        .data
        .into_iter()
        .find(|one| one.metadata.refund.as_deref() == Some(refund))
    {
        return Ok(done.done());
    }
    let form = [
        ("payment_intent", payment.to_owned()),
        ("amount", amount.to_string()),
        ("metadata[refund]", refund.to_owned()),
    ];
    let request = Request::post(HOST, ["v1", "refunds"])
        .header("idempotency-key", refund)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(encoded(&form));
    Ok(send::<Refund>(request)?.and_then(Refund::done))
}
