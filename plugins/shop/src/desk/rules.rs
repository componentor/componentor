//! The pages where an administrator decides on coupons, shipping, taxes and payment. What is written goes through
//! [`crate::deciding`], as it does from the API.

use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::pages::{
    Asked, Button, Cell, Done, Field, Form, Is, Kind, Outcome, Page, Part, Row, Table,
};
use componentor_plugin_sdk::settings::Settings;
use componentor_plugin_sdk::tables::{col, table};

use super::{Query, ROWS, asked, deleted, field, gone, link, outcome, page, paged, query, switch, typed};
use crate::clock::{DAY, day};
use crate::coupons::Coupon;
use crate::deciding::{self, METHODS, TYPES, ways_to_pay};
use crate::letters::rate;
use crate::money::Currency;
use crate::orders::percent;
use crate::paying::INVOICE;
use crate::places::{COUNTRIES, name_of};
use crate::rules::{CLASSES, Rate, Way, Zone};
use crate::words::Words;

/// Somebody makes something new.
const NEW: &str = "new";

fn columns(all: &[&str]) -> Vec<String> {
    all.iter().map(|&name| name.to_owned()).collect()
}

fn delete(row: &str, words: &Words, action: &str) -> Button {
    Button {
        text: words.pick("Delete", "Slett").to_owned(),
        action: action.to_owned(),
        row: Some(row.to_owned()),
        confirm: Some(
            words
                .pick("Delete it? It can’t be undone.", "Slette? Det kan ikke angres.")
                .to_owned(),
        ),
    }
}

fn choice(key: &str, label: &str, value: &str, choices: Vec<(String, String)>) -> Field {
    Field {
        value: Some(value.to_owned()),
        choices,
        required: true,
        ..field(key, label, Kind::Choice)
    }
}

fn filled(field: Field, value: Option<String>, help: &str) -> Field {
    Field {
        value,
        help: (!help.is_empty()).then(|| help.to_owned()),
        ..field
    }
}

fn required(field: Field) -> Field {
    Field {
        required: true,
        ..field
    }
}

fn saved(words: &Words) -> &'static str {
    words.pick("It’s saved.", "Det er lagret.")
}

fn find<T: serde::de::DeserializeOwned>(name: &str, id: &str) -> Result<Option<T>, Error> {
    if id.is_empty() || id == NEW {
        return Ok(None);
    }
    table(name).filter(col("id").is_id(id)).first()
}

// Coupons.

fn name_of_type(kind: &str, words: &Words) -> String {
    match kind {
        "percent" => words.pick("Percent off", "Prosent avslag"),
        "fixed_cart" => words.pick("An amount off the cart", "Et beløp av handlekurven"),
        _ => words.pick("An amount off each thing", "Et beløp av hver vare"),
    }
    .to_owned()
}

