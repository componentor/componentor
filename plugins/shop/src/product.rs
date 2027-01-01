//! What a product is: read from the fields that people fill in, and kept in the shop's own tables once it's live. What is shown,
//! and later what is sold, only comes from the tables.

use std::collections::{BTreeMap, BTreeSet};

use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::tables::{Changes, col, table};
use componentor_plugin_sdk::types::{Live, Saved, Saving};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::attributes::{self, Attribute};
use crate::money::Currency;
use crate::words::Words;

/// The values of the fields of an entry.
pub type Fields = Map<String, Value>;

/// A product as it's live.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Product {
    /// The id that its languages have in common.
    pub product: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub title: Option<String>,
    /// The id of its first picture.
    pub picture: Option<String>,
    pub sku: Option<String>,
    pub global_unique_id: Option<String>,
    pub currency: String,
    pub regular_price: Option<i64>,
    pub sale_price: Option<i64>,
    pub date_on_sale_from: Option<i64>,
    pub date_on_sale_to: Option<i64>,
    pub external_url: Option<String>,
    #[serde(default)]
    pub r#virtual: Option<bool>,
    pub tax_status: Option<String>,
    pub tax_class: Option<String>,
    pub manage_stock: Option<bool>,
    pub stock_status: Option<String>,
    pub backorders: Option<String>,
    pub low_stock_amount: Option<i64>,
    pub sold_individually: Option<bool>,
    pub weight: Option<String>,
    pub length: Option<String>,
    pub width: Option<String>,
    pub height: Option<String>,
    /// The [attributes](Attribute), as JSON.
    pub attributes: Option<String>,
    /// The ids of entries, as JSON.
    pub grouped_products: Option<String>,
    pub published_at: Option<i64>,
}

/// One of the things that a product with variations is sold as.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Variation {
    pub product: String,
    /// The id of its row, which it keeps wherever it's moved.
    pub variation: String,
    pub options: Option<String>,
    pub sku: Option<String>,
    pub global_unique_id: Option<String>,
    pub regular_price: Option<i64>,
    pub sale_price: Option<i64>,
    pub manage_stock: Option<bool>,
    pub sold_out: Option<bool>,
    pub hidden: Option<bool>,
    /// The id of its own picture. It looks like the product otherwise.
    pub picture: Option<String>,
    pub weight: Option<String>,
}

/// An option that somebody has chosen for a variation: the name of the attribute, and which one. `None` is any of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chosen(pub String, pub Option<String>);

impl Variation {
    pub fn chosen(&self) -> Vec<Chosen> {
        let options = self.options.as_deref();
        options
            .and_then(|options| serde_json::from_str(options).ok())
            .unwrap_or_default()
    }

    /// What it costs: of its own, and when it's on sale.
    pub fn cost(&self) -> Cost {
        Cost {
            regular: self.regular_price,
            sale: self.sale_price,
            from: None,
            to: None,
        }
    }
}

/// What something costs, and when.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cost {
    pub regular: Option<i64>,
    pub sale: Option<i64>,
    pub from: Option<i64>,
    pub to: Option<i64>,
}

impl Cost {
    pub fn is_on_sale(&self, now: i64) -> bool {
        let has_begun = self.from.is_none_or(|from| from <= now);
        self.sale.is_some() && has_begun && self.to.is_none_or(|to| now < to)
    }

    pub fn now(&self, now: i64) -> Option<i64> {
        if self.is_on_sale(now) { self.sale } else { self.regular }
    }
}

impl Product {
    pub fn cost(&self) -> Cost {
        Cost {
            regular: self.regular_price,
            sale: self.sale_price,
            from: self.date_on_sale_from,
            to: self.date_on_sale_to,
        }
    }

    pub fn attributes(&self) -> Vec<Attribute> {
        let attributes = self.attributes.as_deref();
        attributes
            .and_then(|all| serde_json::from_str(all).ok())
            .unwrap_or_default()
    }

    pub fn find(group: &str) -> Result<Option<Self>, Error> {
        table("products").filter(col("product").is(group)).first()
    }

    /// The product that this entry is about, in whatever language.
    pub fn of_entry(entry: &str) -> Result<Option<Self>, Error> {
        #[derive(Deserialize)]
        struct Page {
            product: String,
        }
        let page: Option<Page> = table("product_pages").filter(col("entry").is(entry)).first()?;
        page.map_or(Ok(None), |page| Self::find(&page.product))
    }

    /// The entries of the products in a group.
    pub fn grouped(&self) -> Vec<String> {
        let grouped = self.grouped_products.as_deref();
        grouped
            .and_then(|all| serde_json::from_str(all).ok())
            .unwrap_or_default()
    }

