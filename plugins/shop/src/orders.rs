//! Orders: how one is made out of a cart, how it goes from one state to the next, and how money goes back.
//!
//! **Nothing is sold twice.** `stock` says how many are free. An order takes its things from there in the same step as it's made, and
//! only if there are enough, so two people can't both get the last one. Whoever is paying keeps them that long. When an order is
//! cancelled or fails, they go back in the same step, and `holds_stock` says that they have, so they can't go back twice.
//!
//! **Every change of an order says what the order was before it,** and nothing happens when it's something else by now. Then it's read
//! again. So whoever is late, or tells something twice, does no harm.

use componentor_plugin_sdk::settings::Settings;
use componentor_plugin_sdk::tables::{Changes, Made, Set, col, table};
use componentor_plugin_sdk::{Error, now, random, site};
use serde::Deserialize;

use crate::basket::Basket;
use crate::cart::{Address, Cart, Said, Typed};
use crate::coupons::given_back;
use crate::letters::{self, Letter};
use crate::money::Currency;
use crate::paying::{self, Back, Gateway, INVOICE, News, No, Payment, Stands, State};
use crate::sums::tax_of_refund;
use crate::words::Words;

/// Somebody else can take the same number, or change the same order, at the same moment.
const TRIES: usize = 20;
const MINUTE: i64 = 60_000;

pub const PENDING: &str = "pending";
pub const PROCESSING: &str = "processing";
pub const ON_HOLD: &str = "on-hold";
pub const COMPLETED: &str = "completed";
pub const CANCELLED: &str = "cancelled";
pub const REFUNDED: &str = "refunded";
pub const FAILED: &str = "failed";
/// In the order that people see them.
pub const STATES: [&str; 7] = [PENDING, PROCESSING, ON_HOLD, COMPLETED, CANCELLED, REFUNDED, FAILED];