pub fn coupons(of: Asked) -> Result<Page, Error> {
    let words = Words::of(&of.language);
    let currency = Currency::of(&Settings::read()?);
    if let Some(row) = asked(&of, "row") {
        let coupon = find::<Coupon>("coupons", row)?;
        if row == NEW || coupon.is_some() {
            return Ok(coupon_form(coupon, &currency, words));
        }
    }
    let at = page(&of);
    let rows = table("coupons");
    let number = rows.count()?;
    let all: Vec<Coupon> = rows.sort_down("id").skip(at * ROWS).limit(ROWS).get()?;
    let now = componentor_plugin_sdk::now()?;
    let rows = all.into_iter().map(|one| {
        let off = if one.discount_type == "percent" {
            rate(one.amount, &of.language)
        } else {
            currency.written(one.amount, &of.language)
        };
        let is_over = one.date_expires.is_some_and(|end| end <= now)
            || one.usage_limit.is_some_and(|most| one.usage_count >= most);
        let state = if is_over {
            words.pick("Over", "Ferdig brukt")
        } else {
            words.pick("Can be used", "Kan brukes")
        };
        let used = one.usage_limit.map_or_else(
            || one.usage_count.to_string(),
            |most| format!("{} / {most}", one.usage_count),
        );
        Row {
            cells: vec![
                Cell::Text(one.code),
                Cell::Text(format!(
                    "{off}, {}",
                    name_of_type(&one.discount_type, words).to_lowercase()
                )),
                Cell::Text(used),
                Cell::State {
                    state: state.to_owned(),
                    is: if is_over { Is::Off } else { Is::Done },
                },
            ],
            opens: Some(one.id),
            ..Row::default()
        }
    });
    let table = Table {
        name: words.pick("Coupons", "Kuponger").to_owned(),
        columns: columns(&[
            words.pick("Code", "Kode"),
            words.pick("Off", "Avslag"),
            words.pick("Used", "Brukt"),
            words.pick("State", "Tilstand"),
        ]),
        rows: rows.collect(),
        empty: words
            .pick("There are no coupons yet.", "Det er ingen kuponger ennå.")
            .to_owned(),
        ..Table::default()
    };
    Ok(Page::new()
        .with(link(words.pick("New coupon", "Ny kupong"), &[("row", NEW)]))
        .with(Part::Table(paged(table, at, number, words))))
}

fn coupon_form(coupon: Option<Coupon>, currency: &Currency, words: &Words) -> Page {
    let is_new = coupon.is_none();
    let one = coupon.unwrap_or_default();
    let plain = |amount: Option<i64>| amount.map(|amount| words.typed(&currency.plain(amount)));
    let amount = if one.discount_type == "percent" {
        words.typed(percent(one.amount).trim_end_matches('%'))
    } else {
        words.typed(&currency.plain(one.amount))
    };
    let kind = if is_new { "percent" } else { &one.discount_type };
    let types = TYPES
        .iter()
        .map(|name| ((*name).to_owned(), name_of_type(name, words)))
        .collect();
    let fields = vec![
        required(filled(
            field("code", words.pick("Code", "Kode"), Kind::Text),
            Some(one.code.clone()),
            words.pick(
                "What the customer types, such as summer.",
                "Det kunden skriver, for eksempel sommer.",
            ),
        )),
        choice("discount_type", words.pick("Kind", "Type"), kind, types),
        required(filled(
            field("amount", words.pick("How much", "Hvor mye"), Kind::Text),
            (!is_new).then_some(amount),
            words.pick(
                "Such as 10 for ten percent, or 50 for an amount.",
                "For eksempel 10 for ti prosent, eller 50 for et beløp.",
            ),
        )),
        filled(
            field("date_expires", words.pick("Last day", "Siste dag"), Kind::Date),
            one.date_expires.map(|end| day(end - DAY)),
            "",
        ),
        filled(
            field(
                "minimum_amount",
                words.pick("Only for orders from", "Bare for ordrer fra"),
                Kind::Text,
            ),
            plain(one.minimum_amount),
            "",
        ),
        filled(
            field(
                "maximum_amount",
                words.pick("Only for orders up to", "Bare for ordrer opp til"),
                Kind::Text,
            ),
            plain(one.maximum_amount),
            "",
        ),
        filled(
            field(
                "usage_limit",
                words.pick("How many times it can be used", "Hvor mange ganger den kan brukes"),
                Kind::Number,
            ),
            one.usage_limit.map(|most| most.to_string()),
            words.pick("Empty is as often as people like.", "Tomt er så ofte folk vil."),
        ),
        switch(
            "individual_use",
            words.pick("Not together with other coupons", "Ikke sammen med andre kuponger"),
            one.individual_use == Some(true),
        ),
        switch(
            "exclude_sale_items",
            words.pick("Not for things on sale", "Ikke for varer på tilbud"),
            one.exclude_sale_items == Some(true),
        ),
        switch(
            "free_shipping",
            words.pick("Also opens free shipping", "Åpner også for gratis frakt"),
            one.free_shipping == Some(true),
        ),
        filled(
            field(
                "description",
                words.pick("A note for the shop", "Et notat for butikken"),
                Kind::Text,
            ),
            one.description.clone(),
            "",
        ),
    ];
    let mut page = Page {
        title: Some(if is_new {
            words.pick("New coupon", "Ny kupong").to_owned()
        } else {
            one.code.clone()
        }),
        ..Page::new()
    };
    page = page
        .with(link(words.pick("All coupons", "Alle kuponger"), &[]))
        .with(Part::Form(Form {
            action: "save".to_owned(),
            button: words.pick("Save", "Lagre").to_owned(),
            row: (!is_new).then(|| one.id.clone()),
            fields,
        }));
    if is_new {
        page
    } else {
        page.with(Part::Buttons(vec![delete(&one.id, words, "delete")]))
    }
}

