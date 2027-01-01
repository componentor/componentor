//! The Stripe plugin (record 0019): a way to pay in the shop. `../plugin.json` goes with it. What the shop asks, and what it's
//! answered, is written in `plugins/shop/src/paying.rs`.
//!
//! The visitor pays on a page of Stripe, a Checkout Session. Each try to pay an order has one. **What counts is what Stripe says when
//! it's asked with the owner's key** ([`stripe::Session`]). A webhook only says that there's something to ask about, so one that comes
//! twice, late or in the wrong order changes nothing.
//!
//! **It's only for testing.** The site takes no key for real money, and anything that says it's `livemode` is refused here too.

mod stripe;

use componentor_plugin_sdk::addresses::{Answer, Came};
use componentor_plugin_sdk::settings::Settings;
use componentor_plugin_sdk::signatures::is_signed_with;
use componentor_plugin_sdk::{Error, now, offers, plugin};
use serde::Deserialize;
use serde_json::{Value, json};

use stripe::{No, Session};

plugin! {
    "payment" => payment,
    "webhook" => webhook,
}

/// What the shop asks about an order.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Asked {
    r#do: String,
    order: String,
    number: i64,
    attempt: i64,
    amount: i64,
    currency: String,
    language: String,
    email: Option<String>,
    back_to: Option<String>,
    until: i64,
    payment: Option<String>,
    transaction: Option<String>,
    refund: String,
    back: i64,
}

fn is_ready() -> Result<bool, Error> {
    let settings = Settings::read()?;
    Ok(settings.has_secret("secret_key") && settings.has_secret("webhook_secret"))
}

/// Why something didn't happen, as the shop reads it: what begins with `unknown:` can be asked again.
fn as_error(no: No) -> Error {
    match no {
        No::Said(why) => Error::new(format!("Stripe: {why}")),
        No::Unknown(why) => Error::new(format!("unknown: {why}")),
    }
}

/// The hook of the shop.
fn payment(asked: Asked) -> Result<Value, Error> {
    if asked.r#do == "about" {
        return Ok(json!({ "title": { "en": "Card", "nb": "Kort" }, "is_ready": is_ready()?, "is_test": true }));
    }
    let of_order = || {
        asked
            .payment
            .as_deref()
            .ok_or_else(|| Error::new("no payment has begun"))
    };
    let session = match asked.r#do.as_str() {
        "start" => start(&asked)?,
        "look" => stripe::look(of_order()?)?,
        "stop" => stripe::stop(of_order()?)?,
        "refund" => {
            let payment = asked
                .transaction
                .as_deref()
                .ok_or_else(|| Error::new("nothing is paid with Stripe"))?;
            let back = stripe::to_stripe(asked.back, &asked.currency);
            let refund = stripe::refund(payment, &asked.refund, back)?.map_err(as_error)?;
            return Ok(json!({ "transaction": refund }));
        }
        _ => return Err(Error::new("this can't be asked")),
    }
    .map_err(as_error)?;
    if session.client_reference_id.as_deref() != Some(&asked.order) {
        return Err(Error::new("Stripe: the payment belongs to another order"));
    }
    Ok(session.stands())
}

