//! The orders, the customers and the rules of the shop in the site's API. The site has checked that the caller may administer it.
//!
//! | | |
//! |---|---|
//! | `orders`, and `orders/<id>` | read them, and change the `status` |
//! | `orders/<id>/notes`, `refunds` | read them, and add one |
//! | `customers`, and `customers/<id>` | read them |
//! | `coupons`, `taxes`, and one of them after it | read, make, change and delete |
//! | `shipping/zones`, `<id>`, `<id>/methods`, and `<id>` | the same |
//! | `payment_gateways`, and one of them after it | read, and change |
//!
//! Amounts are texts, such as `"249.00"`, because a number with decimals isn't exact. **Only a person can pay money back or decide how
//! people pay,** so a program that somebody has connected is told no.

use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::api::{Answer, Asked};
use componentor_plugin_sdk::settings::Settings;
use componentor_plugin_sdk::tables::table;
use serde_json::{Value, json};

use crate::clock::iso;
use crate::coupons::Coupon;
use crate::deciding::{self, Wrong, ways_to_pay};
use crate::desk::customers::{Customer, bought, found, some};
use crate::desk::orders::{why, why_not_back};
use crate::desk::rules::{last_day, name_of_class};
use crate::money::Currency;
use crate::orders::{self, NoRefund, Order, add_note, can_become};
use crate::paying::{Gateway, Provider};
use crate::register::{Wanted, refund, written};
use crate::rules::{Rate, Way, Zone};
use crate::words::Words;

fn one(order: &Order) -> Result<Answer, Error> {
    let mut all = written(std::slice::from_ref(order))?;
    Ok(all.pop().map_or_else(Answer::nothing_there, Answer::fine))
}

fn only_people(words: &Words) -> Answer {
    let why = words.pick(
        "Only a person can do this, in the dashboard.",
        "Bare en person kan gjøre dette, i kontrollpanelet.",
    );
    Answer::wrong(403, "only_people", why)
}

/// What was sent, as the fields of a form have it.
fn sent(body: &Value) -> impl Fn(&str) -> Option<String> + '_ {
    |name| {
        Some(match body.get(name)? {
            Value::Null => String::new(),
            Value::String(text) => text.clone(),
            Value::Bool(is_on) => if *is_on { "yes" } else { "no" }.to_owned(),
            other => other.to_string(),
        })
    }
}

fn fields(wrong: Wrong) -> Answer {
    let first = wrong.values().next().cloned().unwrap_or_default();
    let mut answer = Answer::wrong(422, "invalid", first);
    answer.body["error"]["fields"] = json!(wrong);
    answer
}

pub fn read_orders(asked: Asked) -> Result<Answer, Error> {
    let query = |name: &str| asked.query.get(name).filter(|text| !text.is_empty()).cloned();
    match asked.at().as_slice() {
        [] => {
            let page = asked.page();
            let wanted = Wanted {
                status: query("status").filter(|status| status != "any"),
                search: query("search"),
                customer: query("customer"),
            };
            let (found, all) = wanted.find(page.skips(), page.size)?;
            Ok(Answer::list(written(&found)?.into(), all, page))
        }
        [id] => Order::find(id)?.map_or_else(|| Ok(Answer::nothing_there()), |order| one(&order)),
        [id, what @ ("notes" | "refunds")] => {
            let Some(order) = Order::find(id)? else {
                return Ok(Answer::nothing_there());
            };
            Ok(Answer::fine(if *what == "notes" {
                notes(&order)?
            } else {
                order.refunds()?.iter().map(refund).collect()
            }))
        }
        _ => Ok(Answer::nothing_there()),
    }
}

fn notes(order: &Order) -> Result<Value, Error> {
    let notes = order.notes()?.into_iter();
    Ok(notes
        .map(|note| json!({ "id": note.id, "date_created": iso(note.at), "note": note.text, "customer_note": note.for_customer }))
        .collect())
}

