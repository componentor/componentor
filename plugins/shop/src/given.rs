//! What programs and AI tools send for a product, as the fields that people fill in. So the site checks it in the same way, and it's
//! in the history like everything else that is written.

use serde_json::{Map, Value, json};

use crate::words::Words;

type Read<T> = Result<T, String>;
/// A field and its value. `null` empties it.
pub type Field = (&'static str, Value);

/// What was sent for something, and what isn't among its fields.
#[derive(Debug, Default)]
pub struct Given {
    pub fields: Vec<Field>,
    pub name: Option<String>,
    pub slug: Option<String>,
    pub language: Option<String>,
    pub parent: Option<String>,
    pub status: Option<String>,
    pub quantity: Option<i64>,
}

impl Given {
    pub fn of(
        mut self,
        body: &Value,
        words: &Words,
        field: impl Fn(&str, &Value) -> Option<Read<Vec<Field>>>,
    ) -> Read<Self> {
        let body = body.as_object().ok_or(words.not_an_object)?;
        for (name, value) in body {
            let wrong = || words.wrong_value(name);
            let some = |value: &Value| {
                value
                    .as_str()
                    .map(|text| Some(text.trim().to_owned()))
                    .ok_or_else(wrong)
            };
            match name.as_str() {
                "name" => self.name = some(value)?,
                "slug" => self.slug = some(value)?,
                "language" => self.language = some(value)?,
                "status" => self.status = some(value)?,
                "parent" if value.is_null() => self.parent = None,
                "parent" => self.parent = some(value)?,
                "stock_quantity" if value.is_null() => {}
                "stock_quantity" => {
                    let number = value.as_i64().or_else(|| value.as_str()?.trim().parse().ok());
                    let number = number.filter(|number| (-1_000_000..=1_000_000_000).contains(number));
                    self.quantity = Some(number.ok_or_else(wrong)?);
                }
                // What the shop says itself. A program sends back what it has read.
                "id" | "group" | "price" | "on_sale" | "currency" | "has_changes" | "variations" => {}
                _ => match field(name, value) {
                    Some(fields) => self.fields.extend(fields?),
                    None => return Err(words.unknown(name)),
                },
            }
        }
        Ok(self)
    }

    pub fn into_map(self) -> Map<String, Value> {
        let has = self.fields.into_iter().filter(|(_, value)| !value.is_null());
        has.map(|(name, value)| (name.to_owned(), value)).collect()
    }
}

/// A text, or nothing when it's empty.
fn a_text(value: &Value) -> Option<Value> {
    match value {
        Value::Null => Some(Value::Null),
        Value::String(text) if text.trim().is_empty() => Some(Value::Null),
        Value::String(text) => Some(text.trim().into()),
        _ => None,
    }
}

/// Prices and sizes are texts, and some programs send numbers.
fn a_price(value: &Value) -> Option<Value> {
    value
        .as_number()
        .map_or_else(|| a_text(value), |number| Some(number.to_string().into()))
}

fn a_number(value: &Value) -> Option<Value> {
    match a_text(value) {
        Some(Value::String(text)) => serde_json::from_str::<serde_json::Number>(&text)
            .ok()
            .map(Value::Number),
        Some(nothing) => Some(nothing),
        None => value.is_number().then(|| value.clone()),
    }
}

fn a_switch(value: &Value) -> Option<Value> {
    value.is_boolean().then(|| value.clone())
}

/// `2026-12-30T08:15:00`, with or without the `Z`. It's always the world's clock.
fn a_time(value: &Value) -> Option<Value> {
    match a_text(value)? {
        Value::String(text) if text.ends_with('Z') => Some(text.into()),
        Value::String(text) if text.contains('T') => Some(format!("{text}Z").into()),
        Value::String(day) => Some(format!("{day}T00:00:00Z").into()),
        nothing => Some(nothing),
    }
}

/// An id, or an object with one.
fn an_id(value: &Value) -> Option<&str> {
    value.as_str().or_else(|| value.get("id")?.as_str())
}

fn many(value: &Value) -> Option<Vec<&str>> {
    value.as_array()?.iter().map(an_id).collect()
}

fn relation(value: &Value) -> Option<Value> {
    let ids = many(value)?;
    Some(if ids.is_empty() { Value::Null } else { ids.into() })
}

/// What a product has in this field.
pub fn product(name: &str, value: &Value, words: &Words) -> Option<Read<Vec<Field>>> {
    let one = |field: &'static str, read: Option<Value>| {
        let read = read.map(|value| vec![(field, value)]);
        Some(read.ok_or_else(|| words.wrong_value(name)))
    };
    match name {
        "type" => one("product_type", a_text(value)),
        "sku" => one("sku", a_text(value)),
        "global_unique_id" => one("global_unique_id", a_text(value)),
        "short_description" => one("short_description", a_text(value)),
        "external_url" => one("external_url", a_text(value)),
        "button_text" => one("button_text", a_text(value)),
        "stock_status" => one("stock_status", a_text(value)),
        "backorders" => one("backorders", a_text(value)),
        "tax_status" => one("tax_status", a_text(value)),
        "tax_class" => one("tax_class", a_text(value)),
        "regular_price" => one("regular_price", a_price(value)),
        "sale_price" => one("sale_price", a_price(value)),
        "date_on_sale_from" => one("date_on_sale_from", a_time(value)),
        "date_on_sale_to" => one("date_on_sale_to", a_time(value)),
        "virtual" => one("virtual", a_switch(value)),
        "manage_stock" => one("manage_stock", a_switch(value)),
        "sold_individually" => one("sold_individually", a_switch(value)),
        "low_stock_amount" => one("low_stock_amount", a_number(value)),
        "weight" => one("weight", a_number(value)),
        "categories" => one("categories", relation(value)),
        "tags" => one("tags", relation(value)),
        "brands" => one("brands", relation(value)),
        "upsell_ids" => one("upsells", relation(value)),
        "grouped_products" => one("grouped_products", relation(value)),
        "dimensions" => Some(dimensions(value).ok_or_else(|| words.wrong_value(name))),
        "images" => {
            let images = many(value).map(|ids| {
                let first = ids.first().map_or(Value::Null, |id| json!(id));
                let more = ids.get(1..).filter(|more| !more.is_empty());
                vec![
                    ("main_picture", first),
                    ("gallery", more.map_or(Value::Null, |more| json!(more))),
                ]
            });
            Some(images.ok_or_else(|| words.wrong_value(name)))
        }
        "attributes" => one("attributes", attributes(value)),
        _ => None,
    }
}

