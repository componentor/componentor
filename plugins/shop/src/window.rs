//! The cart and the checkout for a shop window on another website, or in an app. Everybody can call it, and it says nothing about anybody
//! but the visitor whose `visitor-token` comes along. Whoever calls the first time gets one in the answer.
//!
//! | | |
//! |---|---|
//! | `GET cart` | what is in it, what it costs, and the ways to send it and to pay |
//! | `POST cart/add-item` | `id`, `quantity`, and for a product with variations `variation_id` or `variation` |
//! | `POST cart/update-item`, `remove-item` | `key`, and `quantity` |
//! | `POST cart/apply-coupon`, `remove-coupon` | `code` |
//! | `POST cart/update-customer` | `billing_address` and `shipping_address` |
//! | `POST cart/select-shipping-rate` | `rate_id` |
//! | `POST checkout` | the addresses, `payment_method`, `customer_note`, `agrees_to_terms`, and `total` as it was seen |
//!
//! Amounts are whole numbers in the smallest unit of the currency, which `currency_minor_unit` says how many decimals has.

use componentor_plugin_sdk::api::{Answer, Asked};
use componentor_plugin_sdk::tables::{Changes, col, table};
use componentor_plugin_sdk::{Error, site};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::basket::{Basket, Kind};
use crate::cart::{Address, Cart, MOST_OF_ONE, Said, address_in, line};
use crate::carts::{Do, change, problem_of, put, wants};
use crate::coupons;
use crate::orders::{self, Agreed, Not};
use crate::pages::Rules;
use crate::paying::Gateway;
use crate::product::Product;
use crate::register::parts;
use crate::words::Words;

fn key(asked: &Asked) -> Result<&str, Error> {
    asked
        .key
        .as_deref()
        .ok_or_else(|| Error::new("the site has no key for this visitor"))
}

fn wrong(code: &str, why: impl Into<String>) -> Answer {
    Answer::wrong(422, code, why).remember()
}

pub fn read(asked: Asked) -> Result<Answer, Error> {
    let asked = in_its_language(asked)?;
    match (asked.resource.as_str(), asked.at().as_slice()) {
        ("cart", []) => whole(&asked),
        _ => Ok(Answer::nothing_there()),
    }
}

/// The same with the language that prices and names are in: `?language=` when the shop has something in it, and the caller's
/// otherwise. An order keeps it, and it's in the link that emails have, so it's never just what somebody has typed.
fn in_its_language(mut asked: Asked) -> Result<Asked, Error> {
    #[derive(Deserialize)]
    struct Page {
        language: String,
    }
    if let Some(wanted) = asked.query.get("language") {
        let pages = table("product_pages").filter(col("language").is(wanted.as_str()));
        // As the shop has it: databases find some that are written in another way, too.
        if let Some(page) = pages.first::<Page>()? {
            asked.language = page.language;
        }
    }
    Ok(asked)
}

fn whole(asked: &Asked) -> Result<Answer, Error> {
    let cart = Cart::of(Some(key(asked)?))?;
    let basket = Basket::of(cart, &asked.language)?;
    Ok(Answer::fine(written(&basket)?).remember())
}