pub fn save_coupon(done: Done) -> Result<Outcome, Error> {
    let words = Words::of(&done.language);
    let id = done.row.as_deref().unwrap_or(NEW);
    let before = find::<Coupon>("coupons", id)?;
    if before.is_none() && id != NEW {
        return Ok(gone(words));
    }
    let written = deciding::coupon(before.as_ref(), &typed(&done), &done.language)?;
    Ok(outcome(written, saved(words), |_| Some(Query::new())))
}

pub fn delete_coupon(done: Done) -> Result<Outcome, Error> {
    let is_gone = deciding::delete("coupons", done.row.as_deref().unwrap_or_default())?;
    Ok(deleted(is_gone, Words::of(&done.language)))
}

// Shipping.

fn name_of_method(method: &str, words: &Words) -> String {
    match method {
        "free_shipping" => words.pick("Free", "Gratis"),
        "local_pickup" => words.pick("Fetch it yourself", "Hent selv"),
        _ => words.pick("A fixed price", "En fast pris"),
    }
    .to_owned()
}

fn countries_of(zone: &Zone, language: &str) -> String {
    let all: Vec<_> = zone.countries().map(|code| name_of(code, language)).collect();
    if all.is_empty() {
        Words::of(language)
            .pick("All other countries", "Alle andre land")
            .to_owned()
    } else {
        all.join(", ")
    }
}

/// `row` is a zone, or a zone and one of its ways with a point between them.
pub fn shipping(of: Asked) -> Result<Page, Error> {
    let words = Words::of(&of.language);
    let currency = Currency::of(&Settings::read()?);
    let zones = Zone::all()?;
    let ways = Way::all()?;
    let row = asked(&of, "row").unwrap_or_default();
    let (id, way) = row.split_once('.').map_or((row, None), |(zone, way)| (zone, Some(way)));
    let zone = zones.iter().find(|one| one.id == id);
    if let (Some(zone), Some(way)) = (zone, way) {
        return Ok(way_form(zone, ways.iter().find(|one| one.id == way), &currency, words));
    }
    if zone.is_some() || id == NEW {
        let own = ways.iter().filter(|way| zone.is_some_and(|zone| zone.id == way.zone));
        return Ok(zone_page(zone, own, &currency, &of.language));
    }
    let rows = zones.iter().map(|zone| {
        let own = ways
            .iter()
            .filter(|way| way.zone == zone.id)
            .map(|way| way.title.as_str());
        Row {
            cells: vec![
                Cell::Text(zone.name.clone()),
                Cell::Text(countries_of(zone, &of.language)),
                Cell::Text(own.collect::<Vec<_>>().join(", ")),
            ],
            opens: Some(zone.id.clone()),
            ..Row::default()
        }
    });
    let text = words.pick(
        "A zone is one or more countries that you send to in the same ways. Nobody can order things to a country without one.",
        "En sone er ett eller flere land som du sender til på de samme måtene. Ingen kan bestille varer til et land uten.",
    );
    Ok(Page::new()
        .with(Part::Text(text.to_owned()))
        .with(link(words.pick("New zone", "Ny sone"), &[("row", NEW)]))
        .with(Part::Table(Table {
            name: words.pick("Zones", "Soner").to_owned(),
            columns: columns(&[
                words.pick("Zone", "Sone"),
                words.pick("Countries", "Land"),
                words.pick("Ways of sending", "Fraktmåter"),
            ]),
            rows: rows.collect(),
            empty: words
                .pick("There are no zones yet.", "Det er ingen soner ennå.")
                .to_owned(),
            ..Table::default()
        })))
}

