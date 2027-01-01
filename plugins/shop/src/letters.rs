//! The emails about an order. Which ones there are is written in the same step as what they're about, so none is forgotten when
//! something stops halfway. Then they're sent at once, and the clock sends those that couldn't be.
//!
//! Only what an email is about is kept, and never its text: that is made from the order when it's sent.
//!
//! **What somebody has typed is in no email to the customer before money has come for the order.** Until then, nobody knows whose
//! address it goes to, and anybody could send their own words and links to strangers in the name of the shop. `may_read` is the
//! only place that decides this, and a letter gets names, addresses and the note from nowhere else.

use componentor_plugin_sdk::emails::{self, ToPerson};
use componentor_plugin_sdk::tables::{Changes, col, table};
use componentor_plugin_sdk::{Error, now, site};
use serde::Deserialize;

use crate::cart::Address;
use crate::clock::{DAY, date};
use crate::orders::{
    CANCELLED, COMPLETED, FAILED, ON_HOLD, Order, OrderAddress, OrderItem, PENDING, PROCESSING, percent,
};
use crate::pages::Rules;
use crate::paying::{Gateway, INVOICE};
use crate::places::name_of;
use crate::words::Words;

/// After that, it's no news any more.
const AT_MOST: i64 = 2 * DAY;

/// One of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Letter {
    /// The shop has an order.
    Owner,
    /// An order that the shop knew of is cancelled.
    OwnerCancelled,
    /// To the customer.
    Received,
    OnHold,
    Completed,
    Cancelled,
    /// With the id of the refund.
    Refunded(String),
    /// With the id of what is written for them.
    Note(String),
}

impl Letter {
    const fn name(&self) -> &'static str {
        match self {
            Self::Owner => "new_order",
            Self::OwnerCancelled => "cancelled_order",
            Self::Received => "processing",
            Self::OnHold => "on_hold",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
            Self::Refunded(_) => "refunded",
            Self::Note(_) => "note",
        }
    }

    const fn is_for_owner(&self) -> bool {
        matches!(self, Self::Owner | Self::OwnerCancelled)
    }

    /// Which refund or which note it is.
    fn about(&self) -> &str {
        match self {
            Self::Refunded(id) | Self::Note(id) => id,
            _ => "-",
        }
    }

    fn read(name: &str, about: &str) -> Option<Self> {
        Some(match name {
            "new_order" => Self::Owner,
            "cancelled_order" => Self::OwnerCancelled,
            "processing" => Self::Received,
            "on_hold" => Self::OnHold,
            "completed" => Self::Completed,
            "cancelled" => Self::Cancelled,
            "refunded" => Self::Refunded(about.to_owned()),
            "note" => Self::Note(about.to_owned()),
            _ => return None,
        })
    }
}

/// Those about an order that begins like this.
pub fn of_new(status: &str) -> Vec<Letter> {
    match status {
        ON_HOLD => vec![Letter::Owner, Letter::OnHold],
        _ => vec![Letter::Owner, Letter::Received],
    }
}

/// Those about an order that was something else.
pub fn of_turn(before: &Order, to: &str) -> Vec<Letter> {
    let was_known = !matches!(before.status.as_str(), PENDING | CANCELLED | FAILED);
    match to {
        _ if before.status == to => Vec::new(),
        PROCESSING if before.status == COMPLETED => Vec::new(),
        PROCESSING if was_known => vec![Letter::Received],
        PROCESSING => vec![Letter::Owner, Letter::Received],
        ON_HOLD if !was_known => vec![Letter::Owner, Letter::OnHold],
        COMPLETED => vec![Letter::Completed],
        CANCELLED if was_known => vec![Letter::OwnerCancelled, Letter::Cancelled],
        CANCELLED if before.status == PENDING => vec![Letter::Cancelled],
        _ => Vec::new(),
    }
}

/// Write down that these are to be sent. One that was sent already is sent once more only when it's written once more.
pub fn write(mut changes: Changes, order: &str, at: i64, all: &[Letter]) -> Changes {
    for one in all {
        let same = table("order_emails").filter(col("order").is(order));
        let same = same
            .filter(col("what").is(one.name()))
            .filter(col("about").is(one.about()));
        changes = changes.delete(same).insert("order_emails", |row| {
            let row = row
                .set("order", order)
                .set("what", one.name())
                .set("about", one.about());
            row.set("at", at).set("tries", 0)
        });
    }
    changes
}

