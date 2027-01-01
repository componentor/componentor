//! The page where a customer sees an order. Whoever has the key in its address sees it, and nobody else.

use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::addresses::{Answer, Came};
use componentor_plugin_sdk::elements::Asked;
use serde_json::{Value, json};

use crate::clock::date;
use crate::letters::{invoice, shown, totals, written};
use crate::orders::{ON_HOLD, Order, try_again};
use crate::paying::INVOICE;
use crate::shown::status;
use crate::words::Words;

/// The element Your order.
pub fn show_order(asked: Asked) -> Result<Value, Error> {
    let key = asked.query.get("key").map(String::as_str).unwrap_or_default();
    let Some(order) = Order::with_key(key)? else {
        return Ok(json!({ "is_there": false }));
    };
    let language = asked.language.as_str();
    let words = Words::of(language);
    let items = order.items()?;
    let lines = items.iter().filter(|item| item.kind == "line_item").map(|item| {
        json!({
            "name": item.name, "options": item.options, "quantity": item.quantity.unwrap_or(1).to_string(),
            "total": order.written(shown(&order, item.subtotal, item.subtotal_tax), language),
        })
    });
    let total = words.pick("Total", "Totalt");
    let sums = totals(&order, &items, language).into_iter();
    let sums = sums.map(|(name, amount)| json!({ "is_total": name == total, "name": name, "amount": amount }));
    let places = order.addresses()?;
    let of = |kind: &str| -> Value {
        let place = places
            .iter()
            .find(|one| one.kind == kind)
            .map(|one| written(&one.address(), language));
        place
            .unwrap_or_default()
            .into_iter()
            .map(|line| json!({ "text": line }))
            .collect()
    };
    let is_open = order.waits_for_payment();
    let how = if order.gateway() == INVOICE && !order.is_paid() && order.status == ON_HOLD {
        invoice(&order, language)?
    } else {
        String::new()
    };
    let how = how
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| json!({ "text": line }));
    Ok(json!({
        "is_there": true, "key": order.key, "number": order.number.unwrap_or_default().to_string(), "date": date(order.date_created, language),
        "status": status(&order.status, language), "payment": order.payment_method_title, "is_open": is_open,
        "pay": order.payment_link.as_ref().filter(|_| is_open), "is_new": !matches!(order.status.as_str(), "cancelled" | "failed" | "refunded"),
        "how": how.collect::<Vec<_>>(), "lines": lines.collect::<Vec<_>>(), "totals": sums.collect::<Vec<_>>(),
        "billing": of("billing"), "shipping": of("shipping"),
    }))
}

/// The form there: ask how the payment stands, and start a new one when the old one is no good. The key in the address of the page
/// says which order it is.
pub fn pay(came: Came) -> Result<Answer, Error> {
    let words = Words::of(&came.language);
    let Some(order) = Order::with_key(came.field("order"))? else {
        let title = words.pick("There is no such order", "Det finnes ingen slik ordre");
        let text = words.pick(
            "Open the link in the email that you got.",
            "Åpne lenken i e-posten du fikk.",
        );
        return Ok(Answer::page(title, text));
    };
    let order = try_again(order)?;
    Ok(Answer::redirect(order.page()))
}