fn zone_page<'a>(
    zone: Option<&Zone>,
    ways: impl Iterator<Item = &'a Way>,
    currency: &Currency,
    language: &str,
) -> Page {
    let words = Words::of(language);
    let new = words.pick("New zone", "Ny sone");
    let mut page = Page {
        title: Some(zone.map_or_else(|| new.to_owned(), |zone| zone.name.clone())),
        ..Page::new()
    };
    let countries = zone.map(|zone| {
        let all: Vec<_> = zone.countries().map(|code| name_of(code, language)).collect();
        all.join("\n")
    });
    page = page.with(link(words.pick("All zones", "Alle soner"), &[]));
    if let Some(zone) = zone {
        let rows = ways.map(|way| Row {
            cells: vec![
                Cell::Text(way.title.clone()),
                Cell::Text(name_of_method(&way.method, words)),
                Cell::Text(match way.minimum {
                    Some(least) => format!("{} {}", words.pick("From", "Fra"), currency.written(least, language)),
                    None => currency.written(way.cost, language),
                }),
            ],
            opens: Some(format!("{}.{}", zone.id, way.id)),
            ..Row::default()
        });
        page = page
            .with(Part::Table(Table {
                name: words.pick("Ways of sending", "Fraktmåter").to_owned(),
                columns: columns(&[
                    words.pick("Name", "Navn"),
                    words.pick("Kind", "Type"),
                    words.pick("Price", "Pris"),
                ]),
                rows: rows.collect(),
                empty: words
                    .pick("There is no way of sending yet.", "Det er ingen fraktmåte ennå.")
                    .to_owned(),
                ..Table::default()
            }))
            .with(link(
                words.pick("New way of sending", "Ny fraktmåte"),
                &[("row", &format!("{}.{NEW}", zone.id))],
            ));
    }
    page = page.with(Part::Form(Form {
        action: "save_zone".to_owned(),
        button: words.pick("Save the zone", "Lagre sonen").to_owned(),
        row: zone.map(|zone| zone.id.clone()),
        fields: vec![
            required(filled(
                field("name", words.pick("Name", "Navn"), Kind::Text),
                zone.map(|zone| zone.name.clone()),
                words.pick("Only the shop sees it.", "Bare butikken ser det."),
            )),
            filled(
                field("countries", words.pick("Countries", "Land"), Kind::LongText),
                countries,
                words.pick(
                    "One on each line, such as Norway. Empty is all countries that no other zone has.",
                    "Ett på hver linje, for eksempel Norge. Tomt er alle land som ingen annen sone har.",
                ),
            ),
        ],
    }));
    match zone {
        Some(zone) => page.with(Part::Buttons(vec![delete(&zone.id, words, "delete_zone")])),
        None => page,
    }
}