/// Whether an order in this state has its things.
fn holds(status: &str) -> bool {
    !matches!(status, CANCELLED | FAILED)
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Order {
    /// What programs and the shop's own tables call it.
    pub order: String,
    /// Whoever has it can see the order. Only the customer gets it.
    pub key: String,
    /// What people call it. A refund has none.
    pub number: Option<i64>,
    pub parent: Option<String>,
    #[serde(rename = "type")]
    pub kind: String,
    pub status: String,
    pub currency: String,
    pub language: String,
    pub subtotal: i64,
    pub discount_total: i64,
    pub shipping_total: i64,
    pub total: i64,
    pub total_tax: i64,
    pub refunded: i64,
    pub prices_include_tax: Option<bool>,
    pub has_shipping: Option<bool>,
    pub holds_stock: bool,
    pub customer: Option<String>,
    pub payment_method: Option<String>,
    pub payment_method_title: Option<String>,
    pub transaction_id: Option<String>,
    pub payment: Option<String>,
    pub payment_link: Option<String>,
    pub payment_try: i64,
    pub reason: Option<String>,
    pub created_via: Option<String>,
    pub date_created: i64,
    pub date_paid: Option<i64>,
    pub date_completed: Option<i64>,
    pub expires: Option<i64>,
}

/// One line of an order. All amounts are without tax, with the tax beside them.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct OrderItem {
    pub id: String,
    pub order: String,
    /// `line_item`, `shipping`, `coupon` or `tax`.
    #[serde(rename = "type")]
    pub kind: String,
    pub name: Option<String>,
    pub options: Option<String>,
    pub product: Option<String>,
    pub variation: Option<String>,
    pub sku: Option<String>,
    pub stock_item: Option<String>,
    pub quantity: Option<i64>,
    pub subtotal: i64,
    pub subtotal_tax: i64,
    pub total: i64,
    pub total_tax: i64,
    pub rate: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct OrderAddress {
    pub id: String,
    pub order: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub email: Option<String>,
    #[serde(flatten)]
    parts: Parts,
    pub note: Option<String>,
}

/// As the table has it, where what is empty is nothing.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
struct Parts {
    first_name: Option<String>,
    last_name: Option<String>,
    company: Option<String>,
    address_1: Option<String>,
    address_2: Option<String>,
    postcode: Option<String>,
    city: Option<String>,
    country: Option<String>,
    phone: Option<String>,
}

impl OrderAddress {
    pub fn address(&self) -> Address {
        let text = |one: &Option<String>| one.clone().unwrap_or_default();
        let parts = &self.parts;
        Address {
            first_name: text(&parts.first_name),
            last_name: text(&parts.last_name),
            company: text(&parts.company),
            address_1: text(&parts.address_1),
            address_2: text(&parts.address_2),
            postcode: text(&parts.postcode),
            city: text(&parts.city),
            country: text(&parts.country),
            phone: text(&parts.phone),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Note {
    pub id: String,
    pub at: i64,
    pub text: Option<String>,
    pub for_customer: Option<bool>,
}

fn row(order: &str) -> componentor_plugin_sdk::tables::Rows {
    table("orders").filter(col("order").is(order))
}

fn note(changes: Changes, order: &str, at: i64, text: &str, for_customer: bool) -> Changes {
    changes.insert("order_notes", |row| {
        row.set("order", order)
            .set("at", at)
            .set("text", text)
            .set("for_customer", for_customer)
    })
}

impl Order {
    /// One that somebody has made. A refund isn't found like this.
    pub fn find(order: &str) -> Result<Option<Self>, Error> {
        row(order).filter(col("type").is("order")).first()
    }

    pub fn with_key(key: &str) -> Result<Option<Self>, Error> {
        if key.len() != 64 {
            return Ok(None);
        }
        table("orders")
            .filter(col("key").is(key))
            .filter(col("type").is("order"))
            .first()
    }

    pub fn items(&self) -> Result<Vec<OrderItem>, Error> {
        let of = table("order_items").filter(col("order").is(self.order.as_str()));
        of.sort("position").limit(200).get()
    }

    pub fn addresses(&self) -> Result<Vec<OrderAddress>, Error> {
        table("order_addresses")
            .filter(col("order").is(self.order.as_str()))
            .get()
    }

    /// The newest first.
    pub fn notes(&self) -> Result<Vec<Note>, Error> {
        let of = table("order_notes").filter(col("order").is(self.order.as_str()));
        of.sort_down("at").limit(200).get()
    }

    /// The oldest first.
    pub fn refunds(&self) -> Result<Vec<Self>, Error> {
        let of = table("orders").filter(col("parent").is(self.order.as_str()));
        of.sort("date_created").limit(200).get()
    }

    pub fn gateway(&self) -> &str {
        self.payment_method.as_deref().unwrap_or(INVOICE)
    }

    pub fn money(&self) -> Currency {
        Currency(self.currency.clone())
    }

    pub fn written(&self, amount: i64, language: &str) -> String {
        self.money().written(amount, language)
    }

    /// Whether a provider waits for the money.
    pub fn waits_for_payment(&self) -> bool {
        self.status == PENDING && self.gateway() != INVOICE && self.date_paid.is_none()
    }

    pub fn is_paid(&self) -> bool {
        self.date_paid.is_some()
    }

    /// Whether money has come for it. One that costs nothing is paid at once, and nobody has shown who they are with that.
    pub fn has_money(&self) -> bool {
        self.is_paid() && self.total > 0
    }

    /// The page where the customer sees it.
    pub fn page(&self) -> String {
        format!("/p/shop/order?key={}&language={}", self.key, self.language)
    }

    /// What its provider gets to know.
    fn payment(&self) -> Result<Payment, Error> {
        let to = self.addresses()?.into_iter().find(|one| one.kind == "billing");
        Ok(Payment {
            order: self.order.clone(),
            number: self.number.unwrap_or_default(),
            attempt: self.payment_try,
            amount: self.total,
            currency: self.currency.clone(),
            language: self.language.clone(),
            email: to.and_then(|to| to.email),
            back_to: site()?.address.map(|address| format!("{address}{}", self.page())),
            until: self.expires.unwrap_or_default(),
            payment: self.payment.clone(),
            transaction: self.transaction_id.clone(),
        })
    }
}

/// Why there's no order. Each is something that the visitor can do something about.
#[derive(Debug, Clone, PartialEq)]
pub enum Not {
    /// Look at the cart again: something in it is gone, or there are fewer.
    Cart,
    /// It costs something else than the visitor has seen.
    Cost,
    /// It was ordered already, a moment ago. This is the key of that order.
    Already(String),
    Said(Said),
}

/// What somebody has seen and agreed to.
pub struct Agreed<'a> {
    /// What the page said that it costs. `None` for a program, which gets the new sum anyway.
    pub total: Option<i64>,
    pub via: &'a str,
    pub language: &'a str,
}

/// How long somebody has to pay.
fn hold(settings: &Settings) -> i64 {
    // A provider can't wait less than half an hour, and nobody pays for longer than a day.
    settings.number("hold_minutes").unwrap_or(60).clamp(35, 1_440) * MINUTE
}

/// Make an order out of the cart of this visitor.
pub fn place(key: &str, agreed: &Agreed<'_>) -> Result<Result<Order, Not>, Error> {
    for _ in 0..TRIES {
        let cart = Cart::of(Some(key))?;
        if cart.items.is_empty() {
            // Somebody has pressed the button twice.
            return Ok(Err(cart.last_order.map_or(Not::Cart, Not::Already)));
        }
        let basket = Basket::of(cart, agreed.language)?;
        if !basket.is_fine() {
            return Ok(Err(Not::Cart));
        }
        let gateways = Gateway::open()?;
        let typed = match crate::checkout::check(&basket, &gateways)? {
            Ok(typed) => typed,
            Err(said) => return Ok(Err(Not::Said(said))),
        };
        if agreed.total.is_some_and(|seen| seen != basket.sums.total) {
            return Ok(Err(Not::Cost));
        }
        let gateway = gateways.iter().find(|one| one.gateway == typed.payment);
        // Nobody has to choose how to pay nothing.
        let gateway = gateway.or_else(|| gateways.first().filter(|_| basket.sums.total == 0));
        let gateway = gateway.ok_or_else(|| Error::new("there's no such way to pay"))?;
        match write(&basket, &typed, gateway, agreed)? {
            Written::Yes(order) => return begin(*order).map(Ok),
            Written::Again => {}
        }
    }
    Err(Error::new("everything changed all the time"))
}

enum Written {
    Yes(Box<Order>),
    /// Something wasn't as we thought when we wrote it. Look again.
    Again,
}

fn write(basket: &Basket, typed: &Typed, gateway: &Gateway, agreed: &Agreed<'_>) -> Result<Written, Error> {
    #[derive(Deserialize)]
    struct Last {
        number: Option<i64>,
    }
    #[derive(Deserialize)]
    struct Known {
        customer: String,
    }
    let last: Option<Last> = table("orders")
        .filter(col("number").is_empty(false))
        .sort_down("number")
        .first()?;
    let known: Option<Known> = table("customers")
        .filter(col("email").is(typed.email.as_str()))
        .first()?;
    let (sums, at) = (&basket.sums, basket.now);
    let is_free = sums.total == 0;
    let status = match gateway.gateway.as_str() {
        _ if is_free => PROCESSING,
        INVOICE => ON_HOLD,
        _ => PENDING,
    };
    let order = Order {
        order: random()?[..32].to_owned(),
        key: random()?,
        number: Some(last.and_then(|last| last.number).unwrap_or(1_000) + 1),
        kind: "order".to_owned(),
        status: status.to_owned(),
        currency: basket.currency.0.clone(),
        language: agreed.language.to_owned(),
        subtotal: sums.subtotal.net,
        discount_total: sums.discount.net,
        shipping_total: sums.shipping.net,
        total: sums.total,
        total_tax: sums.total_tax,
        prices_include_tax: Some(sums.includes_tax),
        has_shipping: Some(basket.way.is_some()),
        holds_stock: true,
        customer: Some(match &known {
            Some(known) => known.customer.clone(),
            None => random()?[..32].to_owned(),
        }),
        payment_method: Some(gateway.gateway.clone()),
        payment_method_title: Some(gateway.title.clone()),
        payment_try: 1,
        created_via: Some(agreed.via.to_owned()),
        date_created: at,
        date_paid: is_free.then_some(at),
        expires: (status == PENDING).then(|| at + hold(&basket.settings)),
        ..Order::default()
    };
    // The cart comes first: whoever presses the button twice changes it once.
    let mut emptied = basket.cart.clone();
    emptied.coupons.clear();
    emptied.said = Said::default();
    emptied.typed.note.clear();
    emptied.typed.agrees = false;
    let mut changes = emptied.write(at, |row| row.set("last_order", order.key.as_str()))?;
    changes = changes
        .delete(table("cart_items").filter(col("cart").is(basket.cart.key.as_str())))
        .insert("orders", |row| new_row(row, &order));
    changes = write_items(changes, basket, &order.order);
    let places = [("billing", Some(&typed.billing)), ("shipping", typed.shipping.as_ref())];
    for (kind, mut address) in places
        .into_iter()
        .filter_map(|(kind, address)| Some((kind, address?.clone())))
    {
        changes = changes.insert("order_addresses", |row| {
            let row = row.set("order", order.order.as_str()).set("type", kind);
            // So that whoever is asked to forget somebody finds this one too.
            let row = row.set("email", typed.email.as_str());
            let row = if kind == "billing" {
                row.set("note", some(&typed.note))
            } else {
                row
            };
            address
                .parts()
                .into_iter()
                .fold(row, |row, (name, value)| row.set(name, some(value)))
        });
    }
    let about = |row: Set| {
        let row = row
            .set("last_order", at)
            .set("first_name", some(&typed.billing.first_name));
        let row = row
            .set("last_name", some(&typed.billing.last_name))
            .set("phone", some(&typed.billing.phone));
        row.set("city", some(&typed.billing.city))
            .set("country", some(&typed.billing.country))
    };
    changes = if known.is_some() {
        changes.update(table("customers").filter(col("email").is(typed.email.as_str())), about)
    } else {
        changes.insert("customers", |row| {
            let row = row.set("email", typed.email.as_str()).set("date_created", at);
            about(row.set("customer", order.customer.as_deref()))
        })
    };
    if status != PENDING {
        changes = letters::write(changes, &order.order, at, &letters::of_new(status));
    }
    for coupon in &basket.coupons {
        changes = coupon.used(changes);
    }
    changes = take(
        changes,
        basket
            .lines
            .iter()
            .filter_map(|line| Some((line.counted.as_deref()?, line.item.quantity, line.can_wait))),
    )?;
    Ok(match changes.make()? {
        Made::All(_) => Written::Yes(Box::new(order)),
        Made::NotSoMany(_) | Made::Taken(_) => Written::Again,
    })
}

fn some(text: &str) -> Option<&str> {
    Some(text).filter(|text| !text.is_empty())
}

fn new_row(row: Set, order: &Order) -> Set {
    row.set("order", order.order.as_str())
        .set("key", order.key.as_str())
        .set("number", order.number)
        .set("parent", order.parent.as_deref())
        .set("type", order.kind.as_str())
        .set("status", order.status.as_str())
        .set("currency", order.currency.as_str())
        .set("language", order.language.as_str())
        .set("subtotal", order.subtotal)
        .set("discount_total", order.discount_total)
        .set("shipping_total", order.shipping_total)
        .set("total", order.total)
        .set("total_tax", order.total_tax)
        .set("refunded", 0)
        .set("prices_include_tax", order.prices_include_tax)
        .set("has_shipping", order.has_shipping)
        .set("holds_stock", order.holds_stock)
        .set("customer", order.customer.as_deref())
        .set("payment_method", order.payment_method.as_deref())
        .set("payment_method_title", order.payment_method_title.as_deref())
        .set("payment_try", order.payment_try)
        .set("reason", order.reason.as_deref())
        .set("created_via", order.created_via.as_deref())
        .set("date_created", order.date_created)
        .set("date_paid", order.date_paid)
        .set("expires", order.expires)
}

fn write_items(mut changes: Changes, basket: &Basket, order: &str) -> Changes {
    let mut position = 0;
    let mut item = |changes: Changes, kind: &str, name: &str, more: &dyn Fn(Set) -> Set| {
        position += 1;
        changes.insert("order_items", |row| {
            let row = row.set("order", order).set("type", kind).set("position", position);
            more(row.set("name", crate::cart::line(name, 255)))
        })
    };
    let amounts = |row: Set, before: crate::sums::Amount, after: crate::sums::Amount| {
        let row = row.set("subtotal", before.net).set("subtotal_tax", before.tax);
        row.set("total", after.net).set("total_tax", after.tax)
    };
    let sums = &basket.sums;
    for (line, sum) in basket.lines.iter().zip(&sums.lines) {
        changes = item(changes, "line_item", &line.name, &|row| {
            let row = row
                .set("product", line.item.product.as_str())
                .set("variation", line.item.variation.as_deref());
            let row = row.set("options", some(&line.options_text())).set("sku", line.sku());
            let row = row
                .set("stock_item", line.counted.as_deref())
                .set("quantity", line.item.quantity);
            amounts(row, sum.before, sum.after)
        });
    }
    if let Some(way) = &basket.way {
        changes = item(changes, "shipping", &way.title, &|row| {
            amounts(row, sums.shipping, sums.shipping)
        });
    }
    for (coupon, off) in basket.coupons.iter().zip(&sums.cuts) {
        changes = item(changes, "coupon", &coupon.code, &|row| amounts(row, *off, *off));
    }
    for tax in &sums.taxes {
        let amount = crate::sums::Amount { net: 0, tax: tax.tax };
        changes = item(changes, "tax", &percent(tax.rate), &|row| {
            amounts(row.set("rate", tax.rate), amount, amount)
        });
    }
    changes
}

/// `25%`, from thousandths of a percent.
pub fn percent(rate: i64) -> String {
    let part = format!("{:03}", rate.rem_euclid(1_000));
    let part = part.trim_end_matches('0');
    let point = if part.is_empty() { "" } else { "." };
    format!("{}{point}{part}%", rate.div_euclid(1_000))
}

/// Take things out of the stock, but only if there are enough. Two lines can be counted together.
fn take<'a>(mut changes: Changes, all: impl Iterator<Item = (&'a str, i64, bool)>) -> Result<Changes, Error> {
    let mut by: Vec<(&str, i64, bool)> = Vec::new();
    for (item, quantity, can_wait) in all {
        match by.iter_mut().find(|(one, ..)| *one == item) {
            Some((_, sum, _)) => *sum += quantity,
            None => by.push((item, quantity, can_wait)),
        }
    }
    // Always in the same order, so that two orders never wait for each other.
    by.sort_unstable();
    for (item, quantity, can_wait) in by {
        let row = table("stock").filter(col("item").is(item));
        if can_wait {
            // Nobody has counted it yet, and it's sold below nothing.
            if row.count()? == 0 {
                let product = item.split(':').next().unwrap_or(item);
                changes = changes.insert("stock", |row| {
                    row.set("item", item).set("product", product).set("quantity", -quantity)
                });
                continue;
            }
            changes = changes.update(row, |row| row.add("quantity", -quantity)).must_change(1);
        } else {
            let row = row.filter(col("quantity").at_least(quantity));
            changes = changes.update(row, |row| row.add("quantity", -quantity)).must_change(1);
        }
    }
    Ok(changes)
}

/// What comes after an order is made: the emails, or a payment at a provider.
fn begin(order: Order) -> Result<Order, Error> {
    if order.status == PENDING {
        return start(order);
    }
    letters::send(&order.order)?;
    Ok(order)
}

/// Ask the provider for a payment. When that doesn't work, the order waits, and its page has a button to try again.
fn start(order: Order) -> Result<Order, Error> {
    let stands = match paying::start(&order, &order.payment()?)? {
        Ok(stands) => stands,
        Err(why) => {
            let words = Words::of(&site()?.language);
            let begin = words.pick("The payment couldn’t be started.", "Betalingen kunne ikke startes.");
            let mut changes = Changes::new();
            let text = match why {
                No::Said(why) => {
                    // There is no payment, so the next try is another one. When nobody knows, it's the same one again.
                    let same = row(&order.order).filter(col("payment_try").is(order.payment_try));
                    changes = changes.update(same, |row| row.add("payment_try", 1));
                    format!("{begin} {why}")
                }
                No::Silent => begin.to_owned(),
            };
            note(changes, &order.order, now()?, &text, false).make()?;
            return Ok(order);
        }
    };
    let link = stands.link.as_deref().filter(|link| link.starts_with("https://"));
    let set = |row: Set| row.set("payment", stands.payment.as_deref()).set("payment_link", link);
    let same = row(&order.order).filter(col("payment_try").is(order.payment_try));
    Changes::new().update(same, set).make()?;
    Ok(Order {
        payment: stands.payment.clone(),
        payment_link: link.map(str::to_owned),
        ..order
    })
}

/// What an order becomes.
#[derive(Debug, Clone, Default)]
pub struct Turn<'a> {
    pub to: &'a str,
    /// What is written on it, in the language of the shop.
    pub note: String,
    /// The money has come, with what the provider calls it.
    pub paid: Option<Option<String>>,
    /// It's cancelled or failed because nobody paid, so nobody has to hear of it.
    pub is_quiet: bool,
}