pub fn change_orders(asked: Asked) -> Result<Answer, Error> {
    let words = Words::of(&asked.language);
    let (body, method) = (&asked.body, asked.method.as_str());
    let at = asked.at();
    let [id, rest @ ..] = at.as_slice() else {
        return Ok(Answer::nothing_there());
    };
    let Some(order) = Order::find(id)? else {
        return Ok(Answer::nothing_there());
    };
    match rest {
        [] if matches!(method, "PUT" | "PATCH" | "POST") => {
            let to = body["status"].as_str().unwrap_or_default();
            if to == order.status {
                return one(&order);
            }
            if !can_become(&order.status, to) {
                return Ok(Answer::wrong(
                    422,
                    "status",
                    why(&orders::NoTurn::NotFrom(order.status), &asked.language),
                ));
            }
            match orders::by_hand(id, to, " (API)")? {
                Ok(order) => one(&order),
                Err(no) => Ok(Answer::wrong(409, "status", why(&no, &asked.language))),
            }
        }
        ["notes"] if method == "POST" => {
            let text = body["note"].as_str().map(str::trim).unwrap_or_default();
            if text.is_empty() {
                return Ok(Answer::wrong(
                    422,
                    "note",
                    words.pick("Write something first.", "Skriv noe først."),
                ));
            }
            add_note(&order, text, body["customer_note"] == true)?;
            Ok(Answer::made(notes(&order)?))
        }
        ["refunds"] if method == "POST" => {
            if asked.is_program {
                return Ok(only_people(words));
            }
            let typed = sent(body)("amount").unwrap_or_default();
            let Some(amount) = order.money().read(&typed) else {
                return Ok(Answer::wrong(422, "amount", words.no_price(&typed)));
            };
            let reason = body["reason"].as_str().unwrap_or_default();
            match orders::pay_back(id, amount, reason, body["restock"] == true)? {
                Ok(order) => Ok(Answer::made(order.refunds()?.iter().map(refund).collect())),
                Err(no) => {
                    let status = if matches!(no, NoRefund::Said(_)) { 409 } else { 422 };
                    Ok(Answer::wrong(
                        status,
                        "refund",
                        why_not_back(&no, &order, &asked.language),
                    ))
                }
            }
        }
        _ => Ok(Answer::nothing_there()),
    }
}

pub fn read_people(asked: Asked) -> Result<Answer, Error> {
    let currency = Currency::now()?;
    match asked.at().as_slice() {
        [] => {
            let page = asked.page();
            let rows = found(asked.query.get("search").map(String::as_str));
            let number = rows.count()?;
            let all = some(rows, page.skips(), page.size)?;
            let all = all
                .iter()
                .zip(bought(&all)?)
                .map(|(one, bought)| one.written(bought, &currency));
            Ok(Answer::list(all.collect(), number, page))
        }
        [id] => {
            let Some(customer) = Customer::find(id)? else {
                return Ok(Answer::nothing_there());
            };
            let bought = bought(std::slice::from_ref(&customer))?.pop().unwrap_or_default();
            Ok(Answer::fine(customer.written(bought, &currency)))
        }
        _ => Ok(Answer::nothing_there()),
    }
}

fn coupon(one: &Coupon, currency: &Currency) -> Value {
    let plain = |amount: Option<i64>| amount.map(|amount| currency.plain(amount));
    let amount = if one.discount_type == "percent" {
        orders::percent(one.amount).trim_end_matches('%').to_owned()
    } else {
        currency.plain(one.amount)
    };
    json!({
        "id": one.id, "code": one.code, "description": one.description, "discount_type": one.discount_type, "amount": amount,
        "date_expires": last_day(one), "minimum_amount": plain(one.minimum_amount), "maximum_amount": plain(one.maximum_amount),
        "usage_limit": one.usage_limit, "usage_count": one.usage_count, "individual_use": one.individual_use == Some(true),
        "exclude_sale_items": one.exclude_sale_items == Some(true), "free_shipping": one.free_shipping == Some(true),
    })
}

fn tax(one: &Rate, language: &str) -> Value {
    json!({
        "id": one.id, "country": one.country, "class": one.class, "name": name_of_class(&one.class, language),
        "rate": orders::percent(one.rate).trim_end_matches('%'),
    })
}