fn way_form(zone: &Zone, way: Option<&Way>, currency: &Currency, words: &Words) -> Page {
    let methods = METHODS
        .iter()
        .map(|name| ((*name).to_owned(), name_of_method(name, words)))
        .collect();
    let row = format!("{}.{}", zone.id, way.map_or(NEW, |way| &way.id));
    let page = Page {
        title: Some(way.map_or_else(
            || words.pick("New way of sending", "Ny fraktmåte").to_owned(),
            |way| way.title.clone(),
        )),
        ..Page::new()
    };
    let page = page.with(link(&zone.name, &[("row", &zone.id)])).with(Part::Form(Form {
        action: "save_method".to_owned(),
        button: words.pick("Save", "Lagre").to_owned(),
        row: Some(row.clone()),
        fields: vec![
            required(filled(
                field("title", words.pick("Name", "Navn"), Kind::Text),
                way.map(|way| way.title.clone()),
                words.pick(
                    "The customer sees it, such as By post.",
                    "Kunden ser det, for eksempel I posten.",
                ),
            )),
            choice(
                "method",
                words.pick("Kind", "Type"),
                way.map_or("flat_rate", |way| &way.method),
                methods,
            ),
            filled(
                field("cost", words.pick("Price", "Pris"), Kind::Text),
                way.map(|way| words.typed(&currency.plain(way.cost))),
                words.pick("Free shipping needs none.", "Gratis frakt trenger ingen."),
            ),
            filled(
                field("minimum", words.pick("Free from", "Gratis fra"), Kind::Text),
                way.and_then(|way| way.minimum)
                    .map(|least| words.typed(&currency.plain(least))),
                words.pick(
                    "Only for free shipping: what the things must come to.",
                    "Bare for gratis frakt: det varene må komme på.",
                ),
            ),
        ],
    }));
    if way.is_some() {
        page.with(Part::Buttons(vec![delete(&row, words, "delete_method")]))
    } else {
        page
    }
}

pub fn save_zone(done: Done) -> Result<Outcome, Error> {
    let words = Words::of(&done.language);
    let id = done.row.as_deref().unwrap_or(NEW);
    let before = find::<Zone>("shipping_zones", id)?;
    if before.is_none() && id != NEW {
        return Ok(gone(words));
    }
    let written = deciding::zone(before.as_ref(), &typed(&done), &done.language)?;
    // A new one has nothing in it yet, so that is what comes next.
    Ok(outcome(written, saved(words), |id| Some(query(&[("row", &id)]))))
}

pub fn delete_zone(done: Done) -> Result<Outcome, Error> {
    let is_gone = deciding::delete_zone(done.row.as_deref().unwrap_or_default())?;
    Ok(deleted(is_gone, Words::of(&done.language)))
}

pub fn save_method(done: Done) -> Result<Outcome, Error> {
    let words = Words::of(&done.language);
    let row = done.row.clone().unwrap_or_default();
    let (zone, way) = row.split_once('.').unwrap_or((&row, NEW));
    let before = find::<Way>("shipping_methods", way)?.filter(|one| one.zone == zone);
    if find::<Zone>("shipping_zones", zone)?.is_none() || (before.is_none() && way != NEW) {
        return Ok(gone(words));
    }
    let written = deciding::way(zone, before.as_ref(), &typed(&done), &done.language)?;
    Ok(outcome(written, saved(words), |_| Some(query(&[("row", zone)]))))
}

pub fn delete_method(done: Done) -> Result<Outcome, Error> {
    let row = done.row.unwrap_or_default();
    let (zone, way) = row.split_once('.').unwrap_or((&row, ""));
    let mut outcome = deleted(deciding::delete("shipping_methods", way)?, Words::of(&done.language));
    outcome.goes_to = Some(query(&[("row", zone)]));
    Ok(outcome)
}

// Taxes.

pub fn name_of_class(class: &str, language: &str) -> String {
    let words = Words::of(language);
    match class {
        "standard" => words.pick("Standard", "Vanlig"),
        "reduced-rate" => words.pick("Food", "Mat"),
        "low-rate" => words.pick("Low", "Lav"),
        _ => words.pick("Zero", "Null"),
    }
    .to_owned()
}