/// Why it couldn't become that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoTurn {
    /// It isn't there.
    Gone,
    /// It's something from which it can't become this.
    NotFrom(String),
    /// Its things are sold to others by now.
    SoldOut,
}

/// Whether a person or a program can do this with an order. What has to do with money goes other ways.
pub fn can_become(from: &str, to: &str) -> bool {
    match from {
        PENDING => matches!(to, CANCELLED),
        PROCESSING => matches!(to, ON_HOLD | COMPLETED | CANCELLED),
        ON_HOLD => matches!(to, PROCESSING | COMPLETED | CANCELLED),
        COMPLETED => matches!(to, PROCESSING),
        CANCELLED | FAILED => matches!(to, PROCESSING | ON_HOLD),
        _ => false,
    }
}

/// Take an order from what it is to something else, with its things, its coupons and its emails, all in one step.
pub fn turn(order: &str, may: impl Fn(&Order) -> bool, turn: &Turn<'_>) -> Result<Result<Order, NoTurn>, Error> {
    for _ in 0..TRIES {
        let Some(before) = Order::find(order)? else {
            return Ok(Err(NoTurn::Gone));
        };
        if !may(&before) {
            return Ok(Err(NoTurn::NotFrom(before.status)));
        }
        let at = now()?;
        let same = row(order)
            .filter(col("status").is(before.status.as_str()))
            .filter(col("holds_stock").is(before.holds_stock))
            .filter(col("date_paid").is_empty(before.date_paid.is_none()));
        let has = holds(turn.to);
        let mut changes = Changes::new()
            .update(same, |row| {
                let row = row.set("status", turn.to).set("holds_stock", has);
                let row = if turn.to == PENDING {
                    row
                } else {
                    row.set("expires", None::<i64>)
                };
                let row = if turn.to == COMPLETED {
                    row.set("date_completed", at)
                } else {
                    row
                };
                match &turn.paid {
                    Some(transaction) => row.set("date_paid", at).set("transaction_id", transaction.as_deref()),
                    None => row,
                }
            })
            .must_change(1);
        if !turn.note.is_empty() {
            changes = note(changes, order, at, &turn.note, false);
        }
        let items = before.items()?;
        if before.holds_stock && !has {
            changes = put_back(changes, &items);
        }
        if !before.holds_stock && has {
            let of = items
                .iter()
                .filter_map(|item| Some((item.stock_item.as_deref()?, item.quantity?, false)));
            changes = take(changes, of)?;
            for item in items.iter().filter(|item| item.kind == "coupon") {
                let row = table("coupons").filter(col("code").is(item.name.as_deref()));
                changes = changes.update(row, |row| row.add("usage_count", 1));
            }
        }
        if !turn.is_quiet {
            changes = letters::write(changes, order, at, &letters::of_turn(&before, turn.to));
        }
        match changes.make()? {
            Made::All(_) => {
                letters::send(order)?;
                let after = Order::find(order)?;
                return Ok(after.ok_or(NoTurn::Gone));
            }
            // Something else than the order itself: there aren't enough of something.
            Made::NotSoMany(place) if place > 0 && !before.holds_stock && has => return Ok(Err(NoTurn::SoldOut)),
            _ => {}
        }
    }
    Err(Error::new("the order changed all the time"))
}

