//! What AI tools can do with the shop. An administrator turns each of them on, and the site holds them to the rules for AI.

use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::api::Asked;
use componentor_plugin_sdk::entries::of;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::api::{self, PRODUCT};
use crate::clock::iso;
use crate::desk::orders::why;
use crate::given::{self, Given};
use crate::orders::{NoTurn, Order, add_note, by_hand};
use crate::product::{kind, rows, text};
use crate::register::{Wanted, names, written};
use crate::shown::{self, Shop};
use crate::stock::Counter;
use crate::words::Words;
use crate::writing::{self, Done, LIVE};

/// An AI works in English.
const IN: &str = "en";

#[derive(Deserialize)]
pub struct Find {
    search: Option<String>,
    sku: Option<String>,
    /// Of an order.
    status: Option<String>,
    page: Option<i64>,
}

pub fn find(asked: Find) -> Result<Value, Error> {
    let status = asked.search.as_ref().map(|_| "any".to_owned());
    let page = asked.page.unwrap_or(1).max(1).to_string();
    let query = [
        ("search", asked.search),
        ("status", status),
        ("sku", asked.sku),
        ("page", Some(page)),
        ("per_page", Some("20".to_owned())),
    ];
    let said = api::read(Asked {
        method: "GET".to_owned(),
        resource: "products".to_owned(),
        query: query
            .into_iter()
            .filter_map(|(name, value)| Some((name.to_owned(), value?)))
            .collect(),
        language: IN.to_owned(),
        ..Asked::default()
    })?;
    let some = said.body.as_array().map_or(&[][..], Vec::as_slice).iter().map(short);
    Ok(json!({ "products": some.collect::<Vec<_>>(), "in_all": said.total.map(|(all, _)| all) }))
}

/// What there is to say about a product in a list.
fn short(all: &Value) -> Value {
    let names = [
        "id",
        "name",
        "type",
        "status",
        "has_changes",
        "sku",
        "currency",
        "price",
        "on_sale",
        "stock_status",
        "stock_quantity",
    ];
    names
        .into_iter()
        .map(|name| (name.to_owned(), all[name].clone()))
        .collect::<Map<_, _>>()
        .into()
}

#[derive(Deserialize)]
pub struct Get {
    id: String,
}

pub fn get(asked: Get) -> Result<Value, Error> {
    let written = of(PRODUCT).get(&asked.id)?;
    let shop = Shop::now()?;
    let mut all = shown::product(&written, &shop)?;
    if kind(&written.fields) == "variable" {
        all["variations"] = shown::variations(&written, &shop)?.into();
    }
    Ok(all)
}

pub fn save(asked: Map<String, Value>) -> Result<Value, Error> {
    let words = Words::of(IN);
    let mut asked = asked;
    let publish = asked.remove("publish") == Some(Value::Bool(true));
    let id = asked
        .remove("id")
        .and_then(|id| Some(id.as_str()?.to_owned()))
        .filter(|id| !id.is_empty());
    asked.retain(|_, value| !value.is_null());
    let given = Given::default().of(&asked.into(), words, |name, value| given::product(name, value, words));
    let mut given = given.map_err(Error::new)?;
    let done = match id {
        Some(id) => {
            given.status = publish.then(|| LIVE.to_owned());
            writing::change(PRODUCT, of(PRODUCT).get(&id)?, given, true)?
        }
        None if given.name.as_deref().is_none_or(str::is_empty) => return Err(Error::new(words.no_name)),
        None => writing::create(PRODUCT, given, if publish { LIVE } else { "draft" })?,
    };
    let (written, why) = match done {
        Done::All(written) => (written, None),
        Done::Draft(written, why) => (written, Some(why)),
        Done::MayNotCount => return Err(Error::new(words.may_not_count)),
    };
    let mut all = shown::product(&written, &Shop::now()?)?;
    if let Some(why) = why {
        all["is_not_published"] = why.into();
    }
    Ok(all)
}

#[derive(Deserialize)]
pub struct HowMany {
    id: String,
    variation: Option<String>,
    quantity: i64,
}

pub fn set_stock(asked: HowMany) -> Result<Value, Error> {
    let words = Words::of(IN);
    let written = of(PRODUCT).get(&asked.id)?;
    let counter = Counter::of(&written)?.ok_or_else(|| Error::new(words.may_not_count))?;
    let shop = Shop::now()?;
    match asked.variation.as_deref().filter(|id| !id.is_empty()) {
        Some(variation) => {
            writing::stock_of(&counter, &written, variation, asked.quantity, words)?;
            let is_it = |row: &&crate::product::Fields| text(row, "_id") == Some(variation);
            let alone = rows(&written.fields, "variations")
                .find(is_it)
                .is_some_and(writing::counts_alone);
            Ok(json!({ "id": asked.id, "variation": variation, "quantity": asked.quantity, "is_counted": alone }))
        }
        None => {
            counter.write_all(asked.quantity)?;
            let all = shown::product(&written, &shop)?;
            Ok(json!({ "id": asked.id, "quantity": asked.quantity, "is_counted": all["manage_stock"] }))
        }
    }
}

pub fn find_orders(asked: Find) -> Result<Value, Error> {
    const EACH: u32 = 20;
    let page = u32::try_from(asked.page.unwrap_or(1).max(1) - 1)
        .unwrap_or(0)
        .min(100_000);
    let wanted = Wanted {
        status: asked.status,
        search: asked.search,
        customer: None,
    };
    let (found, all) = wanted.find(page * EACH, EACH)?;
    let names = names(&found)?;
    let orders = found.iter().map(|order| {
        json!({
            "id": order.order, "number": order.number.unwrap_or_default().to_string(), "status": order.status,
            "customer": names.get(&order.order), "total": order.money().plain(order.total), "currency": order.currency,
            "date_created": iso(order.date_created), "is_paid": order.is_paid(),
        })
    });
    Ok(json!({ "orders": orders.collect::<Vec<_>>(), "in_all": all }))
}

pub fn get_order(asked: Get) -> Result<Value, Error> {
    let Some(order) = Order::find(&asked.id)? else {
        return Ok(json!({ "error": why(&NoTurn::Gone, IN) }));
    };
    let mut all = written(std::slice::from_ref(&order))?.pop().unwrap_or_default();
    let notes = order.notes()?.into_iter();
    all["notes"] = notes
        .map(|note| json!({ "note": note.text, "for_customer": note.for_customer, "date_created": iso(note.at) }))
        .collect();
    Ok(all)
}

#[derive(Deserialize)]
pub struct Change {
    id: String,
    status: Option<String>,
    note: Option<String>,
    for_customer: Option<bool>,
}

pub fn update_order(asked: Change) -> Result<Value, Error> {
    let Some(order) = Order::find(&asked.id)? else {
        return Ok(json!({ "error": why(&NoTurn::Gone, IN) }));
    };
    if let Some(to) = asked.status.filter(|to| !to.is_empty() && *to != order.status) {
        by_hand(&order.order, &to, " (AI)")?.map_err(|no| Error::new(why(&no, IN)))?;
    }
    if let Some(note) = asked.note.filter(|note| !note.trim().is_empty()) {
        add_note(&order, &note, asked.for_customer == Some(true))?;
    }
    get_order(Get { id: asked.id })
}