pub fn taxes(of: Asked) -> Result<Page, Error> {
    let words = Words::of(&of.language);
    if let Some(row) = asked(&of, "row") {
        let rate = find::<Rate>("tax_rates", row)?;
        if row == NEW || rate.is_some() {
            return Ok(tax_form(rate.as_ref(), &of.language));
        }
    }
    let settings = Settings::read()?;
    let state = if settings.is_on("charges_tax") {
        words.pick(
            "The shop charges VAT, by the country that things are sent to. A country without a rate here has none.",
            "Butikken tar merverdiavgift, etter landet varene sendes til. Et land uten sats her har ingen.",
        )
    } else {
        words.pick(
            "The shop doesn’t charge VAT. Turn it on in the settings of the plugin when the business is registered for it.",
            "Butikken tar ikke merverdiavgift. Slå det på i innstillingene til utvidelsen når virksomheten er registrert for det.",
        )
    };
    let help = words.pick(
        "The usual rates are filled in for the countries that you send to. Check them with somebody who knows, above all when you sell to other countries.",
        "De vanlige satsene fylles inn for landene du sender til. Sjekk dem med noen som kan det, særlig når du selger til andre land.",
    );
    let at = page(&of);
    let rates = table("tax_rates");
    let number = rates.count()?;
    let all: Vec<Rate> = rates
        .sort("country")
        .sort_down("rate")
        .skip(at * ROWS)
        .limit(ROWS)
        .get()?;
    let rows = all.into_iter().map(|one| Row {
        cells: vec![
            Cell::Text(name_of(&one.country, &of.language)),
            Cell::Text(name_of_class(&one.class, &of.language)),
            Cell::Text(rate(one.rate, &of.language)),
        ],
        opens: Some(one.id),
        ..Row::default()
    });
    let table = Table {
        name: words.pick("Rates", "Satser").to_owned(),
        columns: columns(&[
            words.pick("Country", "Land"),
            words.pick("Kind", "Type"),
            words.pick("Rate", "Sats"),
        ]),
        rows: rows.collect(),
        empty: words
            .pick("There are no rates yet.", "Det er ingen satser ennå.")
            .to_owned(),
        ..Table::default()
    };
    Ok(Page::new()
        .with(Part::Text(state.to_owned()))
        .with(Part::Text(help.to_owned()))
        .with(Part::Buttons(vec![Button {
            text: words
                .pick("Fill in the usual rates", "Fyll inn de vanlige satsene")
                .to_owned(),
            action: "usual".to_owned(),
            ..Button::default()
        }]))
        .with(link(words.pick("New rate", "Ny sats"), &[("row", NEW)]))
        .with(Part::Table(paged(table, at, number, words))))
}

fn tax_form(one: Option<&Rate>, language: &str) -> Page {
    let words = Words::of(language);
    let mut countries: Vec<_> = COUNTRIES
        .iter()
        .map(|one| (one.code.to_owned(), one.name(language).to_owned()))
        .collect();
    countries.sort_unstable_by(|one, other| one.1.cmp(&other.1));
    let classes = CLASSES
        .iter()
        .map(|class| ((*class).to_owned(), name_of_class(class, language)))
        .collect();
    let page = Page {
        title: Some(one.map_or_else(
            || words.pick("New rate", "Ny sats").to_owned(),
            |one| name_of(&one.country, language),
        )),
        ..Page::new()
    };
    let page = page
        .with(link(words.pick("All rates", "Alle satser"), &[]))
        .with(Part::Form(Form {
            action: "save".to_owned(),
            button: words.pick("Save", "Lagre").to_owned(),
            row: one.map(|one| one.id.clone()),
            fields: vec![
                choice(
                    "country",
                    words.pick("Country", "Land"),
                    one.map_or("NO", |one| &one.country),
                    countries,
                ),
                choice(
                    "class",
                    words.pick("Kind", "Type"),
                    one.map_or("standard", |one| &one.class),
                    classes,
                ),
                required(filled(
                    field("rate", words.pick("Percent", "Prosent"), Kind::Text),
                    one.map(|one| words.typed(percent(one.rate).trim_end_matches('%'))),
                    "",
                )),
            ],
        }));
    match one {
        Some(one) => page.with(Part::Buttons(vec![delete(&one.id, words, "delete")])),
        None => page,
    }
}

pub fn usual_taxes(done: Done) -> Result<Outcome, Error> {
    let words = Words::of(&done.language);
    let new = deciding::usual_taxes()?;
    Ok(Outcome::said(if new == 0 {
        words
            .pick("They are all there already.", "Alle er der allerede.")
            .to_owned()
    } else {
        format!(
            "{new} {}",
            words.pick("rates are filled in. Check them.", "satser er fylt inn. Sjekk dem.")
        )
    }))
}