fn written(basket: &Basket) -> Result<Value, Error> {
    let words = Words::of(&basket.language);
    let (sums, typed) = (&basket.sums, &basket.cart.typed);
    let money = json!({ "currency_code": basket.currency.0, "currency_minor_unit": basket.currency.decimals() });
    let with = |mut value: Value| {
        if let (Some(value), Some(money)) = (value.as_object_mut(), money.as_object()) {
            value.extend(money.clone());
        }
        value
    };
    let mut errors = Vec::new();
    let mut items = Vec::new();
    for (one, sum) in basket.lines.iter().zip(&sums.lines) {
        if let Some(why) = problem_of(one, words) {
            errors.push(
                json!({ "code": "not_available", "key": one.item.id, "message": format!("{}: {why}", one.name) }),
            );
        }
        let options = one
            .options
            .iter()
            .map(|option| json!({ "attribute": option.0, "value": option.1 }));
        items.push(json!({
            "key": one.item.id, "id": one.item.product, "variation_id": one.item.variation, "name": one.name, "sku": one.sku(),
            "quantity": one.item.quantity, "quantity_limits": { "minimum": 1, "maximum": one.most },
            "variation": options.collect::<Vec<_>>(), "prices": with(json!({ "price": one.price, "on_sale": one.is_on_sale })),
            "totals": with(json!({
                "line_subtotal": sum.before.net, "line_subtotal_tax": sum.before.tax,
                "line_total": sum.after.net, "line_total_tax": sum.after.tax,
            })),
        }));
    }
    for (code, why) in &basket.no_coupons {
        errors.push(json!({ "code": "coupon", "coupon": code, "message": why }));
    }
    let coupons = basket.coupons.iter().zip(&sums.cuts).map(|(coupon, off)| {
        json!({ "code": coupon.code, "totals": with(json!({ "total_discount": off.net, "total_discount_tax": off.tax })) })
    });
    let chosen = basket.way.as_ref().map(|way| way.id.as_str());
    let rates = basket.ways.iter().map(|way| {
        with(json!({ "rate_id": way.id, "method_id": way.method, "name": way.title, "price": way.cost, "selected": chosen == Some(way.id.as_str()) }))
    });
    let mut own = typed.billing.clone();
    let mut billing = parts(&mut own);
    billing.insert("email".to_owned(), typed.email.as_str().into());
    let mut other = typed.shipping.clone().unwrap_or_else(|| typed.billing.clone());
    let taxes = sums
        .taxes
        .iter()
        .map(|tax| json!({ "rate": orders::percent(tax.rate), "price": tax.tax }));
    let payments = Gateway::open()?
        .into_iter()
        .map(|one| json!({ "id": one.gateway, "title": one.title, "description": one.description }));
    let rules = Rules::read(&basket.language)?;
    Ok(json!({
        "items": items, "items_count": basket.cart.count(), "coupons": coupons.collect::<Vec<_>>(),
        "needs_shipping": basket.needs_shipping, "needs_payment": sums.total > 0, "shipping_rates": rates.collect::<Vec<_>>(),
        "billing_address": billing, "shipping_address": parts(&mut other), "payment_methods": payments.collect::<Vec<_>>(),
        "terms": rules.terms, "returns": rules.returns, "errors": errors,
        "totals": with(json!({
            "prices_include_tax": sums.includes_tax, "total_items": sums.subtotal.net, "total_items_tax": sums.subtotal.tax,
            "total_discount": sums.discount.net, "total_discount_tax": sums.discount.tax, "total_shipping": sums.shipping.net,
            "total_shipping_tax": sums.shipping.tax, "total_price": sums.total, "total_tax": sums.total_tax,
            "tax_lines": taxes.collect::<Vec<_>>(),
        })),
    }))
}

pub fn write(asked: Asked) -> Result<Answer, Error> {
    if asked.method != "POST" {
        return Ok(Answer::nothing_there());
    }
    let asked = in_its_language(asked)?;
    let body = &asked.body;
    let text = |name: &str| body[name].as_str().unwrap_or_default().trim();
    let quantity = body["quantity"].as_i64();
    let what = match (asked.resource.as_str(), asked.at().as_slice()) {
        ("checkout", []) => return order(&asked),
        ("cart", ["add-item"]) => return add(&asked),
        ("cart", ["update-customer"]) => {
            customer(&asked)?;
            return whole(&asked);
        }
        ("cart", ["select-shipping-rate"]) => {
            let way = line(text("rate_id"), 64);
            Cart::change(key(&asked)?, |cart| {
                cart.typed.way.clone_from(&way);
                Ok((Changes::new(), ()))
            })?;
            return whole(&asked);
        }
        ("cart", ["update-item"]) => match quantity.filter(|many| (0..=MOST_OF_ONE).contains(many)) {
            Some(many) => Do::Set(text("key").to_owned(), many),
            None => return Ok(wrong("quantity", Words::of(&asked.language).no_number)),
        },
        ("cart", ["remove-item"]) => Do::Set(text("key").to_owned(), 0),
        ("cart", ["apply-coupon"]) => Do::Coupon(coupons::code(text("code"))),
        ("cart", ["remove-coupon"]) => Do::NoCoupon(coupons::code(text("code"))),
        _ => return Ok(Answer::nothing_there()),
    };
    change(key(&asked)?, &what, &asked.language)?;
    if let Do::Coupon(_) = what {
        let cart = Cart::of(Some(key(&asked)?))?;
        if let Some(why) = cart.said.wrong.get("coupon") {
            return Ok(wrong("coupon", why));
        }
    }
    whole(&asked)
}