/// Everything that an order has taken: its things, and its coupons.
fn put_back(changes: Changes, items: &[OrderItem]) -> Changes {
    let codes = items.iter().filter(|item| item.kind == "coupon");
    let codes: Vec<String> = codes.filter_map(|item| item.name.clone()).collect();
    let mut all: Vec<(&str, i64)> = items
        .iter()
        .filter_map(|item| Some((item.stock_item.as_deref()?, item.quantity?)))
        .collect();
    all.sort_unstable();
    let changes = given_back(changes, &codes);
    all.into_iter().fold(changes, |changes, (item, quantity)| {
        changes.update(table("stock").filter(col("item").is(item)), |row| {
            row.add("quantity", quantity)
        })
    })
}

/// A provider says how a payment stands. This is the only way that an order gets paid by one, whoever has asked: the provider itself,
/// the visitor who comes back, or the shop that looks after those that wait.
pub fn heard(by: &str, news: &News) -> Result<bool, Error> {
    let Some(order) = Order::find(&news.order)? else {
        return Ok(false);
    };
    if order.gateway() != by {
        return Err(Error::new("another plugin takes the payment of this order"));
    }
    let words = Words::of(&site()?.language);
    let stands = &news.stands;
    match stands.state {
        State::Open => Ok(false),
        State::Closed => {
            // An older payment can be closed while a new one is open.
            let is_this = stands.payment.is_none() || stands.payment == order.payment;
            if !order.waits_for_payment() || !is_this {
                return Ok(false);
            }
            let quiet = Turn {
                to: CANCELLED,
                note: words.pick("Nobody paid in time.", "Ingen betalte i tide.").to_owned(),
                is_quiet: true,
                ..Turn::default()
            };
            Ok(turn(&order.order, |order| order.waits_for_payment(), &quiet)?.is_ok())
        }
        State::Paid => paid(&order, stands, words),
    }
}

