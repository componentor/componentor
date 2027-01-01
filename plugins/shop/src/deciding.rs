//! What an administrator decides: the coupons, the taxes, the shipping and the ways to pay. The dashboard and the API both write it
//! here, so both have the same rules.

use std::collections::BTreeMap;

use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::settings::Settings;
use componentor_plugin_sdk::tables::{Changes, Made, Set, col, table};

use crate::cart::line;
use crate::clock::{DAY, day};
use crate::coupons::{Coupon, code};
use crate::money::Currency;
use crate::paying::{Gateway, INVOICE, Provider};
use crate::places::Country;
use crate::product::moment;
use crate::rules::{CLASSES, Rate, Way, Zone, sells_to};
use crate::words::Words;

/// What is wrong with which field.
pub type Wrong = BTreeMap<String, String>;
/// What was sent, by the names of the fields. `None` is what isn't mentioned, and stays as it is.
pub type Sent<'a> = &'a dyn Fn(&str) -> Option<String>;

/// Reads the fields, and keeps what is wrong with them.
struct Reading<'a> {
    sent: Sent<'a>,
    words: &'static Words,
    wrong: Wrong,
}

impl<'a> Reading<'a> {
    fn new(sent: Sent<'a>, language: &str) -> Self {
        Self {
            sent,
            words: Words::of(language),
            wrong: Wrong::new(),
        }
    }

    fn no(&mut self, name: &str, why: impl Into<String>) {
        self.wrong.insert(name.to_owned(), why.into());
    }

    fn text(&self, name: &str, before: &str) -> String {
        (self.sent)(name).map_or_else(|| before.to_owned(), |text| line(&text, 200))
    }

    fn needed(&mut self, name: &str, before: &str) -> String {
        let text = self.text(name, before);
        if text.is_empty() {
            let why = self.words.pick("This must be filled in.", "Dette må fylles ut.");
            self.no(name, why);
        }
        text
    }

    /// An empty one is none.
    fn read<T>(&mut self, name: &str, before: Option<T>, how: impl Fn(&str) -> Option<T>, why: &str) -> Option<T> {
        let Some(text) = (self.sent)(name) else {
            return before;
        };
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        let found = how(text);
        if found.is_none() {
            self.no(name, why);
        }
        found
    }

    fn money(&mut self, name: &str, before: Option<i64>, currency: &Currency) -> Option<i64> {
        let why = self.words.no_price((self.sent)(name).unwrap_or_default().trim());
        self.read(name, before, |text| currency.read(text), &why)
    }

    fn number(&mut self, name: &str, before: Option<i64>, from: i64, to: i64) -> Option<i64> {
        let why = self.words.no_number;
        let how = |text: &str| text.parse().ok().filter(|number| (from..=to).contains(number));
        self.read(name, before, how, why)
    }

    fn percent(&mut self, name: &str, before: Option<i64>) -> Option<i64> {
        let why = self.words.pick(
            "Write a percentage from 0 to 100, such as 25.",
            "Skriv en prosent fra 0 til 100, for eksempel 25.",
        );
        self.read(name, before, percent, why)
    }

    fn is_on(&self, name: &str, before: Option<bool>) -> bool {
        (self.sent)(name).map_or(before == Some(true), |text| matches!(text.as_str(), "yes" | "true"))
    }

    fn one_of(&mut self, name: &str, before: &str, all: &[&str]) -> String {
        let text = self.text(name, before);
        if !all.contains(&text.as_str()) {
            let why = self.words.pick("Choose one of these.", "Velg en av disse.");
            self.no(name, why);
        }
        text
    }

    fn done(self) -> Result<(), Wrong> {
        if self.wrong.is_empty() { Ok(()) } else { Err(self.wrong) }
    }
}

/// `25`, `8,1` or `12.5%` in thousandths of a percent.
fn percent(text: &str) -> Option<i64> {
    let text = text.trim_end_matches('%').trim_end();
    let (whole, part) = text.split_once([',', '.']).unwrap_or((text, "0"));
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    if !is_number(whole) || !is_number(part) || whole.len() > 3 || part.len() > 3 {
        return None;
    }
    let all = whole.parse::<i64>().ok()? * 1_000 + format!("{part:0<3}").parse::<i64>().ok()?;
    (all <= 100_000).then_some(all)
}

/// A day, as the last moment that something counts on it.
fn end_of(text: &str) -> Option<i64> {
    let at = moment(&format!("{}T00:00:00Z", text.get(..10)?))?;
    (day(at) == text.get(..10)?).then_some(at + DAY)
}

