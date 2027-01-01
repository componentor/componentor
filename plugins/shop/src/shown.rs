//! Products as programs read them. It's what is written now, also when it isn't live yet: whoever changes something sees it the
//! next time that they ask.

use componentor_plugin_sdk::entries::Written;
use componentor_plugin_sdk::settings::Settings;
use componentor_plugin_sdk::{Error, now};
use serde_json::{Map, Value, json};

use crate::attributes::name_in;
use crate::money::Currency;
use crate::product::{Cost, Fields, Product, Variation, ids, is_on, kind, moment, number, picture, rows, text};
use crate::stock::{State, Stock, usually_low};
use crate::words::Words;

/// What the shop has chosen, and what the time is. It's the same for all products of an answer.
pub struct Shop {
    pub currency: Currency,
    now: i64,
    low: i64,
}

impl Shop {
    pub fn now() -> Result<Self, Error> {
        let settings = Settings::read()?;
        Ok(Self {
            currency: Currency::of(&settings),
            now: now()?,
            low: usually_low(&settings),
        })
    }

    fn amount(&self, fields: &Fields, name: &str) -> Option<i64> {
        self.currency.read(text(fields, name)?)
    }

    fn cost(&self, fields: &Fields) -> Cost {
        let when = |name| text(fields, name).and_then(moment);
        Cost {
            regular: self.amount(fields, "regular_price"),
            sale: self.amount(fields, "sale_price"),
            from: when("date_on_sale_from"),
            to: when("date_on_sale_to"),
        }
    }

    /// What says whether it's in stock.
    fn counted(&self, written: &Written) -> Product {
        let fields = &written.fields;
        Product {
            product: written.group.clone(),
            kind: kind(fields).to_owned(),
            manage_stock: Some(is_on(fields, "manage_stock")),
            stock_status: text(fields, "stock_status").map(str::to_owned),
            backorders: text(fields, "backorders").map(str::to_owned),
            low_stock_amount: fields.get("low_stock_amount").and_then(Value::as_i64),
            ..Product::default()
        }
    }

    fn written(&self, amount: Option<i64>) -> Value {
        amount.map_or_else(|| "".into(), |amount| self.currency.plain(amount).into())
    }

    fn costs(&self, into: &mut Map<String, Value>, cost: Cost) {
        into.insert("price".into(), self.written(cost.now(self.now)));
        into.insert("regular_price".into(), self.written(cost.regular));
        into.insert("sale_price".into(), self.written(cost.sale));
        into.insert("on_sale".into(), cost.is_on_sale(self.now).into());
    }
}

fn stock(into: &mut Map<String, Value>, state: State) {
    into.insert("stock_status".into(), state.status.name().into());
    into.insert("stock_quantity".into(), state.left.into());
}

fn things(fields: &Fields, name: &str) -> Value {
    ids(fields, name).into_iter().map(|id| json!({ "id": id })).collect()
}

fn pictures(fields: &Fields) -> Value {
    let first = picture(fields.get("main_picture"));
    let more = rows(fields, "gallery").filter_map(|row| row.get("picture")?.as_str());
    first.into_iter().chain(more).map(|id| json!({ "id": id })).collect()
}