#[derive(Debug, Clone, Deserialize)]
struct Waiting {
    id: String,
    order: String,
    what: String,
    about: String,
    tries: i64,
}

/// Send what waits about this order. An email that can't be sent stops nothing: the order is as it is.
pub fn send(order: &str) -> Result<(), Error> {
    let all = table("order_emails")
        .filter(col("order").is(order))
        .filter(col("sent").is_empty(true));
    send_these(all.sort("at").limit(20).get()?)
}

/// Send what couldn't be sent before.
pub fn send_rest(at: i64) -> Result<(), Error> {
    let all = table("order_emails").filter(col("sent").is_empty(true));
    let all = all.filter(col("at").at_least(at - AT_MOST));
    send_these(all.sort("at").limit(100).get()?)
}

fn send_these(all: Vec<Waiting>) -> Result<(), Error> {
    for one in all {
        // Whoever writes this first sends it, so nobody gets it twice.
        let row = || table("order_emails").filter(col("id").is(one.id.as_str()));
        let at = now()?;
        let mine = Changes::new()
            .update(
                row()
                    .filter(col("sent").is_empty(true))
                    .filter(col("tries").is(one.tries)),
                |row| row.set("sent", at).add("tries", 1),
            )
            .must_change(1);
        if !mine.make()?.is_all() {
            continue;
        }
        let is_sent = match (Order::find(&one.order)?, Letter::read(&one.what, &one.about)) {
            (Some(order), Some(letter)) => send_one(&order, &letter).unwrap_or(false),
            // There's nothing to say any more.
            _ => true,
        };
        if !is_sent {
            Changes::new()
                .update(row(), |row| row.set("sent", None::<i64>))
                .make()?;
        }
    }
    Ok(())
}

fn send_one(order: &Order, letter: &Letter) -> Result<bool, Error> {
    let is_for_owner = letter.is_for_owner();
    let site = site()?;
    let language = if is_for_owner {
        site.language.as_str()
    } else {
        order.language.as_str()
    };
    let addresses = order.addresses()?;
    let to = addresses.iter().find(|one| one.kind == "billing");
    let Some((subject, text)) = text(order, letter, may_read(order, letter, &addresses), &site, language)? else {
        return Ok(true);
    };
    if is_for_owner {
        return emails::send(&emails::Letter {
            to: "orders_to".to_owned(),
            subject,
            text,
        });
    }
    // Somebody has asked the shop to forget them.
    let Some(to) = to else { return Ok(true) };
    emails::send_to(&ToPerson {
        table: "order_addresses".to_owned(),
        row: to.id.clone(),
        column: "email".to_owned(),
        subject,
        text,
    })
}

/// What a letter may have of what was typed with the order.
fn may_read<'a>(order: &Order, letter: &Letter, typed: &'a [OrderAddress]) -> &'a [OrderAddress] {
    if letter.is_for_owner() || order.has_money() {
        typed
    } else {
        &[]
    }
}