    /// Those that can be sold, in the order that somebody has given them.
    pub fn variations(&self) -> Result<Vec<Variation>, Error> {
        let rows = table("variations").filter(col("product").is(self.product.as_str()));
        rows.sort("position").limit(200).get()
    }
}

/// The text of a field. Nothing when it's empty.
pub fn text<'a>(fields: &'a Fields, name: &str) -> Option<&'a str> {
    let text = fields.get(name)?.as_str()?.trim();
    (!text.is_empty()).then_some(text)
}

/// The id of a picture in a field, or in a row of pictures.
pub fn picture(value: Option<&Value>) -> Option<&str> {
    value?.get("picture")?.as_str()
}

pub fn is_on(fields: &Fields, name: &str) -> bool {
    fields.get(name) == Some(&Value::Bool(true))
}

/// The ids in a field that points at other entries.
pub fn ids<'a>(fields: &'a Fields, name: &str) -> Vec<&'a str> {
    match fields.get(name) {
        Some(Value::Array(all)) => all.iter().filter_map(Value::as_str).collect(),
        Some(Value::String(one)) => vec![one],
        _ => Vec::new(),
    }
}

pub fn rows<'a>(fields: &'a Fields, name: &str) -> impl Iterator<Item = &'a Fields> {
    let rows = fields.get(name).and_then(Value::as_array);
    rows.into_iter().flatten().filter_map(Value::as_object)
}

/// A number as people wrote it, such as `0.25`. Nothing is counted with it, so it's kept as a text.
pub fn number(fields: &Fields, name: &str) -> Option<String> {
    fields.get(name)?.as_number().map(ToString::to_string)
}

pub fn kind(fields: &Fields) -> &str {
    match text(fields, "product_type") {
        Some(kind @ ("variable" | "grouped" | "external")) => kind,
        _ => "simple",
    }
}

/// `2026-12-30T08:15:00Z` in milliseconds since 1970.
pub fn moment(text: &str) -> Option<i64> {
    let (date, time) = text.split_once('T')?;
    let mut date = date.splitn(3, '-').map(|part| part.parse::<i64>().ok());
    let (year, month, day) = (date.next()??, date.next()??, date.next()??);
    let mut time = time
        .trim_end_matches('Z')
        .splitn(3, ':')
        .map(|part| part.parse::<i64>().ok());
    let (hour, minute, second) = (time.next()??, time.next()??, time.next().flatten().unwrap_or(0));
    // The days from 1970, with years that begin in March, so that the day that comes and goes is the last one.
    let year = if month <= 2 { year - 1 } else { year };
    let month = (month + 9) % 12;
    let of_year = (153 * month + 2) / 5 + day - 1;
    let era = year.div_euclid(400);
    let year = year.rem_euclid(400);
    let days = era * 146_097 + year * 365 + year / 4 - year / 100 + of_year - 719_468;
    Some((days * 86_400 + hour * 3_600 + minute * 60 + second) * 1_000)
}

/// What a price field says. The error is for the person.
fn price(fields: &Fields, name: &str, currency: &Currency, words: &Words) -> Result<Option<i64>, String> {
    let Some(text) = text(fields, name) else {
        return Ok(None);
    };
    currency.read(text).map(Some).ok_or_else(|| words.no_price(text))
}

fn both_prices(fields: &Fields, currency: &Currency, words: &Words) -> Result<(Option<i64>, Option<i64>), String> {
    let regular = price(fields, "regular_price", currency, words)?;
    let sale = price(fields, "sale_price", currency, words)?;
    match (regular, sale) {
        (Some(regular), Some(sale)) if sale >= regular => Err(words.sale_not_lower.to_owned()),
        (None, Some(_)) => Err(words.sale_without_price.to_owned()),
        both => Ok(both),
    }
}

/// Which options a variation has, from lines such as `Size: Large`.
fn chosen(row: &Fields, attributes: &[Attribute], words: &Words) -> Result<Vec<Chosen>, String> {
    let mut found = BTreeMap::new();
    for line in text(row, "options").unwrap_or_default().lines().map(str::trim) {
        if line.is_empty() {
            continue;
        }
        let same = |one: &str, other: &str| one.trim().to_lowercase() == other.trim().to_lowercase();
        let (name, option) = line.split_once(':').ok_or_else(|| words.no_option(line))?;
        let attribute = attributes.iter().find(|one| one.variation && same(&one.name, name));
        let attribute = attribute.ok_or_else(|| words.no_attribute(name.trim()))?;
        let option = attribute.options.iter().find(|one| same(one, option));
        let option = option.ok_or_else(|| words.no_option(line))?;
        found.insert(attribute.name.clone(), option.clone());
    }
    let all = attributes.iter().filter(|one| one.variation);
    Ok(all
        .map(|one| Chosen(one.name.clone(), found.remove(&one.name)))
        .collect())
}