/// Everything about a product.
pub fn product(written: &Written, shop: &Shop) -> Result<Value, Error> {
    let fields = &written.fields;
    let has = |name: &str| text(fields, name).unwrap_or_default();
    let counted = shop.counted(written);
    let kept = Stock::of(&written.group)?;
    let mut all = json!({
        "id": written.id, "group": written.group, "language": written.language, "name": written.title, "slug": written.slug,
        "status": written.status, "has_changes": written.has_changes, "type": counted.kind,
        "sku": has("sku"), "global_unique_id": has("global_unique_id"), "short_description": has("short_description"),
        "currency": shop.currency.0, "date_on_sale_from": text(fields, "date_on_sale_from"),
        "date_on_sale_to": text(fields, "date_on_sale_to"), "virtual": is_on(fields, "virtual"),
        "external_url": has("external_url"), "button_text": has("button_text"), "manage_stock": is_on(fields, "manage_stock"),
        "tax_status": text(fields, "tax_status").unwrap_or("taxable"), "tax_class": text(fields, "tax_class").unwrap_or("standard"),
        "backorders": text(fields, "backorders").unwrap_or("no"), "low_stock_amount": counted.low_stock_amount,
        "sold_individually": is_on(fields, "sold_individually"), "weight": number(fields, "weight").unwrap_or_default(),
        "dimensions": {
            "length": number(fields, "length").unwrap_or_default(), "width": number(fields, "width").unwrap_or_default(),
            "height": number(fields, "height").unwrap_or_default(),
        },
        "categories": things(fields, "categories"), "tags": things(fields, "tags"), "brands": things(fields, "brands"),
        "images": pictures(fields), "upsell_ids": ids(fields, "upsells"), "grouped_products": ids(fields, "grouped_products"),
    });
    let attributes = rows(fields, "attributes").map(|row| {
        let id = ids(row, "attribute").first().copied();
        let name = match (text(row, "name"), id) {
            (Some(name), _) => name.to_owned(),
            (None, Some(id)) => name_in(id)?.unwrap_or_default(),
            (None, None) => String::new(),
        };
        let options = text(row, "options").unwrap_or_default().lines().map(str::trim);
        let options: Vec<_> = options.filter(|option| !option.is_empty()).collect();
        Ok(json!({
            "id": id, "name": name, "options": options, "visible": !is_on(row, "hidden"), "variation": is_on(row, "variation"),
        }))
    });
    let attributes = attributes.collect::<Result<Vec<_>, Error>>()?;
    let Some(into) = all.as_object_mut() else {
        return Ok(all);
    };
    into.insert("attributes".into(), attributes.into());
    if counted.kind == "variable" {
        let shown = || rows(fields, "variations").filter(|row| !is_on(row, "hidden"));
        let cheapest = shown().map(|row| shop.cost(row)).filter(|cost| cost.regular.is_some());
        shop.costs(into, cheapest.min_by_key(|cost| cost.now(shop.now)).unwrap_or_default());
        let every = rows(fields, "variations").filter_map(|row| text(row, "_id"));
        into.insert("variations".into(), every.collect::<Vec<_>>().into());
    } else {
        shop.costs(into, shop.cost(fields));
    }
    stock(into, kept.state(&counted, None, shop.low));
    Ok(all)
}

/// All variations of a product, in their order.
pub fn variations(written: &Written, shop: &Shop) -> Result<Vec<Value>, Error> {
    let counted = shop.counted(written);
    let kept = Stock::of(&written.group)?;
    let all = rows(&written.fields, "variations").map(|row| {
        let id = text(row, "_id").unwrap_or_default();
        let one = Variation {
            variation: id.to_owned(),
            manage_stock: Some(is_on(row, "manage_stock")),
            sold_out: Some(is_on(row, "sold_out")),
            ..Variation::default()
        };
        let options = text(row, "options").unwrap_or_default().lines().filter_map(|line| line.split_once(':'));
        let options = options.map(|(name, option)| json!({ "name": name.trim(), "option": option.trim() }));
        let mut all = json!({
            "id": id, "status": if is_on(row, "hidden") { "private" } else { "publish" },
            "sku": text(row, "sku").unwrap_or_default(), "global_unique_id": text(row, "global_unique_id").unwrap_or_default(),
            "manage_stock": is_on(row, "manage_stock"), "weight": number(row, "weight").unwrap_or_default(),
            "image": picture(row.get("picture")).map(|id| json!({ "id": id })), "attributes": options.collect::<Vec<_>>(),
        });
        if let Some(into) = all.as_object_mut() {
            shop.costs(into, shop.cost(row));
            stock(into, kept.state(&counted, Some(&one), shop.low));
        }
        all
    });
    Ok(all.collect())
}

/// A category, a tag, a brand or an attribute.
pub fn term(written: &Written) -> Value {
    let fields = &written.fields;
    json!({
        "id": written.id, "group": written.group, "language": written.language, "name": written.title, "slug": written.slug,
        "status": written.status, "parent": written.parent, "description": text(fields, "description").unwrap_or_default(),
        "image": picture(fields.get("main_picture")).map(|id| json!({ "id": id })),
    })
}

pub fn attribute(written: &Written) -> Value {
    let terms = rows(&written.fields, "terms");
    let terms = terms.map(|row| json!({ "id": text(row, "_id"), "name": text(row, "name") }));
    json!({
        "id": written.id, "group": written.group, "language": written.language, "name": written.title, "slug": written.slug,
        "status": written.status, "terms": terms.collect::<Vec<_>>(),
    })
}

/// What the state of an order is called.
pub fn status(status: &str, language: &str) -> String {
    let words = Words::of(language);
    match status {
        "pending" => words.pick("Waits for payment", "Venter på betaling"),
        "processing" => words.pick("To be sent", "Skal sendes"),
        "on-hold" => words.pick("On hold", "På vent"),
        "completed" => words.pick("Done", "Ferdig"),
        "cancelled" => words.pick("Cancelled", "Avbrutt"),
        "refunded" => words.pick("Paid back", "Betalt tilbake"),
        "failed" => words.pick("Failed", "Mislyktes"),
        other => other,
    }
    .to_owned()
}