pub fn save_tax(done: Done) -> Result<Outcome, Error> {
    let words = Words::of(&done.language);
    let id = done.row.as_deref().unwrap_or(NEW);
    let before = find::<Rate>("tax_rates", id)?;
    if before.is_none() && id != NEW {
        return Ok(gone(words));
    }
    let written = deciding::tax(before.as_ref(), &typed(&done), &done.language)?;
    Ok(outcome(written, saved(words), |_| Some(Query::new())))
}

pub fn delete_tax(done: Done) -> Result<Outcome, Error> {
    let is_gone = deciding::delete("tax_rates", done.row.as_deref().unwrap_or_default())?;
    Ok(deleted(is_gone, Words::of(&done.language)))
}

// Ways to pay.

pub fn payments(of: Asked) -> Result<Page, Error> {
    let words = Words::of(&of.language);
    let all = ways_to_pay(&of.language)?;
    let begin = if all.iter().any(|(one, _)| one.enabled) {
        words.pick(
            "Visitors can buy with the ways to pay that are on.",
            "Besøkende kan handle med betalingsmåtene som er på.",
        )
    } else {
        words.pick(
            "Nobody can buy anything yet. Turn on a way to pay when everything else is ready.",
            "Ingen kan kjøpe noe ennå. Slå på en betalingsmåte når alt annet er klart.",
        )
    };
    let more = words.pick(
        "Ways to pay with a card are plugins of their own. They are here when they’re turned on.",
        "Betaling med kort er egne utvidelser. De er her når de er slått på.",
    );
    let mut page = Page::new()
        .with(Part::Text(begin.to_owned()))
        .with(Part::Text(more.to_owned()));
    for (one, provider) in all {
        let is_invoice = one.gateway == INVOICE;
        let is_ready = provider.as_ref().is_none_or(|provider| provider.is_ready);
        page = page.with(Part::Heading(if one.enabled {
            format!("{}: {}", one.title, words.pick("on", "på"))
        } else {
            format!("{}: {}", one.title, words.pick("off", "av"))
        }));
        if provider.as_ref().is_some_and(|provider| provider.is_test) {
            let text = words.pick(
                "This is only for trying. No real money is moved.",
                "Dette er bare for å prøve. Ingen ekte penger flyttes.",
            );
            page = page.with(Part::Text(text.to_owned()));
        }
        if !is_ready {
            let text = words.pick(
                "Fill in the settings of its plugin first.",
                "Fyll inn innstillingene til utvidelsen først.",
            );
            page = page.with(Part::Text(text.to_owned()));
        }
        let help = if is_invoice {
            words.pick(
                "The customer sees it before and after ordering, such as your account number.",
                "Kunden ser det før og etter bestillingen, for eksempel kontonummeret ditt.",
            )
        } else {
            ""
        };
        let mut fields = vec![
            required(filled(
                field("title", words.pick("Name", "Navn"), Kind::Text),
                Some(one.title.clone()),
                "",
            )),
            filled(
                field("description", words.pick("Text", "Tekst"), Kind::LongText),
                one.description.clone(),
                help,
            ),
        ];
        if is_invoice {
            fields.push(filled(
                field("days", words.pick("Days to pay", "Dager til å betale"), Kind::Number),
                one.days.map(|days| days.to_string()),
                "",
            ));
        }
        let (text, to) = if one.enabled {
            (words.pick("Turn it off", "Slå den av"), "off")
        } else {
            (words.pick("Turn it on", "Slå den på"), "on")
        };
        page = page.with(Part::Form(Form {
            action: "save".to_owned(),
            button: words.pick("Save", "Lagre").to_owned(),
            row: Some(one.gateway.clone()),
            fields,
        }));
        if one.enabled || is_ready {
            page = page.with(Part::Buttons(vec![Button {
                text: format!("{text}: {}", one.title),
                action: "turn".to_owned(),
                row: Some(format!("{}:{to}", one.gateway)),
                ..Button::default()
            }]));
        }
    }
    Ok(page)
}