fn start(asked: &Asked) -> Result<Result<Session, No>, Error> {
    const MINUTE: i64 = 60_000;
    let Some(back_to) = &asked.back_to else {
        return Ok(Err(No::Said("the site has no address of its own yet".to_owned())));
    };
    let words = match asked.language.split('-').next() {
        Some("nb" | "nn" | "no") => ("nb", "Ordre"),
        Some("en") => ("en", "Order"),
        _ => ("auto", "Order"),
    };
    // Stripe waits for at least half an hour, and at most a day. The shop stops it when its own time is over.
    let until = asked.until.max(now()? + 31 * MINUTE) / 1_000;
    let key = format!("{}-{}", asked.order, asked.attempt);
    let mut form = vec![
        ("mode", "payment".to_owned()),
        ("client_reference_id", asked.order.clone()),
        ("metadata[order]", asked.order.clone()),
        ("payment_intent_data[metadata][order]", asked.order.clone()),
        (
            "payment_intent_data[description]",
            format!("{} {}", words.1, asked.number),
        ),
        ("line_items[0][quantity]", "1".to_owned()),
        ("line_items[0][price_data][currency]", asked.currency.to_lowercase()),
        (
            "line_items[0][price_data][unit_amount]",
            stripe::to_stripe(asked.amount, &asked.currency).to_string(),
        ),
        (
            "line_items[0][price_data][product_data][name]",
            format!("{} {}", words.1, asked.number),
        ),
        // The order is in one currency, and must be paid in that.
        ("adaptive_pricing[enabled]", "false".to_owned()),
        ("integration_identifier", "componentor_shop_kqvmzbtr".to_owned()),
        ("locale", words.0.to_owned()),
        ("success_url", back_to.clone()),
        ("cancel_url", back_to.clone()),
        ("expires_at", until.to_string()),
    ];
    form.extend(asked.email.clone().map(|email| ("customer_email", email)));
    stripe::start(&key, &form)
}

/// How old a webhook can be. Stripe signs each try anew.
const AT_MOST: i64 = 5 * 60;

/// Whether this really comes from Stripe, and now.
fn is_from_stripe(came: &Came) -> Result<bool, Error> {
    let Some(header) = came.headers.get("stripe-signature") else {
        return Ok(false);
    };
    let parts = || header.split(',').filter_map(|part| part.trim().split_once('='));
    let Some((_, time)) = parts().find(|(name, _)| *name == "t") else {
        return Ok(false);
    };
    let is_now = time
        .parse::<i64>()
        .is_ok_and(|time| (now().unwrap_or(0) / 1_000).abs_diff(time) <= AT_MOST.unsigned_abs());
    if !is_now {
        return Ok(false);
    }
    let text = format!("{time}.{}", came.body);
    // There are two while the owner changes the secret.
    for (_, signature) in parts().filter(|(name, _)| *name == "v1").take(4) {
        if is_signed_with("webhook_secret", &text, signature)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Something has happened at Stripe. Anything but 200 makes it try again later.
fn webhook(came: Came) -> Result<Answer, Error> {
    #[derive(Deserialize)]
    struct Event {
        #[serde(rename = "type")]
        kind: String,
        livemode: bool,
        data: Data,
    }
    #[derive(Deserialize)]
    struct Data {
        object: Object,
    }
    #[derive(Deserialize)]
    struct Object {
        #[serde(default)]
        id: String,
    }
    if came.method != "POST" || !is_ready()? || !is_from_stripe(&came)? {
        return Ok(Answer::text(400, "This isn't signed by Stripe."));
    }
    let Ok(event) = serde_json::from_str::<Event>(&came.body) else {
        return Ok(Answer::text(400, "This isn't an event."));
    };
    if event.livemode {
        return Ok(Answer::text(
            400,
            "This is about real money, and the plugin is only for testing.",
        ));
    }
    if !event.kind.starts_with("checkout.session.") {
        return Ok(Answer::text(200, "This is nothing for the shop."));
    }
    let session = match stripe::look(&event.data.object.id)? {
        Ok(session) => session,
        Err(No::Said(_)) => return Ok(Answer::text(200, "This is nothing for the shop.")),
        Err(No::Unknown(_)) => return Ok(Answer::text(503, "Try again later.")),
    };
    let mut news = session.stands();
    let Some(order) = &session.client_reference_id else {
        return Ok(Answer::text(200, "This is nothing for the shop."));
    };
    news["order"] = order.as_str().into();
    Ok(match offers::tell("shop:payment", &news)? {
        Some(answered) if answered.said.is_ok() => Answer::text(200, "Thank you."),
        // The shop is off, or couldn't write it now.
        _ => Answer::text(503, "Try again later."),
    })
}

#[cfg(test)]
mod tests;
