//! The ways to pay. **Pay on invoice** is the shop's own: nothing moves, and somebody in the shop says when the money has come. All
//! others are plugins of their own, which answer the hook `shop:payment`. The shop never sees a card or a key.
//!
//! What a provider is asked, always with `do`:
//!
//! | `do` | What else it gets | What it answers |
//! |---|---|---|
//! | `about` | | `{ "title": { "en": "Card" }, "is_ready": true, "is_test": true }` |
//! | `start` | [`Payment`] | [`Stands`], with the `link` where the visitor pays |
//! | `look` | [`Payment`] | [`Stands`]: how it is now. It changes nothing. |
//! | `stop` | [`Payment`] | [`Stands`], when nobody can pay it any more. When somebody has, it says `paid`. |
//! | `refund` | [`Payment`], and [`Back`] | [`Refunded`] |
//!
//! And when the provider hears something by itself, it tells `shop:payment` how it stands, as [`News`]. That can come twice, late or in
//! another order than it happened: what the shop does with it only depends on how the order is, so the second time does nothing.
//! The provider asks its own server how it is before it tells the shop anything, so nothing old is ever told as new.

use componentor_plugin_sdk::tables::{col, table};
use componentor_plugin_sdk::{Error, offers};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::orders::Order;

pub const INVOICE: &str = "invoice";
const HOOK: &str = "payment";

/// One that an administrator has set up.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Gateway {
    /// `invoice`, or the name of the plugin.
    pub gateway: String,
    pub enabled: bool,
    pub title: String,
    pub description: Option<String>,
    /// Until an invoice must be paid.
    pub days: Option<i64>,
}

impl Gateway {
    pub fn all() -> Result<Vec<Self>, Error> {
        table("gateways").sort("position").limit(50).get()
    }

    pub fn find(name: &str) -> Result<Option<Self>, Error> {
        table("gateways").filter(col("gateway").is(name)).first()
    }

    /// Those that a visitor can use now. One whose plugin is off, or isn't set up, isn't among them.
    pub fn open() -> Result<Vec<Self>, Error> {
        let mut all: Vec<Self> = table("gateways")
            .filter(col("enabled").is(true))
            .sort("position")
            .limit(50)
            .get()?;
        if all.iter().any(|one| one.gateway != INVOICE) {
            let ready = Provider::all()?;
            all.retain(|one| {
                let is_ready = ready
                    .iter()
                    .any(|provider| provider.plugin == one.gateway && provider.is_ready);
                one.gateway == INVOICE || is_ready
            });
        }
        Ok(all)
    }

    /// Whether anybody can buy anything. Nobody can before an administrator has turned on a way to pay.
    pub fn is_any_on() -> Result<bool, Error> {
        Ok(table("gateways").filter(col("enabled").is(true)).count()? > 0)
    }
}

/// What a plugin that takes payments says about itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Provider {
    pub plugin: String,
    pub title: Value,
    pub is_ready: bool,
    pub is_test: bool,
}

impl Provider {
    pub fn all() -> Result<Vec<Self>, Error> {
        let all = offers::ask_all(HOOK, &json!({ "do": "about" }))?.into_iter();
        Ok(all
            .filter_map(|one| {
                let about = one.said.ok()?;
                let is = |name: &str| about[name] == true;
                Some(Self {
                    is_ready: is("is_ready"),
                    is_test: is("is_test"),
                    title: about["title"].clone(),
                    plugin: one.plugin,
                })
            })
            .collect())
    }

    pub fn title(&self, language: &str) -> String {
        let own = self.title[language].as_str().or_else(|| self.title["en"].as_str());
        crate::cart::line(own.unwrap_or(&self.plugin), 100)
    }
}

/// What a provider gets to know about an order: nothing about who has ordered, except where to send a receipt.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Payment {
    pub order: String,
    pub number: i64,
    /// Which time somebody tries to pay it. Each has a payment of its own at the provider.
    pub attempt: i64,
    /// In the smallest unit of the currency.
    pub amount: i64,
    pub currency: String,
    pub language: String,
    pub email: Option<String>,
    /// Where the visitor comes back to.
    pub back_to: Option<String>,
    /// Until when somebody can pay, in milliseconds since 1970.
    pub until: i64,
    /// What the provider called the payment when it was started.
    pub payment: Option<String>,
    /// What it called the money when it came.
    pub transaction: Option<String>,
}

/// How it is with a payment.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Somebody can still pay.
    #[default]
    Open,
    Paid,
    /// Nobody can pay it any more, and nobody has.
    Closed,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stands {
    pub state: State,
    pub payment: Option<String>,
    pub transaction: Option<String>,
    pub link: Option<String>,
    /// What was paid. It must be what the order costs.
    pub amount: Option<i64>,
    pub currency: Option<String>,
}

/// How a payment stands now, told by its provider.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct News {
    pub order: String,
    #[serde(flatten)]
    pub stands: Stands,
}

/// Money that goes back.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Back {
    /// Of this refund, so that it's only done once, however often it's asked for.
    pub refund: String,
    pub back: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Refunded {
    pub transaction: Option<String>,
}

/// Why a provider didn't do it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum No {
    /// It says no, in words for people.
    Said(String),
    /// Nobody knows whether it did. Asking the same again is safe.
    Silent,
}

/// What a provider answers to this. An answer that begins with `unknown:` means that it can't say whether it has happened.
fn ask<T: serde::de::DeserializeOwned>(
    gateway: &str,
    what: &str,
    payment: &Payment,
    more: Value,
) -> Result<Result<T, No>, Error> {
    let mut about = serde_json::to_value(payment)?;
    if let (Some(about), Value::Object(more)) = (about.as_object_mut(), more) {
        about.insert("do".into(), what.into());
        about.extend(more);
    }
    let Some(answered) = offers::ask_one(HOOK, gateway, &about)? else {
        return Ok(Err(No::Silent));
    };
    Ok(match answered.said {
        Ok(said) => serde_json::from_value(said).map_err(|_| No::Silent),
        // The site has no better words for it than that nobody answered.
        Err(why) if why.starts_with("unknown:") || why == "the plugin gave no answer" => Err(No::Silent),
        Err(why) => Err(No::Said(crate::cart::line(&why, 300))),
    })
}

pub fn start(order: &Order, payment: &Payment) -> Result<Result<Stands, No>, Error> {
    ask(order.gateway(), "start", payment, json!({}))
}

pub fn look(order: &Order, payment: &Payment) -> Result<Result<Stands, No>, Error> {
    ask(order.gateway(), "look", payment, json!({}))
}

pub fn stop(order: &Order, payment: &Payment) -> Result<Result<Stands, No>, Error> {
    ask(order.gateway(), "stop", payment, json!({}))
}

pub fn refund(order: &Order, payment: &Payment, back: &Back) -> Result<Result<Refunded, No>, Error> {
    ask(order.gateway(), "refund", payment, serde_json::to_value(back)?)
}