fn row(name: &str, id: &str) -> componentor_plugin_sdk::tables::Rows {
    table(name).filter(col("id").is_id(id))
}

/// Write a new row, or the one with this id. Gives its id, or `None` when something of it is taken.
fn write(name: &str, id: Option<&str>, set: impl Fn(Set) -> Set) -> Result<Option<String>, Error> {
    let changes = match id {
        Some(id) => Changes::new().update(row(name, id), set).must_change(1),
        None => Changes::new().insert(name, set),
    };
    Ok(match (changes.make()?, id) {
        (Made::All(_), Some(id)) => Some(id.to_owned()),
        (Made::All(ids), None) => ids.into_iter().next(),
        _ => None,
    })
}

pub fn delete(name: &str, id: &str) -> Result<bool, Error> {
    Ok(Changes::new().delete(row(name, id)).must_change(1).make()?.is_all())
}

pub const TYPES: [&str; 3] = ["percent", "fixed_cart", "fixed_product"];

/// Write a coupon.
pub fn coupon(before: Option<&Coupon>, sent: Sent<'_>, language: &str) -> Result<Result<String, Wrong>, Error> {
    let is_new = before.is_none();
    let mut had = before.cloned().unwrap_or_default();
    if is_new {
        "percent".clone_into(&mut had.discount_type);
    }
    let currency = Currency::of(&Settings::read()?);
    let mut reading = Reading::new(sent, language);
    let name = code(&reading.needed("code", &had.code));
    let kind = reading.one_of("discount_type", &had.discount_type, &TYPES);
    // What was an amount of money can't become a percentage by itself.
    let amount = (kind == had.discount_type && !is_new).then_some(had.amount);
    let amount = if kind == "percent" {
        reading.percent("amount", amount)
    } else {
        reading.money("amount", amount, &currency)
    };
    if amount.is_none() && !reading.wrong.contains_key("amount") {
        let why = reading.words.pick("This must be filled in.", "Dette må fylles ut.");
        reading.no("amount", why);
    }
    let words = reading.words;
    let expires = reading.read(
        "date_expires",
        had.date_expires,
        end_of,
        words.pick("Choose a day.", "Velg en dag."),
    );
    let least = reading.money("minimum_amount", had.minimum_amount, &currency);
    let most = reading.money("maximum_amount", had.maximum_amount, &currency);
    let limit = reading.number("usage_limit", had.usage_limit, 1, 1_000_000_000);
    let description = reading.text("description", had.description.as_deref().unwrap_or_default());
    let [alone, not_sale, free] = [
        ("individual_use", had.individual_use),
        ("exclude_sale_items", had.exclude_sale_items),
        ("free_shipping", had.free_shipping),
    ]
    .map(|(name, before)| reading.is_on(name, before));
    if let Err(wrong) = reading.done() {
        return Ok(Err(wrong));
    }
    let id = write("coupons", before.map(|one| one.id.as_str()), |row| {
        let row = row
            .set("code", name.as_str())
            .set("discount_type", kind.as_str())
            .set("amount", amount);
        let row = row.set(
            "description",
            Some(description.as_str()).filter(|text| !text.is_empty()),
        );
        let row = row
            .set("date_expires", expires)
            .set("minimum_amount", least)
            .set("maximum_amount", most);
        let row = row
            .set("usage_limit", limit)
            .set("individual_use", alone)
            .set("exclude_sale_items", not_sale);
        let row = row.set("free_shipping", free);
        if is_new { row.set("usage_count", 0) } else { row }
    })?;
    Ok(id.ok_or_else(|| {
        let why = words.pick("Another coupon has this code.", "En annen kupong har denne koden.");
        Wrong::from([("code".to_owned(), why.to_owned())])
    }))
}

/// Write the rate of tax of a country.
pub fn tax(before: Option<&Rate>, sent: Sent<'_>, language: &str) -> Result<Result<String, Wrong>, Error> {
    let mut reading = Reading::new(sent, language);
    let words = reading.words;
    let country = reading.text("country", before.map_or("", |one| &one.country));
    let country = Country::read(&country);
    if country.is_none() {
        reading.no("country", words.pick("Choose a country.", "Velg et land."));
    }
    let class = reading.one_of("class", before.map_or("standard", |one| &one.class), &CLASSES);
    let rate = reading.percent("rate", before.map(|one| one.rate));
    if rate.is_none() && !reading.wrong.contains_key("rate") {
        reading.no("rate", words.pick("This must be filled in.", "Dette må fylles ut."));
    }
    if let Err(wrong) = reading.done() {
        return Ok(Err(wrong));
    }
    let id = write("tax_rates", before.map(|one| one.id.as_str()), |row| {
        row.set("country", country.map(|one| one.code))
            .set("class", class.as_str())
            .set("rate", rate)
    })?;
    Ok(id.ok_or_else(|| {
        let why = words.pick(
            "The country has a rate of this kind already.",
            "Landet har alt en sats av denne typen.",
        );
        Wrong::from([("class".to_owned(), why.to_owned())])
    }))
}

