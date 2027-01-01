//! What the elements of the shop show. Each is about the product that it's on, or that a list shows.

use componentor_plugin_sdk::elements::Asked;
use componentor_plugin_sdk::settings::Settings;
use componentor_plugin_sdk::tables::{col, table};
use componentor_plugin_sdk::{Error, now};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::attributes::Translated;
use crate::money::Currency;
use crate::product::{Cost, Product, Variation, name_of};
use crate::stock::{State, Status, Stock, usually_low};
use crate::words::Words;

fn product(asked: &Asked) -> Result<Option<Product>, Error> {
    match &asked.entry {
        Some(entry) if entry.ty == "product" => Product::of_entry(&entry.id),
        _ => Ok(None),
    }
}

/// What a product that is sold in several ways costs, in each of them.
fn costs(product: &Product) -> Result<Vec<Cost>, Error> {
    match product.kind.as_str() {
        "variable" => {
            let all = product.variations()?;
            Ok(all
                .iter()
                .filter(|one| one.hidden != Some(true))
                .map(Variation::cost)
                .collect())
        }
        "grouped" => {
            #[derive(Deserialize)]
            struct Of {
                product: String,
            }
            let mut all = Vec::new();
            for id in product.grouped() {
                let page: Option<Of> = table("product_pages").filter(col("entry").is(id.as_str())).first()?;
                let one = page.map(|page| Product::find(&page.product)).transpose()?.flatten();
                all.extend(one.filter(|one| one.kind == "simple").map(|one| one.cost()));
            }
            Ok(all)
        }
        _ => Ok(vec![product.cost()]),
    }
}

pub fn price(asked: Asked) -> Result<Value, Error> {
    let Some(product) = product(&asked)? else {
        return Ok(json!({}));
    };
    let currency = Currency::now()?;
    let theirs = Currency(product.currency.clone());
    let write = |amount: i64| currency.written(currency.from(amount, &theirs), &asked.language);
    let now = now()?;
    let costs = costs(&product)?;
    let mut all: Vec<(i64, &Cost)> = costs.iter().filter_map(|cost| Some((cost.now(now)?, cost))).collect();
    all.sort_by_key(|(price, _)| *price);
    let Some((lowest, cost)) = all.first() else {
        return Ok(json!({}));
    };
    let differs = all.last().is_some_and(|(highest, _)| highest > lowest);
    let before = cost.regular.filter(|_| !differs && cost.is_on_sale(now));
    Ok(json!({ "price": write(*lowest), "before": before.map(write), "differs": differs }))
}

/// What visitors read about how many there are.
fn in_words(state: State, settings: &Settings, words: &Words) -> String {
    let shows = match settings.get("show_stock") {
        Some("always") => true,
        Some("never") => false,
        _ => state.is_low,
    };
    match (state.status, state.left) {
        (Status::Out, _) => words.sold_out.to_owned(),
        (Status::Backorder, _) => words.backorder.to_owned(),
        (Status::In, Some(left)) if shows && left > 0 => words.left(left),
        (Status::In, _) => words.in_stock.to_owned(),
    }
}

pub fn in_stock(asked: Asked) -> Result<Value, Error> {
    let Some(product) = product(&asked)?.filter(|one| matches!(one.kind.as_str(), "simple" | "variable")) else {
        return Ok(json!({}));
    };
    let words = Words::of(&asked.language);
    let settings = Settings::read()?;
    let low = usually_low(&settings);
    let stock = Stock::of(&product.product)?;
    let state = if product.kind == "variable" {
        let all = product.variations()?;
        let shown = all.iter().filter(|one| one.hidden != Some(true));
        let states: Vec<_> = shown.map(|one| stock.state(&product, Some(one), low)).collect();
        // It's there as long as one of them is.
        let mut status = [Status::In, Status::Backorder].into_iter();
        let status = status.find(|status| states.iter().any(|one| one.status == *status));
        State {
            status: status.unwrap_or(Status::Out),
            left: None,
            is_low: false,
        }
    } else {
        stock.state(&product, None, low)
    };
    Ok(json!({
        "text": in_words(state, &settings, words), "is_out": state.status == Status::Out,
        "is_low": state.is_low && settings.get("show_stock") != Some("never"),
    }))
}