fn paid(order: &Order, stands: &Stands, words: &Words) -> Result<bool, Error> {
    let transaction = stands.transaction.clone();
    if order.is_paid() {
        if transaction.is_some() && transaction != order.transaction_id {
            let begin = words.pick(
                "Paid once more. Pay this one back at the provider: ",
                "Betalt en gang til. Betal denne tilbake hos leverandøren: ",
            );
            let text = format!("{begin}{}", transaction.unwrap_or_default());
            let all = order.notes()?;
            if !all.iter().any(|note| note.text.as_deref() == Some(&text)) {
                note(Changes::new(), &order.order, now()?, &text, false).make()?;
            }
        }
        return Ok(false);
    }
    let is_right = stands.amount == Some(order.total)
        && stands
            .currency
            .as_deref()
            .is_some_and(|code| code.eq_ignore_ascii_case(&order.currency));
    let mut to = Turn {
        to: PROCESSING,
        note: words.pick("Paid.", "Betalt.").to_owned(),
        paid: Some(transaction),
        is_quiet: false,
    };
    if !is_right {
        to.to = ON_HOLD;
        to.note = words
            .pick(
                "Something else was paid than the order costs. Look at it at the provider.",
                "Det ble betalt noe annet enn ordren koster. Se på det hos leverandøren.",
            )
            .to_owned();
    }
    let not_yet = |order: &Order| !order.is_paid();
    match turn(&order.order, not_yet, &to)? {
        Ok(_) => Ok(true),
        Err(NoTurn::SoldOut) => {
            // It was cancelled, the things went to others, and then the money came after all.
            let text = words.pick(
                "Paid after it was cancelled, and there aren’t enough left. Pay it back, or get more.",
                "Betalt etter at den ble avbrutt, og det er ikke nok igjen. Betal tilbake, eller skaff flere.",
            );
            late(order, to.paid.flatten(), text)?;
            Ok(true)
        }
        Err(_) => Ok(false),
    }
}