/// Keep what the shop needs of a product that goes live, or forget it when it's taken off. How many there are isn't in the
/// entry, so nothing here changes that: an undo never brings back what is sold.
pub fn keep(saving: Saving) -> Result<Saved, Error> {
    let words = Words::of(&saving.language);
    let of_it = |name: &str| table(name).filter(col("product").is(saving.group.as_str()));
    let mut changes = Changes::new()
        .delete(of_it("products"))
        .delete(of_it("variations"))
        .delete(of_it("product_pages"))
        .delete(of_it("product_terms"));
    let Some(first) = saving.after.first() else {
        return Ok(changes.into());
    };
    let currency = Currency::now()?;
    let read = match read(&saving.group, first, &currency, words)? {
        Ok(read) => read,
        Err(why) => return Ok(Saved::No(why)),
    };
    let of_all = &first.fields;
    let skus = read.variations.iter().filter_map(|(_, one)| one.sku.as_deref());
    let skus: Vec<&str> = text(of_all, "sku").into_iter().chain(skus).collect();
    if let Some(sku) = taken(&saving.group, &skus)? {
        return Ok(Saved::No(words.sku_taken(sku)));
    }
    let lowest = read.lowest;
    changes = changes.insert("products", |row| {
        let row = row
            .set("product", saving.group.as_str())
            .set("type", kind(of_all))
            .set("title", first.title.chars().take(255).collect::<String>())
            .set("picture", picture(of_all.get("main_picture")))
            .set("currency", currency.0.as_str())
            .set("regular_price", read.prices.0)
            .set("sale_price", read.prices.1)
            .set("lowest_price", lowest)
            .set("published_at", first.published_at)
            .set("virtual", is_on(of_all, "virtual"))
            .set("manage_stock", is_on(of_all, "manage_stock"))
            .set("sold_individually", is_on(of_all, "sold_individually"))
            .set(
                "low_stock_amount",
                of_all.get("low_stock_amount").and_then(Value::as_i64),
            )
            .set("tax_status", text(of_all, "tax_status").unwrap_or("taxable"))
            .set("tax_class", text(of_all, "tax_class").unwrap_or("standard"))
            .set("stock_status", text(of_all, "stock_status").unwrap_or("instock"))
            .set("backorders", text(of_all, "backorders").unwrap_or("no"))
            .set(
                "grouped_products",
                serde_json::to_string(&ids(of_all, "grouped_products")).unwrap_or_default(),
            )
            .set(
                "attributes",
                serde_json::to_string(&read.attributes).unwrap_or_default(),
            );
        let row = ["date_on_sale_from", "date_on_sale_to"]
            .into_iter()
            .fold(row, |row, name| row.set(name, text(of_all, name).and_then(moment)));
        let row = ["sku", "global_unique_id", "external_url"]
            .into_iter()
            .fold(row, |row, name| row.set(name, text(of_all, name)));
        let sizes = ["weight", "length", "width", "height"].into_iter();
        sizes.fold(row, |row, name| row.set(name, number(of_all, name)))
    });
    for (position, (fields, one)) in read.variations.iter().enumerate() {
        changes = changes.insert("variations", |row| {
            row.set("product", saving.group.as_str())
                .set("variation", one.variation.as_str())
                .set("position", position)
                .set("options", one.options.as_deref())
                .set("sku", one.sku.as_deref())
                .set("global_unique_id", text(fields, "global_unique_id"))
                .set("regular_price", one.regular_price)
                .set("sale_price", one.sale_price)
                .set("manage_stock", one.manage_stock)
                .set("sold_out", one.sold_out)
                .set("hidden", one.hidden)
                .set("picture", one.picture.as_deref())
                .set("weight", one.weight.as_deref())
        });
    }
    for live in &saving.after {
        changes = changes.insert("product_pages", |row| {
            row.set("entry", live.id.as_str())
                .set("product", saving.group.as_str())
                .set("language", live.language.as_str())
                .set("title", live.title.chars().take(255).collect::<String>())
                .set("button_text", text(&live.fields, "button_text"))
        });
    }
    let terms: BTreeSet<&str> = ["categories", "tags", "brands"]
        .into_iter()
        .flat_map(|name| ids(of_all, name))
        .collect();
    for term in terms {
        changes = changes.insert("product_terms", |row| {
            row.set("product", saving.group.as_str()).set("term", term)
        });
    }
    Ok(changes.into())
}