/// The usual rates of the countries that the shop sends to, where it has none yet. Gives how many are new.
pub fn usual_taxes() -> Result<usize, Error> {
    let settings = Settings::read()?;
    let home = settings.get("country").unwrap_or("NO");
    let mut countries = sells_to(true)?;
    if !countries.contains(&home) {
        countries.extend(Country::find(home).map(|one| one.code));
    }
    let has: Vec<Rate> = table("tax_rates").limit(200).get()?;
    let mut all: Vec<(&str, &str, i64)> = Vec::new();
    for country in countries.into_iter().filter_map(Country::find) {
        // Food, and what people travel and sleep in, have rates of their own at home.
        let own: &[(&str, i64)] = match country.code {
            "NO" => &[("reduced-rate", 15_000), ("low-rate", 12_000), ("zero-rate", 0)],
            _ => &[],
        };
        let standard = [("standard", country.usual_tax)];
        all.extend(
            standard
                .iter()
                .chain(own)
                .map(|(class, rate)| (country.code, *class, *rate)),
        );
    }
    all.retain(|(country, class, _)| !has.iter().any(|one| one.country == *country && one.class == *class));
    all.truncate(200);
    let changes = all.iter().fold(Changes::new(), |changes, (country, class, rate)| {
        changes.insert("tax_rates", |row| {
            row.set("country", *country).set("class", *class).set("rate", *rate)
        })
    });
    if !all.is_empty() && !changes.make()?.is_all() {
        return Err(Error::new("somebody else wrote rates at the same moment"));
    }
    Ok(all.len())
}

/// Write some countries that are sent to in the same ways.
pub fn zone(before: Option<&Zone>, sent: Sent<'_>, language: &str) -> Result<Result<String, Wrong>, Error> {
    let mut reading = Reading::new(sent, language);
    let words = reading.words;
    let name = reading.needed("name", before.map_or("", |one| &one.name));
    let mut codes = Vec::new();
    match sent("countries") {
        None => codes.extend(
            before
                .into_iter()
                .flat_map(Zone::countries)
                .filter_map(Country::find)
                .map(|one| one.code),
        ),
        Some(text) => {
            for part in text
                .split(['\n', ',', ';'])
                .map(str::trim)
                .filter(|part| !part.is_empty())
            {
                match Country::read(part) {
                    Some(country) if !codes.contains(&country.code) => codes.push(country.code),
                    Some(_) => {}
                    None => {
                        let begin = words.pick("The shop doesn’t know the country", "Butikken kjenner ikke landet");
                        reading.no("countries", format!("{begin} “{}”.", line(part, 60)));
                    }
                }
            }
        }
    }
    let zones = Zone::all()?;
    let others = || {
        zones
            .iter()
            .filter(|one| before.is_none_or(|before| before.id != one.id))
    };
    let taken = codes
        .iter()
        .find(|code| others().any(|zone| zone.countries().any(|one| one == **code)));
    if let Some(country) = taken.and_then(|code| Country::find(code)) {
        let end = words.pick("is in another zone.", "er i en annen sone.");
        reading.no("countries", format!("{} {end}", country.name(language)));
    }
    if codes.is_empty() && others().any(|zone| zone.countries().next().is_none()) {
        let why = words.pick(
            "Another zone is for all other countries already.",
            "En annen sone er alt for alle andre land.",
        );
        reading.no("countries", why);
    }
    if let Err(wrong) = reading.done() {
        return Ok(Err(wrong));
    }
    let position = zones.iter().map(|one| one.position).max().unwrap_or(0) + 1;
    let position = before.map_or(position, |one| one.position);
    let id = write("shipping_zones", before.map(|one| one.id.as_str()), |row| {
        row.set("name", name.as_str())
            .set("countries", codes.join(" "))
            .set("position", position)
    })?;
    id.map(Ok).ok_or_else(|| Error::new("the zone isn't there any more"))
}

/// Take a zone away, with its ways of sending.
pub fn delete_zone(id: &str) -> Result<bool, Error> {
    let changes = Changes::new().delete(row("shipping_zones", id)).must_change(1);
    let changes = changes.delete(table("shipping_methods").filter(col("zone").is(id)));
    Ok(changes.make()?.is_all())
}