/// The money for an order whose things are gone. It says that it's paid, and somebody has to do something.
fn late(order: &Order, transaction: Option<String>, text: &str) -> Result<(), Error> {
    let at = now()?;
    let same = row(&order.order)
        .filter(col("date_paid").is_empty(true))
        .filter(col("holds_stock").is(false));
    let changes = Changes::new()
        .update(same, |row| {
            let row = row
                .set("status", ON_HOLD)
                .set("date_paid", at)
                .set("expires", None::<i64>);
            row.set("transaction_id", transaction.as_deref())
        })
        .must_change(1);
    let changes = note(changes, &order.order, at, text, false);
    letters::write(changes, &order.order, at, &[Letter::Owner]).make()?;
    letters::send(&order.order)
}

/// Ask the provider how it stands, and do what follows. `None` when nobody knows.
pub fn look(order: &Order) -> Result<Option<State>, Error> {
    let Ok(stands) = paying::look(order, &order.payment()?)? else {
        return Ok(None);
    };
    let state = stands.state;
    let news = News {
        order: order.order.clone(),
        stands,
    };
    heard(order.gateway(), &news)?;
    Ok(Some(state))
}

/// The customer wants to pay an order that waits. Gives the order as it's then, which has a new link when the old one is no good.
pub fn try_again(order: Order) -> Result<Order, Error> {
    if !order.waits_for_payment() {
        return Ok(order);
    }
    if order.payment.is_some() {
        match look(&order)? {
            Some(State::Open) if order.payment_link.is_some() => return Ok(order),
            Some(State::Open) => {}
            // It's paid or closed, and `heard` has written that, or nobody knows. Then a second payment would be a risk.
            _ => return Ok(Order::find(&order.order)?.unwrap_or(order)),
        }
    }
    // The number of the attempt makes sure that two at once start the same payment.
    start(order)
}

/// Say that the money has come, for an order that no provider takes the payment of.
pub fn mark_paid(order: &str) -> Result<Result<Order, NoTurn>, Error> {
    let Some(now_is) = Order::find(order)? else {
        return Ok(Err(NoTurn::Gone));
    };
    let words = Words::of(&site()?.language);
    let to = if matches!(now_is.status.as_str(), ON_HOLD | PENDING) {
        PROCESSING
    } else {
        now_is.status.as_str()
    };
    let paid = Turn {
        to,
        note: words.pick("Paid.", "Betalt.").to_owned(),
        paid: Some(None),
        is_quiet: false,
    };
    turn(
        order,
        |order| !order.is_paid() && holds(&order.status) && order.status == now_is.status,
        &paid,
    )
}

