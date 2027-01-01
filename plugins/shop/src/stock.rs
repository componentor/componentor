//! How many there are. It's only in the table, never in an entry: a sale takes from it, and an undo of a text must not give it
//! back.

use std::collections::BTreeMap;

use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::entries::{Written, of};
use componentor_plugin_sdk::settings::Settings;
use componentor_plugin_sdk::tables::{Changes, Made, Set, col, table};
use serde::Deserialize;

use crate::product::{Product, Variation};

#[derive(Debug, Clone, Deserialize)]
struct Row {
    item: String,
    quantity: i64,
}

/// The name of a variation in the table. A product has its own.
pub fn item(product: &str, variation: &str) -> String {
    format!("{product}:{variation}")
}

/// How many there are of a product and of each of its variations, by [`item`]. What isn't there is nothing.
#[derive(Debug, Clone, Default)]
pub struct Stock(BTreeMap<String, i64>);

/// Whether something can be sold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    In,
    /// There are none, and it can be ordered.
    Backorder,
    Out,
}

impl Status {
    /// As the API writes it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::In => "instock",
            Self::Backorder => "onbackorder",
            Self::Out => "outofstock",
        }
    }
}

/// How it is with one thing that is sold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct State {
    pub status: Status,
    /// When it's counted.
    pub left: Option<i64>,
    pub is_low: bool,
}

impl Stock {
    pub fn of(product: &str) -> Result<Self, Error> {
        let rows: Vec<Row> = table("stock").filter(col("product").is(product)).limit(200).get()?;
        Ok(Self(rows.into_iter().map(|row| (row.item, row.quantity)).collect()))
    }

    /// Of some things, whatever products they are.
    pub fn of_items<'a>(items: impl Iterator<Item = &'a str>) -> Result<Self, Error> {
        let items: std::collections::BTreeSet<&str> = items.collect();
        let items: Vec<&str> = items.into_iter().take(200).collect();
        if items.is_empty() {
            return Ok(Self::default());
        }
        let rows: Vec<Row> = table("stock").filter(col("item").is_in(items)).limit(200).get()?;
        Ok(Self(rows.into_iter().map(|row| (row.item, row.quantity)).collect()))
    }

    pub fn quantity(&self, item: &str) -> i64 {
        self.0.get(item).copied().unwrap_or(0)
    }

    /// Of the product itself, or of one of its variations: that has a stock of its own, or shares the one of the product.
    pub fn state(&self, product: &Product, variation: Option<&Variation>, usually_low: i64) -> State {
        if variation.is_some_and(|one| one.sold_out == Some(true)) {
            return State {
                status: Status::Out,
                left: None,
                is_low: false,
            };
        }
        let own = variation.filter(|one| one.manage_stock == Some(true));
        let left = match own {
            Some(own) => Some(self.quantity(&item(&product.product, &own.variation))),
            None if product.manage_stock == Some(true) => Some(self.quantity(&product.product)),
            None => None,
        };
        let Some(left) = left else {
            let status = match product.stock_status.as_deref() {
                Some("outofstock") => Status::Out,
                Some("onbackorder") => Status::Backorder,
                _ => Status::In,
            };
            return State {
                status,
                left: None,
                is_low: false,
            };
        };
        let status = match product.backorders.as_deref() {
            _ if left > 0 => Status::In,
            // Nobody has to know that they wait.
            Some("yes") => Status::In,
            Some("notify") => Status::Backorder,
            _ => Status::Out,
        };
        State {
            status,
            left: Some(left),
            is_low: left > 0 && left <= product.low_stock_amount.unwrap_or(usually_low),
        }
    }
}

/// The number that counts as few, when a product doesn't say it.
pub fn usually_low(settings: &Settings) -> i64 {
    settings.number("low_stock").unwrap_or(2)
}

/// Somebody who may say how many there are of a product. Only this writes it for people, programs and AI tools, so nobody gets
/// past the question whether they may.
///
/// The number counts at once, and for all languages of the product. So it takes what publishing each of those takes that visitors
/// see. What nobody sees yet can be counted by whoever may write it.
pub struct Counter {
    product: String,
}

impl Counter {
    /// `None` when whoever uses the shop now may not.
    pub fn of(written: &Written) -> Result<Option<Self>, Error> {
        #[derive(Deserialize)]
        struct Page {
            entry: String,
        }
        let pages = table("product_pages").filter(col("product").is(written.group.as_str()));
        let pages: Vec<Page> = pages.limit(200).get()?;
        let mut may = written.may("edit");
        for page in pages {
            may = may
                && if page.entry == written.id {
                    written.may("publish")
                } else {
                    of(&written.ty).get(&page.entry)?.may("publish")
                };
        }
        Ok(may.then(|| Self {
            product: written.group.clone(),
        }))
    }

    /// Write how many there are.
    pub fn write(&self, all: &[(String, i64)]) -> Result<(), Error> {
        change(&self.product, all, |row, quantity| row.set("quantity", quantity))
    }

    /// Of the product itself.
    pub fn write_all(&self, quantity: i64) -> Result<(), Error> {
        self.write(&[(self.product.clone(), quantity)])
    }

    /// Add to how many there are, or take away with a number below 0. Whatever is sold meanwhile counts too.
    pub fn add(&self, all: &[(String, i64)]) -> Result<(), Error> {
        change(&self.product, all, |row, more| row.add("quantity", more))
    }
}

/// Write how many there are, as the tests begin.
#[cfg(test)]
pub fn write(product: &str, all: &[(String, i64)]) -> Result<(), Error> {
    change(product, all, |row, quantity| row.set("quantity", quantity))
}

fn change(product: &str, all: &[(String, i64)], how: impl Fn(Set, i64) -> Set) -> Result<(), Error> {
    // Somebody can have written the first number of one of them just now. Then that one is there when we look again, so each time
    // there's one less to make.
    for _ in 0..=all.len() {
        let kept = Stock::of(product)?;
        let changes = all.iter().fold(Changes::new(), |changes, (item, quantity)| {
            if kept.0.contains_key(item) {
                let row = table("stock").filter(col("item").is(item.as_str()));
                return changes.update(row, |row| how(row, *quantity)).must_change(1);
            }
            changes.insert("stock", |row| {
                row.set("item", item.as_str())
                    .set("product", product)
                    .set("quantity", *quantity)
            })
        });
        if all.is_empty() || matches!(changes.make()?, Made::All(_)) {
            return Ok(());
        }
    }
    Err(Error::new(
        "the stock couldn't be written, because it changed at the same time",
    ))
}