fn zone(one: &Zone) -> Value {
    json!({ "id": one.id, "name": one.name, "countries": one.countries().collect::<Vec<_>>(), "order": one.position })
}

fn way(one: &Way, currency: &Currency) -> Value {
    json!({
        "id": one.id, "method_id": one.method, "title": one.title, "cost": currency.plain(one.cost),
        "minimum": one.minimum.map(|least| currency.plain(least)), "order": one.position,
    })
}

fn gateway(one: &Gateway, provider: Option<&Provider>) -> Value {
    json!({
        "id": one.gateway, "title": one.title, "description": one.description, "enabled": one.enabled, "days": one.days,
        "is_ready": provider.is_none_or(|one| one.is_ready), "is_test": provider.is_some_and(|one| one.is_test),
    })
}

fn listed(all: impl Iterator<Item = Value>) -> Answer {
    Answer::fine(all.collect())
}

fn found_one<T>(all: &[T], is_it: impl Fn(&&T) -> bool, describe: impl Fn(&T) -> Value) -> Answer {
    all.iter()
        .find(is_it)
        .map_or_else(Answer::nothing_there, |one| Answer::fine(describe(one)))
}

pub fn read_rules(asked: Asked) -> Result<Answer, Error> {
    let currency = Currency::of(&Settings::read()?);
    let language = asked.language.as_str();
    let at = asked.at();
    Ok(match (asked.resource.as_str(), at.as_slice()) {
        ("coupons", []) => {
            let page = asked.page();
            let rows = table("coupons");
            let number = rows.count()?;
            let all: Vec<Coupon> = rows.sort_down("id").skip(page.skips()).limit(page.size).get()?;
            Answer::list(all.iter().map(|one| coupon(one, &currency)).collect(), number, page)
        }
        ("coupons", [id]) => {
            let all: Vec<Coupon> = by_id("coupons", id)?;
            found_one(&all, |_| true, |one| coupon(one, &currency))
        }
        ("taxes", []) => {
            let all: Vec<Rate> = table("tax_rates").sort("country").limit(200).get()?;
            listed(all.iter().map(|one| tax(one, language)))
        }
        ("taxes", [id]) => {
            let all: Vec<Rate> = by_id("tax_rates", id)?;
            found_one(&all, |_| true, |one| tax(one, language))
        }
        ("shipping", ["zones"]) => listed(Zone::all()?.iter().map(zone)),
        ("shipping", ["zones", id]) => found_one(&Zone::all()?, |one| one.id == **id, zone),
        ("shipping", ["zones", id, "methods"]) => listed(
            Way::all()?
                .iter()
                .filter(|one| one.zone == **id)
                .map(|one| way(one, &currency)),
        ),
        ("shipping", ["zones", id, "methods", method]) => found_one(
            &Way::all()?,
            |one| one.zone == **id && one.id == **method,
            |one| way(one, &currency),
        ),
        ("payment_gateways", []) => listed(
            ways_to_pay(language)?
                .iter()
                .map(|(one, provider)| gateway(one, provider.as_ref())),
        ),
        ("payment_gateways", [id]) => found_one(
            &ways_to_pay(language)?,
            |(one, _)| one.gateway == **id,
            |(one, provider)| gateway(one, provider.as_ref()),
        ),
        _ => Answer::nothing_there(),
    })
}

fn by_id<T: serde::de::DeserializeOwned>(name: &str, id: &str) -> Result<Vec<T>, Error> {
    table(name)
        .filter(componentor_plugin_sdk::tables::col("id").is_id(id))
        .limit(1)
        .get()
}

/// Read what was written, and give it back.
fn reread(asked: &Asked, path: &[&str], status: u16) -> Result<Answer, Error> {
    let mut answer = read_rules(Asked {
        method: "GET".to_owned(),
        path: path.iter().map(|&part| part.to_owned()).collect(),
        ..asked.clone()
    })?;
    if answer.status == 200 {
        answer.status = status;
    }
    Ok(answer)
}