fn dimensions(value: &Value) -> Option<Vec<Field>> {
    let sizes = value.as_object()?;
    let read = |(name, value): (&String, &Value)| {
        let field = ["length", "width", "height"].into_iter().find(|field| field == name)?;
        Some((field, a_number(value)?))
    };
    sizes.iter().map(read).collect()
}

fn attributes(value: &Value) -> Option<Value> {
    let row = |one: &Value| {
        let options: Option<Vec<&str>> = match one.get("options") {
            Some(options) => options.as_array()?.iter().map(Value::as_str).collect(),
            None => Some(Vec::new()),
        };
        let options = options?;
        let mut row = json!({
            "options": options.join("\n"), "hidden": one.get("visible").and_then(Value::as_bool) == Some(false),
            "variation": one.get("variation").and_then(Value::as_bool).unwrap_or(false),
        });
        // The shop's own one has its name, in every language.
        match one.get("id").and_then(Value::as_str) {
            Some(id) => row["attribute"] = id.into(),
            None => row["name"] = one.get("name")?.as_str()?.into(),
        }
        Some(row)
    };
    let rows: Vec<Value> = value.as_array()?.iter().map(row).collect::<Option<_>>()?;
    Some(if rows.is_empty() { Value::Null } else { rows.into() })
}

/// What a variation has in this field.
pub fn variation(name: &str, value: &Value, words: &Words) -> Option<Read<Vec<Field>>> {
    let one = |field: &'static str, read: Option<Value>| {
        let read = read.map(|value| vec![(field, value)]);
        Some(read.ok_or_else(|| words.wrong_value(name)))
    };
    match name {
        "sku" => one("sku", a_text(value)),
        "global_unique_id" => one("global_unique_id", a_text(value)),
        "regular_price" => one("regular_price", a_price(value)),
        "sale_price" => one("sale_price", a_price(value)),
        "manage_stock" => one("manage_stock", a_switch(value)),
        "weight" => one("weight", a_number(value)),
        "image" => one(
            "picture",
            if value.is_null() {
                Some(Value::Null)
            } else {
                an_id(value).map(Value::from)
            },
        ),
        "stock_status" => one("sold_out", value.as_str().map(|status| (status == "outofstock").into())),
        "attributes" => one("options", options(value)),
        _ => None,
    }
}

/// `[{ "name": "Size", "option": "Large" }]` as people write it: `Size: Large`.
fn options(value: &Value) -> Option<Value> {
    let line = |one: &Value| {
        let (name, option) = (one.get("name")?.as_str()?, one.get("option")?.as_str()?);
        Some(format!("{name}: {option}"))
    };
    let lines: Vec<String> = value.as_array()?.iter().map(line).collect::<Option<_>>()?;
    Some(lines.join("\n").into())
}

/// What a category, a tag or a brand has.
pub fn term(name: &str, value: &Value, words: &Words) -> Option<Read<Vec<Field>>> {
    let (field, read) = match name {
        "description" => ("description", a_text(value)),
        "image" if value.is_null() => ("main_picture", Some(Value::Null)),
        "image" => ("main_picture", an_id(value).map(Value::from)),
        _ => return None,
    };
    Some(
        read.map(|value| vec![(field, value)])
            .ok_or_else(|| words.wrong_value(name)),
    )
}

/// What an attribute has: its choices, each a name or an object with one. With its `id`, a choice stays the same one.
pub fn attribute(name: &str, value: &Value, words: &Words) -> Option<Read<Vec<Field>>> {
    if name != "terms" {
        return None;
    }
    let row = |one: &Value| {
        let name = one.as_str().or_else(|| one.get("name")?.as_str())?;
        let mut row = json!({ "name": name });
        if let Some(id) = one.get("id").and_then(Value::as_str) {
            row["_id"] = id.into();
        }
        Some(row)
    };
    let rows = value
        .as_array()
        .and_then(|all| all.iter().map(row).collect::<Option<Vec<_>>>());
    Some(
        rows.map(|rows| vec![("terms", rows.into())])
            .ok_or_else(|| words.wrong_value(name)),
    )
}
