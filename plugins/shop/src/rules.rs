//! What the shop has decided for each country: the rates of tax, and the ways of sending things with what they cost.

use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::settings::Settings;
use componentor_plugin_sdk::tables::{col, table};
use serde::Deserialize;

use crate::places::COUNTRIES;
use crate::product::Product;

/// The names of the rates that a product can have, as the API writes them.
pub const CLASSES: [&str; 4] = ["standard", "reduced-rate", "low-rate", "zero-rate"];

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Rate {
    pub id: String,
    pub country: String,
    pub class: String,
    /// In thousandths of a percent.
    pub rate: i64,
    pub name: Option<String>,
}

/// The rates of the country where something is sent.
#[derive(Debug, Clone, Default)]
pub struct Rates(Vec<Rate>);

impl Rates {
    pub fn of(settings: &Settings, country: &str) -> Result<Self, Error> {
        if !settings.is_on("charges_tax") {
            return Ok(Self::default());
        }
        table("tax_rates")
            .filter(col("country").is(country))
            .limit(20)
            .get()
            .map(Self)
    }

    fn class(&self, class: &str) -> i64 {
        self.0.iter().find(|one| one.class == class).map_or(0, |one| one.rate)
    }

    pub fn of_product(&self, product: &Product) -> i64 {
        match product.tax_status.as_deref() {
            Some("none" | "shipping") => 0,
            _ => self.class(product.tax_class.as_deref().unwrap_or("standard")),
        }
    }

    /// What is sent has the rate of what most of the cart is, by what it costs: that is what the shipping belongs to.
    pub fn of_shipping<'a>(&self, all: impl Iterator<Item = (&'a Product, i64)>) -> i64 {
        let mut by: Vec<(i64, i64)> = Vec::new();
        for (product, amount) in all.filter(|(product, _)| product.tax_status.as_deref() != Some("none")) {
            let rate = self.class(product.tax_class.as_deref().unwrap_or("standard"));
            match by.iter_mut().find(|(one, _)| *one == rate) {
                Some((_, sum)) => *sum = sum.saturating_add(amount),
                None => by.push((rate, amount)),
            }
        }
        by.into_iter()
            .max_by_key(|(rate, amount)| (*amount, *rate))
            .map_or(0, |(rate, _)| rate)
    }
}

/// Some countries that things are sent to in the same ways.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Zone {
    pub id: String,
    pub name: String,
    /// Their codes with spaces between them. Without any, it's all that no other zone has.
    pub countries: Option<String>,
    pub position: i64,
}

impl Zone {
    pub fn all() -> Result<Vec<Self>, Error> {
        table("shipping_zones").sort("position").limit(100).get()
    }

    pub fn countries(&self) -> impl Iterator<Item = &str> {
        self.countries.as_deref().unwrap_or_default().split_whitespace()
    }

    fn is_the_rest(&self) -> bool {
        self.countries().next().is_none()
    }

    fn of<'a>(zones: &'a [Self], country: &str) -> Option<&'a Self> {
        let own = zones.iter().find(|zone| zone.countries().any(|one| one == country));
        own.or_else(|| zones.iter().find(|zone| zone.is_the_rest()))
    }
}

/// A way of sending things.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Way {
    pub id: String,
    pub zone: String,
    /// `flat_rate`, `free_shipping` or `local_pickup`.
    pub method: String,
    pub title: String,
    pub cost: i64,
    /// Of free shipping: the cart must come to so much.
    pub minimum: Option<i64>,
    pub position: i64,
}

impl Way {
    pub fn all() -> Result<Vec<Self>, Error> {
        table("shipping_methods").sort("position").limit(200).get()
    }

    /// Those for a country and a cart that comes to this much, in the order of the shop. A coupon can open the free one.
    pub fn of(country: &str, amount: i64, is_free: bool) -> Result<Vec<Self>, Error> {
        let zones = Zone::all()?;
        let Some(zone) = Zone::of(&zones, country) else {
            return Ok(Vec::new());
        };
        let all = table("shipping_methods").filter(col("zone").is(zone.id.as_str()));
        let mut all: Vec<Self> = all.sort("position").limit(50).get()?;
        all.retain(|way| way.method != "free_shipping" || is_free || way.minimum.is_none_or(|least| amount >= least));
        Ok(all)
    }
}

/// The countries that somebody can order from: those that things are sent to. All that the shop knows, when nothing has to be sent.
pub fn sells_to(needs_shipping: bool) -> Result<Vec<&'static str>, Error> {
    let every = COUNTRIES.iter().map(|one| one.code);
    if !needs_shipping {
        return Ok(every.collect());
    }
    let zones = Zone::all()?;
    Ok(every.filter(|code| Zone::of(&zones, code).is_some()).collect())
}