pub fn save_payment(done: Done) -> Result<Outcome, Error> {
    let words = Words::of(&done.language);
    let name = done.row.as_deref().unwrap_or_default();
    let all = ways_to_pay(&done.language)?;
    let Some((before, _)) = all.iter().find(|(one, _)| one.gateway == name) else {
        return Ok(gone(words));
    };
    let sent = |name: &str| done.values.get(name).filter(|_| name != "enabled").cloned();
    let written = deciding::payment(before, &sent, &done.language)?;
    Ok(outcome(written, saved(words), |()| None))
}

pub fn turn_payment(done: Done) -> Result<Outcome, Error> {
    let words = Words::of(&done.language);
    let row = done.row.as_deref().unwrap_or_default();
    let (name, to) = row.split_once(':').unwrap_or((row, "off"));
    let all = ways_to_pay(&done.language)?;
    let Some((before, provider)) = all.iter().find(|(one, _)| one.gateway == name) else {
        return Ok(gone(words));
    };
    let is_on = to == "on";
    if is_on && provider.as_ref().is_some_and(|one| !one.is_ready) {
        let text = words.pick(
            "Fill in the settings of its plugin first.",
            "Fyll inn innstillingene til utvidelsen først.",
        );
        return Ok(Outcome::problem(text));
    }
    let sent = |name: &str| (name == "enabled").then(|| if is_on { "yes" } else { "no" }.to_owned());
    let written = deciding::payment(before, &sent, &done.language)?;
    let says = if is_on {
        words.pick(
            "It’s on. Visitors can pay with it.",
            "Den er på. Besøkende kan betale med den.",
        )
    } else {
        words.pick("It’s off.", "Den er av.")
    };
    Ok(outcome(written, says, |()| None))
}

/// The day that a coupon can be used the last time, for programs.
pub fn last_day(coupon: &Coupon) -> Option<String> {
    coupon.date_expires.map(|end| day(end - DAY))
}

/// Something to do before anybody can buy.
pub struct Step {
    pub what: &'static str,
    /// Where in the menu.
    pub at: &'static str,
    pub is_done: bool,
}

pub fn steps(products: i64, language: &str) -> Result<Vec<Step>, Error> {
    let words = Words::of(language);
    let settings = Settings::read()?;
    let step = |(what, at), is_done| Step { what, at, is_done };
    let pick = |english: (&'static str, &'static str), norwegian: (&'static str, &'static str)| {
        (words.pick(english.0, norwegian.0), words.pick(english.1, norwegian.1))
    };
    Ok(vec![
        step(
            pick(
                ("Write a product and publish it", "Products"),
                ("Skriv et produkt og publiser det", "Produkter"),
            ),
            products > 0,
        ),
        step(
            pick(
                ("Choose where emails about orders go", "Plugins, Shop, Settings"),
                ("Velg hvor e-post om ordrer skal", "Utvidelser, Butikk, Innstillinger"),
            ),
            super::orders::has_address(&settings),
        ),
        step(
            pick(
                ("Say where you send to, and the price", "Shipping"),
                ("Si hvor du sender til, og prisen", "Frakt"),
            ),
            table("shipping_methods").count()? > 0,
        ),
        step(
            pick(
                ("Turn on a way to pay", "Payments"),
                ("Slå på en betalingsmåte", "Betaling"),
            ),
            crate::paying::Gateway::is_any_on()?,
        ),
        step(
            pick(
                ("Choose your pages about terms and returns", "Plugins, Shop, Settings"),
                (
                    "Velg sidene dine om vilkår og retur",
                    "Utvidelser, Butikk, Innstillinger",
                ),
            ),
            crate::pages::Rules::read(language)?.are_there(),
        ),
    ])
}