/// Delete something, and give back what it was.
fn delete(asked: &Asked, how: impl FnOnce() -> Result<bool, Error>) -> Result<Answer, Error> {
    let was = reread(asked, &asked.at(), 200)?;
    Ok(if how()? { was } else { Answer::nothing_there() })
}

pub fn change_rules(asked: Asked) -> Result<Answer, Error> {
    let words = Words::of(&asked.language);
    let (language, sent) = (asked.language.as_str(), sent(&asked.body));
    let method = asked.method.as_str();
    let is_edit = matches!(method, "PUT" | "PATCH" | "POST");
    let at = asked.at();
    let (written, before) = match (asked.resource.as_str(), at.as_slice()) {
        ("coupons", [id]) if method == "DELETE" => return delete(&asked, || deciding::delete("coupons", id)),
        ("taxes", [id]) if method == "DELETE" => return delete(&asked, || deciding::delete("tax_rates", id)),
        ("shipping", ["zones", id]) if method == "DELETE" => return delete(&asked, || deciding::delete_zone(id)),
        ("shipping", ["zones", _, "methods", id]) if method == "DELETE" => {
            return delete(&asked, || deciding::delete("shipping_methods", id));
        }
        ("coupons", []) if method == "POST" => (deciding::coupon(None, &sent, language)?, &[][..]),
        ("taxes", []) if method == "POST" => (deciding::tax(None, &sent, language)?, &[][..]),
        ("shipping", ["zones"]) if method == "POST" => (deciding::zone(None, &sent, language)?, &["zones"][..]),
        ("shipping", ["zones", id, "methods"]) if method == "POST" => {
            if !Zone::all()?.iter().any(|one| one.id == **id) {
                return Ok(Answer::nothing_there());
            }
            (deciding::way(id, None, &sent, language)?, &at[..])
        }
        ("coupons", [id]) if is_edit => match by_id::<Coupon>("coupons", id)?.pop() {
            Some(one) => (deciding::coupon(Some(&one), &sent, language)?, &[][..]),
            None => return Ok(Answer::nothing_there()),
        },
        ("taxes", [id]) if is_edit => match by_id::<Rate>("tax_rates", id)?.pop() {
            Some(one) => (deciding::tax(Some(&one), &sent, language)?, &[][..]),
            None => return Ok(Answer::nothing_there()),
        },
        ("shipping", ["zones", id]) if is_edit => match by_id::<Zone>("shipping_zones", id)?.pop() {
            Some(one) => (deciding::zone(Some(&one), &sent, language)?, &["zones"][..]),
            None => return Ok(Answer::nothing_there()),
        },
        ("shipping", ["zones", zone, "methods", id]) if is_edit => match by_id::<Way>("shipping_methods", id)?.pop() {
            Some(one) if one.zone == **zone => (deciding::way(zone, Some(&one), &sent, language)?, &at[..3]),
            _ => return Ok(Answer::nothing_there()),
        },
        ("payment_gateways", [id]) if is_edit => {
            if asked.is_program {
                return Ok(only_people(words));
            }
            let all = ways_to_pay(language)?;
            let Some((one, provider)) = all.iter().find(|(one, _)| one.gateway == **id) else {
                return Ok(Answer::nothing_there());
            };
            if sent("enabled").as_deref() == Some("yes") && provider.as_ref().is_some_and(|one| !one.is_ready) {
                let why = words.pick(
                    "Fill in the settings of its plugin first.",
                    "Fyll inn innstillingene til utvidelsen først.",
                );
                return Ok(Answer::wrong(409, "not_ready", why));
            }
            return match deciding::payment(one, &sent, language)? {
                Ok(()) => reread(&asked, &at, 200),
                Err(wrong) => Ok(fields(wrong)),
            };
        }
        _ => return Ok(Answer::nothing_there()),
    };
    match written {
        Ok(id) => {
            let is_new = method == "POST" && at.last() != Some(&id.as_str());
            let path: Vec<&str> = before.iter().copied().chain(std::iter::once(id.as_str())).collect();
            reread(&asked, &path, if is_new { 201 } else { 200 })
        }
        Err(wrong) => Ok(fields(wrong)),
    }
}