/// The variations that somebody can choose between, with the price of each.
pub fn choices(asked: Asked) -> Result<Value, Error> {
    let Some(product) = product(&asked)?.filter(|one| one.kind == "variable") else {
        return Ok(json!({ "choices": [] }));
    };
    let words = Words::of(&asked.language);
    let settings = Settings::read()?;
    let (currency, theirs) = (Currency::of(&settings), Currency(product.currency.clone()));
    let write = |amount: i64| currency.written(currency.from(amount, &theirs), &asked.language);
    let translated = Translated::to(&asked.language, &product.attributes())?;
    let stock = Stock::of(&product.product)?;
    let now = now()?;
    let low = usually_low(&settings);
    let all = product.variations()?;
    let shown = all
        .iter()
        .filter(|one| one.hidden != Some(true) && one.regular_price.is_some());
    let choices = shown.map(|one| {
        let (state, cost) = (stock.state(&product, Some(one), low), one.cost());
        json!({
            "name": name_of(&translated.chosen(one.chosen()), words),
            "price": cost.now(now).map(write),
            "before": cost.regular.filter(|_| cost.is_on_sale(now)).map(write),
            "stock": in_words(state, &settings, words),
            "is_out": state.status == Status::Out,
        })
    });
    Ok(json!({ "choices": choices.collect::<Vec<_>>() }))
}

/// What is worth knowing: the attributes, the weight and the size.
pub fn facts(asked: Asked) -> Result<Value, Error> {
    let Some(product) = product(&asked)? else {
        return Ok(json!({ "facts": [] }));
    };
    let words = Words::of(&asked.language);
    let settings = Settings::read()?;
    let attributes = product.attributes();
    let translated = Translated::to(&asked.language, &attributes)?;
    let mut facts: Vec<(String, String)> = Vec::new();
    for one in attributes.iter().filter(|one| one.visible) {
        let options = one.options.iter().map(|option| translated.option(&one.name, option));
        facts.push((
            translated.name(&one.name).to_owned(),
            options.collect::<Vec<_>>().join(", "),
        ));
    }
    let number = |text: &str| {
        if words.has_comma {
            text.replace('.', ",")
        } else {
            text.to_owned()
        }
    };
    if let Some(weight) = &product.weight {
        let unit = settings.get("weight_unit").unwrap_or("kg");
        facts.push((words.weight.to_owned(), format!("{}\u{a0}{unit}", number(weight))));
    }
    let sizes = [&product.length, &product.width, &product.height];
    let sizes: Vec<_> = sizes.into_iter().flatten().map(|size| number(size)).collect();
    if !sizes.is_empty() {
        let unit = settings.get("dimension_unit").unwrap_or("cm");
        facts.push((words.size.to_owned(), format!("{}\u{a0}{unit}", sizes.join(" × "))));
    }
    if let Some(sku) = &product.sku {
        facts.push((words.sku.to_owned(), sku.clone()));
    }
    let facts: Vec<_> = facts
        .into_iter()
        .map(|(name, text)| json!({ "name": name, "text": text }))
        .collect();
    Ok(json!({ "facts": facts }))
}

/// The button that buys it: into the cart, or on to where it's sold.
pub fn buy(asked: Asked) -> Result<Value, Error> {
    #[derive(Deserialize)]
    struct Page {
        button_text: Option<String>,
    }
    let Some(product) = product(&asked)? else {
        return Ok(json!({}));
    };
    if product.kind != "external" {
        return crate::carts::buy(&asked, &product);
    }
    let entry = asked.entry.as_ref().map(|entry| entry.id.as_str()).unwrap_or_default();
    let page: Option<Page> = table("product_pages").filter(col("entry").is(entry)).first()?;
    let text = page.and_then(|page| page.button_text);
    let text = text.unwrap_or_else(|| Words::of(&asked.language).buy.to_owned());
    Ok(json!({ "address": product.external_url, "text": text }))
}