pub const METHODS: [&str; 3] = ["flat_rate", "free_shipping", "local_pickup"];

/// Write a way of sending.
pub fn way(zone: &str, before: Option<&Way>, sent: Sent<'_>, language: &str) -> Result<Result<String, Wrong>, Error> {
    let currency = Currency::of(&Settings::read()?);
    let mut reading = Reading::new(sent, language);
    let method = reading.one_of("method", before.map_or("flat_rate", |one| &one.method), &METHODS);
    let title = reading.needed("title", before.map_or("", |one| &one.title));
    let cost = reading
        .money("cost", before.map(|one| one.cost), &currency)
        .unwrap_or(0);
    let least = reading.money("minimum", before.and_then(|one| one.minimum), &currency);
    if let Err(wrong) = reading.done() {
        return Ok(Err(wrong));
    }
    let is_free = method == "free_shipping";
    let all = Way::all()?;
    let position = before.map_or_else(
        || all.iter().map(|one| one.position).max().unwrap_or(0) + 1,
        |one| one.position,
    );
    let id = write("shipping_methods", before.map(|one| one.id.as_str()), |row| {
        let row = row
            .set("zone", zone)
            .set("method", method.as_str())
            .set("title", title.as_str());
        let row = row.set("cost", if is_free { 0 } else { cost });
        row.set("minimum", least.filter(|_| is_free)).set("position", position)
    })?;
    id.map(Ok)
        .ok_or_else(|| Error::new("the way of sending isn't there any more"))
}

/// Every way to pay that there can be, set up or not, each with what its plugin says. The invoice is the shop's own.
pub fn ways_to_pay(language: &str) -> Result<Vec<(Gateway, Option<Provider>)>, Error> {
    let words = Words::of(language);
    let (known, providers) = (Gateway::all()?, Provider::all()?);
    let invoice = Gateway {
        gateway: INVOICE.to_owned(),
        title: words.pick("Pay on invoice", "Betal på faktura").to_owned(),
        days: Some(14),
        ..Gateway::default()
    };
    let new = |name: &str, usual: Gateway| known.iter().find(|one| one.gateway == name).cloned().unwrap_or(usual);
    let mut all = vec![(new(INVOICE, invoice), None)];
    for provider in providers {
        let usual = Gateway {
            gateway: provider.plugin.clone(),
            title: provider.title(language),
            ..Gateway::default()
        };
        all.push((new(&provider.plugin, usual), Some(provider)));
    }
    Ok(all)
}

/// Write a way to pay.
pub fn payment(before: &Gateway, sent: Sent<'_>, language: &str) -> Result<Result<(), Wrong>, Error> {
    let mut reading = Reading::new(sent, language);
    let title = reading.needed("title", &before.title);
    let text = sent("description").map(|text| text.trim().chars().take(1_000).collect());
    let text: String = text.or_else(|| before.description.clone()).unwrap_or_default();
    let days = reading.number("days", before.days, 0, 365);
    let enabled = reading.is_on("enabled", Some(before.enabled));
    if let Err(wrong) = reading.done() {
        return Ok(Err(wrong));
    }
    let name = before.gateway.as_str();
    let set = |row: Set| {
        let row = row
            .set("enabled", enabled)
            .set("title", title.as_str())
            .set("days", days);
        row.set("description", Some(text.as_str()).filter(|text| !text.is_empty()))
    };
    let known = table("gateways").filter(col("gateway").is(name));
    let changes = if known.count()? > 0 {
        Changes::new().update(known, set).must_change(1)
    } else {
        let position = i64::from(name != INVOICE);
        Changes::new().insert("gateways", |row| {
            set(row.set("gateway", name).set("position", position))
        })
    };
    if changes.make()?.is_all() {
        Ok(Ok(()))
    } else {
        Err(Error::new("somebody else changed it at the same moment"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentages_and_days_are_read() {
        for (text, rate) in [
            ("25", 25_000),
            ("8,1", 8_100),
            ("12.5%", 12_500),
            ("0", 0),
            ("100", 100_000),
        ] {
            assert_eq!(percent(text), Some(rate), "{text}");
        }
        for text in ["", "-1", "100.1", "a", "1.2345", "1."] {
            assert_eq!(percent(text), None, "{text}");
        }
        assert_eq!(end_of("1970-01-01"), Some(DAY));
        assert_eq!(
            (end_of("2026-02-30"), end_of("tomorrow"), end_of("æøå")),
            (None, None, None)
        );
    }
}