/// Its subject and its text. `addresses` is what it may have of them, and all that it gets of what somebody has typed.
fn text(
    order: &Order,
    letter: &Letter,
    addresses: &[OrderAddress],
    site: &componentor_plugin_sdk::Site,
    language: &str,
) -> Result<Option<(String, String)>, Error> {
    let words = Words::of(language);
    let number = order.number.unwrap_or_default();
    let billing = addresses.iter().find(|one| one.kind == "billing");
    let first = billing.map(|one| one.address().first_name).unwrap_or_default();
    let hello = if first.is_empty() {
        words.pick("Hello!", "Hei!").to_owned()
    } else {
        format!("{} {first}!", words.pick("Hello", "Hei"))
    };
    let whole = || whole(order, addresses, language);
    let (subject, begin, has_all) = match letter {
        Letter::Owner => (
            format!("{} {number}", words.pick("New order", "Ny ordre")),
            billing.map(|one| one.address().name()).unwrap_or_default(),
            true,
        ),
        Letter::OwnerCancelled => (
            format!(
                "{} {number} {}",
                words.pick("Order", "Ordre"),
                words.pick("is cancelled", "er avbrutt")
            ),
            words
                .pick("The things are back in the stock.", "Varene er tilbake på lageret.")
                .to_owned(),
            true,
        ),
        Letter::Received => (
            format!("{} {number}", words.pick("Your order", "Ordren din")),
            words
                .pick("Thank you! We have your order.", "Takk! Vi har mottatt ordren din.")
                .to_owned(),
            true,
        ),
        Letter::OnHold => (
            format!("{} {number}", words.pick("Your order", "Ordren din")),
            format!(
                "{}\n\n{}",
                words.pick("Thank you! We have your order.", "Takk! Vi har mottatt ordren din."),
                invoice(order, language)?
            ),
            true,
        ),
        Letter::Completed => (
            format!(
                "{} {number} {}",
                words.pick("Your order", "Ordren din"),
                words.pick("is done", "er ferdig")
            ),
            if order.has_shipping == Some(true) {
                words.pick("Your order is on its way to you.", "Ordren din er på vei til deg.")
            } else {
                words.pick("Your order is done.", "Ordren din er ferdig.")
            }
            .to_owned(),
            true,
        ),
        Letter::Cancelled => (
            format!(
                "{} {number} {}",
                words.pick("Your order", "Ordren din"),
                words.pick("is cancelled", "er avbrutt")
            ),
            words
                .pick("Your order is cancelled.", "Ordren din er avbrutt.")
                .to_owned(),
            true,
        ),
        Letter::Refunded(id) => {
            let refunds = order.refunds()?;
            let Some(refund) = refunds.iter().find(|one| one.order == *id) else {
                return Ok(None);
            };
            let amount = order.written(refund.total, language);
            let begin = format!(
                "{} {amount}.",
                words.pick("We have paid you back", "Vi har betalt deg tilbake")
            );
            (
                format!(
                    "{} {number}",
                    words.pick("Money back for order", "Penger tilbake for ordre")
                ),
                begin,
                false,
            )
        }
        Letter::Note(id) => {
            let notes = order.notes()?;
            let Some(text) = notes.into_iter().find(|one| one.id == *id).and_then(|one| one.text) else {
                return Ok(None);
            };
            (
                format!("{} {number}", words.pick("About your order", "Om ordren din")),
                text,
                false,
            )
        }
    };
    let link = site.address.as_ref().map(|address| match letter {
        Letter::Owner | Letter::OwnerCancelled => {
            format!("{address}/dashboard/plugins/shop/pages/orders?row={}", order.order)
        }
        _ => format!("{address}{}", order.page()),
    });
    let mut parts = Vec::new();
    if !letter.is_for_owner() {
        parts.push(hello);
    }
    parts.push(begin);
    if has_all {
        parts.push(whole()?);
    }
    if let Some(link) = link {
        parts.push(format!("{}\n{link}", words.pick("See the order:", "Se ordren:")));
    }
    if let (Some(address), Letter::Received | Letter::OnHold | Letter::Completed) = (&site.address, letter) {
        let Rules { terms, returns } = Rules::read(language)?;
        let named = [
            (words.pick("Terms of sale", "Salgsvilkår"), terms),
            (
                words.pick("Returns and the right to cancel", "Retur og angrerett"),
                returns,
            ),
        ];
        let lines = named
            .into_iter()
            .filter_map(|(name, page)| Some(format!("{name}: {address}{}", page?)));
        parts.push(lines.collect::<Vec<_>>().join("\n"));
    }
    parts.retain(|part| !part.is_empty());
    Ok(Some((format!("{subject} – {}", site.name), parts.join("\n\n"))))
}

/// How somebody pays an order that waits for it.
pub fn invoice(order: &Order, language: &str) -> Result<String, Error> {
    let words = Words::of(language);
    if order.gateway() != INVOICE || order.is_paid() {
        return Ok(words
            .pick("We look at it, and write to you.", "Vi ser på den, og skriver til deg.")
            .to_owned());
    }
    let gateway = Gateway::find(INVOICE)?.unwrap_or_default();
    let day = order.date_created + gateway.days.unwrap_or(14) * DAY;
    let mut lines = vec![
        format!(
            "{} {}",
            words.pick("Pay", "Betal"),
            order.written(order.total, language)
        ),
        format!("{} {}", words.pick("By", "Innen"), date(day, language)),
        format!(
            "{} {}",
            words.pick("Write this with the payment: order", "Merk betalingen med: ordre"),
            order.number.unwrap_or_default()
        ),
    ];
    lines.extend(gateway.description);
    Ok(lines.join("\n"))
}