/// Look after what nobody else does: payments that nobody finished, refunds that nobody answered, emails that couldn't be sent, and
/// carts that were left. One that goes wrong doesn't stop the others.
pub fn tidy() -> Result<(), Error> {
    let at = now()?;
    let mut all = Ok(());
    let mut keep = |one: Result<(), Error>| {
        if all.is_ok() {
            all = one;
        }
    };
    let waiting = table("orders")
        .filter(col("status").is(PENDING))
        .filter(col("type").is("order"));
    for order in waiting.sort("expires").limit(200).get::<Order>()? {
        keep(look_after(&order, at));
    }
    let refunds = table("orders")
        .filter(col("type").is("refund"))
        .filter(col("status").is(PENDING));
    for refund in refunds.sort("date_created").limit(50).get::<Order>()? {
        let order = refund.parent.as_deref().map(Order::find).transpose()?.flatten();
        // Whatever the provider says is written on the order.
        keep(order.map_or(Ok(()), |order| ask_for(&order, &refund).map(drop)));
    }
    keep(letters::send_rest(at));
    keep(forget_carts(at));
    all
}

/// One that waits for its payment.
fn look_after(order: &Order, at: i64) -> Result<(), Error> {
    let is_over = order.expires.is_some_and(|end| end <= at);
    let stands = match (is_over, order.payment.is_some()) {
        // The provider may have tried to tell us, and we weren't there.
        (false, true) => return look(order).map(drop),
        (false, false) => return Ok(()),
        // Its things only go to others when nobody can pay for them any more.
        (true, true) => match paying::stop(order, &order.payment()?)? {
            Ok(stands) => stands,
            Err(_) => return Ok(()),
        },
        (true, false) => Stands {
            state: State::Closed,
            ..Stands::default()
        },
    };
    let news = News {
        order: order.order.clone(),
        stands,
    };
    heard(order.gateway(), &news).map(drop)
}

/// Nobody has touched these for 30 days, and by then the visitor isn't known any more.
fn forget_carts(at: i64) -> Result<(), Error> {
    #[derive(Deserialize)]
    struct Old {
        key: String,
        version: i64,
    }
    let old = table("carts").filter(col("at").less_than(at - 30 * crate::clock::DAY));
    for cart in old.sort("at").limit(200).get::<Old>()? {
        let row = table("carts").filter(col("key").is(cart.key.as_str()));
        Changes::new()
            .delete(row.filter(col("version").is(cart.version)))
            .must_change(1)
            .delete(table("cart_items").filter(col("cart").is(cart.key.as_str())))
            .make()?;
    }
    Ok(())
}

/// Why no money goes back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoRefund {
    Gone,
    NotPaid,
    /// There's only this much left to pay back.
    TooMuch(i64),
    Said(String),
}

/// Pay some of an order back, or all of it. The provider is asked once for each refund, whatever happens on the way. The things only
/// go back when somebody says so, and when nothing is left to pay back: then nobody can have both the money and the things.
pub fn pay_back(order: &str, amount: i64, reason: &str, restock: bool) -> Result<Result<Order, NoRefund>, Error> {
    for _ in 0..TRIES {
        let Some(before) = Order::find(order)? else {
            return Ok(Err(NoRefund::Gone));
        };
        if !before.is_paid() {
            return Ok(Err(NoRefund::NotPaid));
        }
        let left = before.total - before.refunded;
        if amount <= 0 || amount > left {
            return Ok(Err(NoRefund::TooMuch(left)));
        }
        let refund = Order {
            order: random()?[..32].to_owned(),
            key: random()?,
            parent: Some(before.order.clone()),
            kind: "refund".to_owned(),
            status: PENDING.to_owned(),
            total: amount,
            total_tax: tax_of_refund(before.total, before.total_tax, before.refunded, amount),
            currency: before.currency.clone(),
            language: before.language.clone(),
            // It takes the things from the order when it's done.
            holds_stock: restock && before.holds_stock && amount == left,
            payment_method: before.payment_method.clone(),
            reason: some(&crate::cart::line(reason, 500)).map(str::to_owned),
            date_created: now()?,
            ..Order::default()
        };
        let made = Changes::new()
            .update(row(order).filter(col("refunded").is(before.refunded)), |row| {
                row.add("refunded", amount)
            })
            .must_change(1)
            .insert("orders", |row| new_row(row, &refund))
            .make()?;
        if made.is_all() {
            return ask_for(&before, &refund);
        }
    }
    Err(Error::new("the order changed all the time"))
}