/// A product as somebody has written it, when all of it makes sense.
struct Read<'a> {
    prices: (Option<i64>, Option<i64>),
    /// What it costs at the least, to sort by.
    lowest: Option<i64>,
    attributes: Vec<Attribute>,
    variations: Vec<(&'a Fields, Variation)>,
}

fn read<'a>(
    group: &str,
    live: &'a Live,
    currency: &Currency,
    words: &Words,
) -> Result<Result<Read<'a>, String>, Error> {
    let fields = &live.fields;
    let attributes = match attributes::of_product(fields, words)? {
        Ok(attributes) => attributes,
        Err(why) => return Ok(Err(why)),
    };
    let mut read = Read {
        prices: (None, None),
        lowest: None,
        attributes,
        variations: Vec::new(),
    };
    let done = (|| {
        let kind = kind(fields);
        if matches!(kind, "simple" | "external") {
            read.prices = both_prices(fields, currency, words)?;
            read.lowest = read.prices.0;
            let when = |name| text(fields, name).and_then(moment);
            if let (Some(from), Some(to)) = (when("date_on_sale_from"), when("date_on_sale_to"))
                && from >= to
            {
                return Err(words.sale_ends_first.to_owned());
            }
        }
        if kind == "external" {
            let address = text(fields, "external_url").unwrap_or_default();
            if !address.starts_with("https://") || address.contains(char::is_whitespace) {
                return Err(words.no_address.to_owned());
            }
        }
        if kind != "variable" {
            return Ok(());
        }
        if !read.attributes.iter().any(|one| one.variation) {
            return Err(words.nothing_varies.to_owned());
        }
        let mut seen: Vec<Vec<Chosen>> = Vec::new();
        for row in rows(fields, "variations") {
            let options = chosen(row, &read.attributes, words)?;
            if seen.contains(&options) {
                return Err(words.twice(&name_of(&options, words)));
            }
            let in_it = |why: String| format!("{}: {why}", name_of(&options, words));
            let prices = both_prices(row, currency, words).map_err(in_it)?;
            let variation = Variation {
                product: group.to_owned(),
                variation: text(row, "_id").unwrap_or_default().to_owned(),
                options: serde_json::to_string(&options).ok(),
                sku: text(row, "sku").map(str::to_owned),
                global_unique_id: None,
                regular_price: prices.0,
                sale_price: prices.1,
                manage_stock: Some(is_on(row, "manage_stock")),
                sold_out: Some(is_on(row, "sold_out")),
                hidden: Some(is_on(row, "hidden")),
                picture: picture(row.get("picture")).map(str::to_owned),
                weight: number(row, "weight"),
            };
            seen.push(options);
            read.variations.push((row, variation));
        }
        let shown = read.variations.iter().filter(|(_, one)| one.hidden != Some(true));
        read.lowest = shown.filter_map(|(_, one)| one.regular_price).min();
        Ok(())
    })();
    Ok(done.map(|()| read))
}

/// What people call a variation, such as `Large, Red`.
pub fn name_of(options: &[Chosen], words: &Words) -> String {
    let all = options.iter().map(|Chosen(name, option)| match option {
        Some(option) => option.clone(),
        None => words.any(name),
    });
    all.collect::<Vec<_>>().join(", ")
}

/// An SKU that something else has already, or that is there twice.
fn taken<'a>(group: &str, skus: &[&'a str]) -> Result<Option<&'a str>, Error> {
    if let Some((_, twice)) = skus
        .iter()
        .enumerate()
        .find(|(place, sku)| skus[..*place].contains(sku))
    {
        return Ok(Some(twice));
    }
    #[derive(Deserialize)]
    struct Has {
        sku: String,
    }
    for name in ["products", "variations"] {
        let others = table(name).filter(col("sku").is_in(skus.to_vec()));
        let other: Option<Has> = others.filter(col("product").is_not(group)).first()?;
        if let Some(other) = other {
            return Ok(skus.iter().find(|sku| **sku == other.sku).copied());
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moment_is_read() {
        assert_eq!(moment("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(moment("2026-12-30T08:15:30Z"), Some(1_798_618_530_000));
        assert_eq!(moment("2024-02-29T23:59Z"), Some(1_709_251_140_000));
        assert_eq!(moment("soon"), None);
    }

    #[test]
    fn a_sale_has_a_beginning_and_an_end() {
        let cost = Cost {
            regular: Some(200),
            sale: Some(150),
            from: Some(10),
            to: Some(20),
        };
        assert_eq!(
            [9, 10, 19, 20].map(|now| cost.now(now)),
            [Some(200), Some(150), Some(150), Some(200)]
        );
        assert_eq!(Cost { sale: None, ..cost }.now(15), Some(200));
    }
}