fn add(asked: &Asked) -> Result<Answer, Error> {
    let body = &asked.body;
    let words = Words::of(&asked.language);
    let no = || {
        wrong(
            "not_for_sale",
            words.pick("This can’t be bought here.", "Dette kan ikke kjøpes her."),
        )
    };
    let id = body["id"].as_str().unwrap_or_default();
    let product = match Product::of_entry(id)? {
        Some(product) => Some(product),
        None => Product::find(id)?,
    };
    let Some(product) = product.filter(|_| Gateway::is_any_on().unwrap_or(false)) else {
        return Ok(no());
    };
    let many = body["quantity"]
        .as_i64()
        .or_else(|| body.get("quantity").is_none().then_some(1));
    let Some(many) = many.filter(|many| (1..=MOST_OF_ONE).contains(many)) else {
        return Ok(wrong("quantity", words.no_number));
    };
    let variations = if product.kind == "variable" {
        product.variations()?
    } else {
        Vec::new()
    };
    let same = |one: &str, other: &Value| {
        other
            .as_str()
            .is_some_and(|other| one.trim().eq_ignore_ascii_case(other.trim()) || one == other)
    };
    let chosen = body["variation"].as_array().map_or(&[][..], Vec::as_slice);
    let one = body["variation_id"].as_str();
    let is_it = |kind: &Kind| {
        one.is_none_or(|id| kind.variation.variation == id)
            && kind.options.iter().all(|option| {
                let theirs = chosen.iter().find(|one| same(&option.0, &one["attribute"]));
                // A variation by its id says all that it doesn't leave open.
                match theirs {
                    Some(theirs) => option.1.as_deref().is_some_and(|value| same(value, &theirs["value"])),
                    None => one.is_some() && !kind.chosen.contains(&serde_json::to_string(option).unwrap_or_default()),
                }
            })
    };
    let title = product.title.clone().unwrap_or_default();
    match wants(&product, &variations, is_it, &title, &asked.language)? {
        Ok(wants) => {
            if !put(key(asked)?, &wants, many, &asked.language)? {
                return Ok(wrong("full", words.pick("The cart is full.", "Handlekurven er full.")));
            }
            let mut answer = whole(asked)?;
            answer.status = 201;
            Ok(answer)
        }
        Err(why) => Ok(wrong("not_for_sale", why)),
    }
}

/// Write the addresses that came along. What isn't mentioned stays.
fn customer(asked: &Asked) -> Result<(), Error> {
    let body = &asked.body;
    let country = |mut address: Address| {
        address.country.make_ascii_uppercase();
        address
    };
    Cart::change(key(asked)?, |cart| {
        let typed = &mut cart.typed;
        if let Some(billing) = body.get("billing_address").filter(|one| one.is_object()) {
            typed.billing = country(address_in(billing));
            if let Some(email) = billing["email"].as_str() {
                typed.email = line(email, 255);
            }
        }
        match body.get("shipping_address") {
            Some(Value::Null) => typed.shipping = None,
            Some(shipping) if shipping.is_object() => typed.shipping = Some(country(address_in(shipping))),
            _ => {}
        }
        if let Some(payment) = body["payment_method"].as_str() {
            typed.payment = line(payment, 64);
        }
        if let Some(note) = body["customer_note"].as_str() {
            typed.note = note.trim().chars().take(2_000).collect();
        }
        typed.agrees = body["agrees_to_terms"] == true;
        Ok((Changes::new(), ()))
    })
}

fn order(asked: &Asked) -> Result<Answer, Error> {
    customer(asked)?;
    let words = Words::of(&asked.language);
    let agreed = Agreed {
        total: asked.body["total"].as_i64(),
        via: "api",
        language: &asked.language,
    };
    let answer = match orders::place(key(asked)?, &agreed)? {
        Ok(order) => {
            let page = site()?.address.map(|address| format!("{address}{}", order.page()));
            Answer::made(json!({
                "order_id": order.order, "order_number": order.number.unwrap_or_default().to_string(), "order_key": order.key,
                "status": order.status, "total": order.total, "currency_code": order.currency,
                "payment_url": order.payment_link, "order_url": page,
            }))
            .remember()
        }
        Err(Not::Already(key)) => {
            let mut answer = wrong(
                "already_ordered",
                words.pick("This is ordered already.", "Dette er alt bestilt."),
            );
            answer.status = 409;
            answer.body["error"]["order_key"] = key.into();
            answer
        }
        Err(Not::Cart) => wrong(
            "cart",
            words.pick(
                "Something in the cart can’t be ordered.",
                "Noe i handlekurven kan ikke bestilles.",
            ),
        ),
        Err(Not::Cost) => wrong(
            "total",
            words.pick("The total is another one now.", "Summen er en annen nå."),
        ),
        Err(Not::Said(Said {
            text, wrong: fields, ..
        })) => {
            let mut answer = wrong("invalid", text);
            answer.body["error"]["fields"] = json!(fields);
            answer
        }
    };
    Ok(answer)
}