/// Ask for a refund that is written down. When nobody answers, it stays, and [`tidy`] asks for the same again.
fn ask_for(order: &Order, refund: &Order) -> Result<Result<Order, NoRefund>, Error> {
    let words = Words::of(&site()?.language);
    let done = if order.gateway() == INVOICE || order.transaction_id.is_none() {
        Ok(None)
    } else {
        let back = Back {
            refund: refund.order.clone(),
            back: refund.total,
        };
        paying::refund(order, &order.payment()?, &back)?.map(|done| done.transaction)
    };
    match done {
        Ok(transaction) => paid_back(order, refund, transaction.as_deref(), words),
        Err(No::Silent) => {
            let text = words.pick(
                "The provider hasn’t answered yet. The shop asks again by itself, and never pays back twice.",
                "Leverandøren har ikke svart ennå. Butikken spør igjen av seg selv, og betaler aldri tilbake to ganger.",
            );
            Ok(Err(NoRefund::Said(text.to_owned())))
        }
        Err(No::Said(why)) => {
            let changes = Changes::new()
                .update(open(refund), |row| row.set("status", FAILED))
                .must_change(1)
                .update(row(&order.order), |row| row.add("refunded", -refund.total));
            let begin = words.pick("The provider says no:", "Leverandøren sier nei:");
            note(changes, &order.order, now()?, &format!("{begin} {why}"), false).make()?;
            Ok(Err(NoRefund::Said(why)))
        }
    }
}

/// Write that the money has gone back. Whoever comes second finds that it's written.
fn paid_back(
    order: &Order,
    refund: &Order,
    transaction: Option<&str>,
    words: &Words,
) -> Result<Result<Order, NoRefund>, Error> {
    let language = if words.has_comma { "nb" } else { "en" };
    let text = format!(
        "{} {}",
        words.pick("Paid back:", "Betalt tilbake:"),
        order.written(refund.total, language)
    );
    for _ in 0..TRIES {
        let Some(before) = Order::find(&order.order)? else {
            return Ok(Err(NoRefund::Gone));
        };
        let waits = |one: &Order| one.status == PENDING;
        let all = before.refunds()?;
        if !all.iter().any(|one| one.order == refund.order && waits(one)) {
            return Ok(Ok(before));
        }
        let is_last = !all.iter().any(|one| one.order != refund.order && waits(one));
        let at = now()?;
        let mut changes = Changes::new()
            .update(open(refund), |row| {
                let row = row.set("status", COMPLETED).set("date_completed", at);
                row.set("transaction_id", transaction)
            })
            .must_change(1);
        if is_last && before.refunded == before.total {
            let same = row(&order.order)
                .filter(col("status").is(before.status.as_str()))
                .filter(col("holds_stock").is(before.holds_stock))
                .filter(col("refunded").is(before.refunded));
            let gives_back = refund.holds_stock && before.holds_stock;
            changes = changes
                .update(same, |row| {
                    let row = row.set("status", REFUNDED);
                    row.set("holds_stock", before.holds_stock && !gives_back)
                })
                .must_change(1);
            if gives_back {
                changes = put_back(changes, &before.items()?);
            }
        }
        changes = note(changes, &order.order, at, &text, false);
        changes = letters::write(changes, &order.order, at, &[Letter::Refunded(refund.order.clone())]);
        if changes.make()?.is_all() {
            letters::send(&order.order)?;
            return Ok(Order::find(&order.order)?.ok_or(NoRefund::Gone));
        }
    }
    Err(Error::new("the order changed all the time"))
}

/// The row of a refund that nobody has answered yet.
fn open(refund: &Order) -> componentor_plugin_sdk::tables::Rows {
    row(&refund.order)
        .filter(col("type").is("refund"))
        .filter(col("status").is(PENDING))
}

/// Somebody in the shop, or a program, takes an order further.
pub fn by_hand(order: &str, to: &str, by: &str) -> Result<Result<Order, NoTurn>, Error> {
    let Some(now_is) = Order::find(order)? else {
        return Ok(Err(NoTurn::Gone));
    };
    if to == CANCELLED && now_is.waits_for_payment() && now_is.payment.is_some() {
        // Nobody can pay it after this. If somebody just has, that counts.
        match paying::stop(&now_is, &now_is.payment()?)? {
            Ok(stands) if stands.state == State::Paid => {
                let news = News {
                    order: order.to_owned(),
                    stands,
                };
                heard(now_is.gateway(), &news)?;
                return Ok(Err(NoTurn::NotFrom(PROCESSING.to_owned())));
            }
            Ok(_) | Err(No::Said(_)) => {}
            Err(No::Silent) => return Ok(Err(NoTurn::NotFrom(PENDING.to_owned()))),
        }
    }
    let language = site()?.language;
    let name = |status: &str| crate::shown::status(status, &language);
    let note = format!("{} → {}{by}", name(&now_is.status), name(to));
    let turned = Turn {
        to,
        note,
        ..Turn::default()
    };
    turn(
        order,
        |order| order.status == now_is.status && can_become(&order.status, to),
        &turned,
    )
}

/// Write something on an order, and send it to the customer when it's for them.
pub fn add_note(order: &Order, text: &str, for_customer: bool) -> Result<(), Error> {
    let at = now()?;
    let text: String = text.trim().chars().take(5_000).collect();
    let Made::All(ids) = note(Changes::new(), &order.order, at, &text, for_customer).make()? else {
        return Err(Error::new("the note couldn't be written"));
    };
    if let (true, Some(id)) = (for_customer, ids.into_iter().next()) {
        letters::write(Changes::new(), &order.order, at, &[Letter::Note(id)]).make()?;
        letters::send(&order.order)?;
    }
    Ok(())
}