/// The lines, the sums and the addresses that the letter may have.
fn whole(order: &Order, addresses: &[OrderAddress], language: &str) -> Result<String, Error> {
    let words = Words::of(language);
    let mut lines = Vec::new();
    for item in order.items()?.iter().filter(|item| item.kind == "line_item") {
        let options = item
            .options
            .as_deref()
            .map(|options| format!(" ({options})"))
            .unwrap_or_default();
        lines.push(format!(
            "{} × {}{options}: {}",
            item.quantity.unwrap_or(1),
            item.name.as_deref().unwrap_or_default(),
            order.written(shown(order, item.subtotal, item.subtotal_tax), language)
        ));
    }
    lines.push(String::new());
    for (name, amount) in totals(order, &order.items()?, language) {
        lines.push(format!("{name}: {amount}"));
    }
    if let Some(way) = &order.payment_method_title {
        lines.push(format!("{}: {way}", words.pick("Payment", "Betaling")));
    }
    for (kind, name) in [
        ("shipping", words.pick("Sent to", "Sendes til")),
        ("billing", words.pick("Address", "Adresse")),
    ] {
        if let Some(one) = addresses.iter().find(|one| one.kind == kind) {
            lines.push(String::new());
            lines.push(format!("{name}:"));
            lines.extend(written(&one.address(), language));
            if kind == "billing" {
                lines.extend(one.email.clone());
                if let Some(note) = &one.note {
                    lines.push(String::new());
                    lines.push(format!("{}: {note}", words.pick("Note", "Beskjed")));
                }
            }
        }
    }
    Ok(lines.join("\n"))
}

/// As the shop writes its prices.
pub fn shown(order: &Order, net: i64, tax: i64) -> i64 {
    if order.prices_include_tax == Some(false) {
        net
    } else {
        net + tax
    }
}

/// An address on its lines.
pub fn written(address: &Address, language: &str) -> Vec<String> {
    let place = format!("{} {}", address.postcode, address.city);
    let country = if address.country.is_empty() {
        String::new()
    } else {
        name_of(&address.country, language)
    };
    let all = [
        address.name(),
        address.company.clone(),
        address.address_1.clone(),
        address.address_2.clone(),
        place.trim().to_owned(),
        country,
        address.phone.clone(),
    ];
    all.into_iter().filter(|line| !line.is_empty()).collect()
}

/// The sums below the lines, each with its name.
pub fn totals(order: &Order, items: &[OrderItem], language: &str) -> Vec<(String, String)> {
    let words = Words::of(language);
    let amount = |amount: i64| order.written(amount, language);
    let sum = |kind: &str, of: &dyn Fn(&OrderItem) -> i64| -> i64 {
        items.iter().filter(|item| item.kind == kind).map(of).sum()
    };
    let mut all = Vec::new();
    let subtotal = sum("line_item", &|item| shown(order, item.subtotal, item.subtotal_tax));
    all.push((words.pick("Subtotal", "Delsum").to_owned(), amount(subtotal)));
    for coupon in items.iter().filter(|item| item.kind == "coupon") {
        let name = format!(
            "{} {}",
            words.pick("Coupon", "Kupong"),
            coupon.name.as_deref().unwrap_or_default()
        );
        all.push((
            name,
            format!("−{}", amount(shown(order, coupon.total, coupon.total_tax))),
        ));
    }
    for way in items.iter().filter(|item| item.kind == "shipping") {
        let name = way.name.clone().unwrap_or_default();
        all.push((name, amount(shown(order, way.total, way.total_tax))));
    }
    let taxes: Vec<(String, String)> = items
        .iter()
        .filter(|item| item.kind == "tax")
        .map(|tax| {
            let rate = rate(tax.rate.unwrap_or_default(), language);
            let name = if order.prices_include_tax == Some(false) {
                format!("{} {rate}", words.pick("VAT", "Mva."))
            } else {
                format!("{} {rate}", words.pick("Of which VAT", "Herav mva."))
            };
            (name, amount(tax.total_tax))
        })
        .collect();
    let total = (words.pick("Total", "Totalt").to_owned(), amount(order.total));
    if order.prices_include_tax == Some(false) {
        all.extend(taxes);
        all.push(total);
    } else {
        all.push(total);
        all.extend(taxes);
    }
    if order.refunded > 0 {
        let name = words.pick("Paid back", "Betalt tilbake").to_owned();
        all.push((name, format!("−{}", amount(order.refunded))));
    }
    all
}

/// `25.5%`, or `25,5 %`.
pub fn rate(rate: i64, language: &str) -> String {
    let text = percent(rate);
    if Words::of(language).has_comma {
        text.replace('.', ",").replace('%', "\u{a0}%")
    } else {
        text
    }
}
