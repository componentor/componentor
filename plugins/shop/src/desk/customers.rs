//! Those who have ordered something.

use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::pages::{Asked, Cell, Fact, Page, Part, Row, Table};
use componentor_plugin_sdk::tables::{By, Rows, col, table};
use serde::Deserialize;
use serde_json::{Value, json};

use super::orders::state;
use super::{ROWS, asked, link, page, paged, search};
use crate::clock::iso;
use crate::money::Currency;
use crate::places::name_of;
use crate::register::Wanted;
use crate::words::Words;

#[derive(Debug, Clone, Deserialize)]
pub struct Customer {
    pub customer: String,
    pub email: String,
    first_name: Option<String>,
    last_name: Option<String>,
    phone: Option<String>,
    city: Option<String>,
    country: Option<String>,
    date_created: i64,
    last_order: Option<i64>,
}

/// How much somebody has bought.
#[derive(Debug, Clone, Copy, Default)]
pub struct Bought {
    orders: u64,
    /// What they have paid and not got back.
    spent: i64,
}

impl Customer {
    pub fn name(&self) -> String {
        let all = [self.first_name.as_deref(), self.last_name.as_deref()];
        all.into_iter().flatten().collect::<Vec<_>>().join(" ")
    }

    pub fn find(customer: &str) -> Result<Option<Self>, Error> {
        table("customers").filter(col("customer").is(customer)).first()
    }

    /// As programs read it.
    pub fn written(&self, bought: Bought, currency: &Currency) -> Value {
        json!({
            "id": self.customer, "email": self.email, "first_name": self.first_name.as_deref().unwrap_or_default(),
            "last_name": self.last_name.as_deref().unwrap_or_default(), "phone": self.phone.as_deref().unwrap_or_default(),
            "city": self.city.as_deref().unwrap_or_default(), "country": self.country.as_deref().unwrap_or_default(),
            "date_created": iso(self.date_created), "date_last_order": self.last_order.map(iso),
            "orders_count": bought.orders, "total_spent": currency.plain(bought.spent),
        })
    }
}

/// Those that somebody looks for: a whole email address, or the beginning of a name.
pub fn found(search: Option<&str>) -> Rows {
    let rows = table("customers");
    match search.map(str::trim).filter(|text| !text.is_empty()) {
        Some(text) if text.contains('@') => rows.filter(col("email").is(text.to_lowercase())),
        Some(text) => rows.filter(col("last_name").begins_with(text)),
        None => rows,
    }
}

/// One page of them, who ordered last comes first.
pub fn some(rows: Rows, skip: u32, most: u32) -> Result<Vec<Customer>, Error> {
    rows.sort_down("last_order").skip(skip).limit(most).get()
}

/// How much each of these has bought.
pub fn bought(all: &[Customer]) -> Result<Vec<Bought>, Error> {
    if all.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<&str> = all.iter().map(|one| one.customer.as_str()).collect();
    let of = table("orders")
        .filter(col("type").is("order"))
        .filter(col("customer").is_in(ids));
    let of = of.limit(200);
    let orders = of.groups(By::same("customer"), &[])?;
    let paid = of
        .filter(col("date_paid").is_empty(false))
        .groups(By::same("customer"), &["total", "refunded"])?;
    Ok(all
        .iter()
        .map(|one| Bought {
            orders: orders
                .iter()
                .find(|group| group.by == one.customer.as_str())
                .map_or(0, |group| group.count),
            spent: paid
                .iter()
                .find(|group| group.by == one.customer.as_str())
                .map_or(0, |group| group.sums[0] - group.sums[1]),
        })
        .collect())
}

pub fn show(of: Asked) -> Result<Page, Error> {
    let words = Words::of(&of.language);
    let currency = Currency::now()?;
    if let Some(customer) = asked(&of, "row").map(Customer::find).transpose()?.flatten() {
        return one(&customer, &currency, &of.language);
    }
    let (rows, at) = (found(asked(&of, "search")), page(&of));
    let number = rows.count()?;
    let all = some(rows, at * ROWS, ROWS)?;
    let bought = bought(&all)?;
    let rows = all.iter().zip(bought).map(|(one, bought)| {
        let name = one.name();
        Row {
            cells: vec![
                Cell::Text(if name.is_empty() { one.email.clone() } else { name }),
                Cell::Text(one.email.clone()),
                Cell::Text(bought.orders.to_string()),
                Cell::Text(currency.written(bought.spent, &of.language)),
                one.last_order
                    .map_or_else(|| Cell::Text(String::new()), |time| Cell::Time { time }),
            ],
            opens: Some(one.customer.clone()),
            ..Row::default()
        }
    });
    let label = words.pick("Email or last name", "E-post eller etternavn");
    let table = Table {
        name: words.pick("Customers", "Kunder").to_owned(),
        columns: [
            words.pick("Name", "Navn"),
            words.pick("Email", "E-post"),
            words.pick("Orders", "Ordrer"),
            words.pick("Paid", "Betalt"),
            words.pick("Last order", "Siste ordre"),
        ]
        .map(str::to_owned)
        .to_vec(),
        rows: rows.collect(),
        empty: words
            .pick("There are no customers here.", "Det er ingen kunder her.")
            .to_owned(),
        filter: Some(search(&of, label, words, &[])),
        ..Table::default()
    };
    Ok(Page::new().with(Part::Table(paged(table, at, number, words))))
}

fn one(customer: &Customer, currency: &Currency, language: &str) -> Result<Page, Error> {
    let words = Words::of(language);
    let bought = bought(std::slice::from_ref(customer))?.pop().unwrap_or_default();
    let fact = |label: &str, text: String| Fact {
        label: label.to_owned(),
        text,
    };
    let mut facts = vec![fact(words.pick("Email", "E-post"), customer.email.clone())];
    if let Some(phone) = &customer.phone {
        facts.push(fact(words.pick("Phone", "Telefon"), phone.clone()));
    }
    let country = customer.country.as_deref().map(|code| name_of(code, language));
    let place: Vec<String> = customer.city.clone().into_iter().chain(country).collect();
    facts.push(fact(words.pick("Place", "Sted"), place.join(", ")));
    facts.push(fact(
        words.pick("Paid in all", "Betalt til sammen"),
        currency.written(bought.spent, language),
    ));
    let wanted = Wanted {
        customer: Some(customer.customer.clone()),
        ..Wanted::default()
    };
    let (orders, _) = wanted.find(0, 100)?;
    let rows = orders.iter().map(|order| Row {
        cells: vec![
            Cell::Text(order.number.unwrap_or_default().to_string()),
            Cell::Time {
                time: order.date_created,
            },
            state(order, language),
            Cell::Text(order.written(order.total, language)),
        ],
        ..Row::default()
    });
    let name = customer.name();
    let page = Page {
        title: Some(if name.is_empty() { customer.email.clone() } else { name }),
        ..Page::new()
    };
    Ok(page
        .with(link(words.pick("All customers", "Alle kunder"), &[]))
        .with(Part::Facts(facts))
        .with(Part::Table(Table {
            name: words.pick("Orders", "Ordrer").to_owned(),
            columns: [
                words.pick("Order", "Ordre"),
                words.pick("Date", "Dato"),
                words.pick("State", "Tilstand"),
                words.pick("Total", "Totalt"),
            ]
            .map(str::to_owned)
            .to_vec(),
            rows: rows.collect(),
            empty: words.pick("There are no orders.", "Det er ingen ordrer.").to_owned(),
            ..Table::default()
        })))
}
