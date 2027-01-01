//! The orders: the list, one of them, and what can be done with it.

use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::pages::{
    Asked, Button, Cell, Done, Fact, Field, Form, Is, Kind, Outcome, Page, Part, Row, Tab, Table,
};
use componentor_plugin_sdk::settings::Settings;

use super::{ROWS, asked, field, gone, link, page, paged, query, search, switch};
use crate::letters::{shown, totals, written};
use crate::orders::{
    self as made, CANCELLED, COMPLETED, FAILED, NoRefund, NoTurn, ON_HOLD, Order, PENDING, PROCESSING, REFUNDED,
    STATES, can_become,
};
use crate::paying::INVOICE;
use crate::register::{Wanted, names, numbers};
use crate::shown::status;
use crate::words::Words;

pub fn state(order: &Order, language: &str) -> Cell {
    Cell::State {
        state: status(&order.status, language),
        is: match order.status.as_str() {
            PROCESSING | ON_HOLD => Is::Begun,
            COMPLETED => Is::Done,
            CANCELLED | REFUNDED | FAILED => Is::Off,
            _ => Is::Waiting,
        },
    }
}

/// The page, or one order when it's open.
pub fn show(of: Asked) -> Result<Page, Error> {
    match asked(&of, "row").map(Order::find).transpose()?.flatten() {
        Some(order) => one(&order, &of.language),
        None => list(&of),
    }
}

fn list(of: &Asked) -> Result<Page, Error> {
    let words = Words::of(&of.language);
    let here = asked(of, "status");
    let count = numbers()?;
    let every = Tab {
        text: words.pick("All", "Alle").to_owned(),
        number: Some(count.values().sum()),
        is_here: here.is_none(),
        ..Tab::default()
    };
    let tabs = STATES
        .iter()
        .filter(|name| count.contains_key(**name) || here == Some(name))
        .map(|name| Tab {
            text: status(name, &of.language),
            query: query(&[("status", name)]),
            number: Some(count.get(*name).copied().unwrap_or(0)),
            is_here: here == Some(name),
        });
    let wanted = Wanted {
        status: here.map(str::to_owned),
        search: asked(of, "search").map(str::to_owned),
        customer: None,
    };
    let at = page(of);
    let (orders, all) = wanted.find(at * ROWS, ROWS)?;
    let names = names(&orders)?;
    let rows = orders.iter().map(|order| Row {
        cells: vec![
            Cell::Text(format!(
                "{} {}",
                order.number.unwrap_or_default(),
                names.get(&order.order).map_or("", String::as_str)
            )),
            Cell::Time {
                time: order.date_created,
            },
            state(order, &of.language),
            Cell::Text(order.written(order.total, &of.language)),
        ],
        opens: Some(order.order.clone()),
        ..Row::default()
    });
    let pick = |text: &str, to: &str| Button {
        text: text.to_owned(),
        action: "turn_many".to_owned(),
        row: Some(to.to_owned()),
        ..Button::default()
    };
    let label = words.pick("Number, email or name", "Nummer, e-post eller navn");
    let table = Table {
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
        empty: words
            .pick("There are no orders here.", "Det er ingen ordrer her.")
            .to_owned(),
        filter: Some(search(of, label, words, &["status"])),
        picks: vec![
            pick(words.pick("Mark as done", "Merk som ferdig"), COMPLETED),
            pick(words.pick("Mark as to be sent", "Merk som skal sendes"), PROCESSING),
            pick(words.pick("Put on hold", "Sett på vent"), ON_HOLD),
        ],
        ..Table::default()
    };
    let mut page = Page::new();
    if !count.is_empty() {
        page = page.with(Part::Tabs(std::iter::once(every).chain(tabs).collect()));
    }
    Ok(page.with(Part::Table(paged(table, at, all, words))))
}

fn fact(label: &str, text: impl Into<String>) -> Fact {
    Fact {
        label: label.to_owned(),
        text: text.into(),
    }
}

fn one(order: &Order, language: &str) -> Result<Page, Error> {
    let words = Words::of(language);
    let items = order.items()?;
    let places = order.addresses()?;
    let amount = |amount: i64| order.written(amount, language);
    let number = order.number.unwrap_or_default();
    let mut page = Page {
        title: Some(format!("{} {number}", words.pick("Order", "Ordre"))),
        ..Page::new()
    };
    page = page.with(link(words.pick("All orders", "Alle ordrer"), &[]));
    let mut facts = vec![
        fact(words.pick("State", "Tilstand"), status(&order.status, language)),
        fact(
            words.pick("Ordered", "Bestilt"),
            crate::clock::date(order.date_created, language),
        ),
    ];
    facts.push(fact(
        words.pick("Payment", "Betaling"),
        order.payment_method_title.clone().unwrap_or_default(),
    ));
    let paid = order.date_paid.map_or_else(
        || words.pick("Not yet", "Ikke ennå").to_owned(),
        |at| crate::clock::date(at, language),
    );
    facts.push(fact(words.pick("Paid", "Betalt"), paid));
    if let Some(transaction) = &order.transaction_id {
        facts.push(fact(words.pick("At the provider", "Hos leverandøren"), transaction));
    }
    page = page.with(Part::Facts(facts)).with(Part::Buttons(buttons(order, words)));
    let rows = items.iter().filter(|item| item.kind == "line_item").map(|item| {
        let options = item
            .options
            .as_deref()
            .map(|text| format!(" ({text})"))
            .unwrap_or_default();
        Row {
            cells: vec![
                Cell::Text(format!("{}{options}", item.name.as_deref().unwrap_or_default())),
                Cell::Text(item.sku.clone().unwrap_or_default()),
                Cell::Text(item.quantity.unwrap_or(1).to_string()),
                Cell::Text(amount(shown(order, item.subtotal, item.subtotal_tax))),
            ],
            ..Row::default()
        }
    });
    page = page.with(Part::Table(Table {
        name: words.pick("What is ordered", "Det som er bestilt").to_owned(),
        columns: [
            words.product,
            words.sku,
            words.pick("How many", "Antall"),
            words.pick("Amount", "Beløp"),
        ]
        .map(str::to_owned)
        .to_vec(),
        rows: rows.collect(),
        ..Table::default()
    }));
    let sums = totals(order, &items, language).into_iter();
    page = page.with(Part::Facts(sums.map(|(name, amount)| fact(&name, amount)).collect()));
    page = page.with(Part::Heading(words.pick("Customer", "Kunde").to_owned()));
    let mut who = Vec::new();
    for (kind, name) in [
        ("billing", words.pick("Address", "Adresse")),
        ("shipping", words.pick("Sent to", "Sendes til")),
    ] {
        let Some(place) = places.iter().find(|one| one.kind == kind) else {
            continue;
        };
        if kind == "billing" {
            who.push(fact(
                words.pick("Email", "E-post"),
                place.email.clone().unwrap_or_default(),
            ));
        }
        who.push(fact(name, written(&place.address(), language).join(", ")));
        if let Some(note) = &place.note {
            who.push(fact(words.pick("Note", "Beskjed"), note));
        }
    }
    page = if who.is_empty() {
        let text = words.pick("The customer is forgotten.", "Kunden er glemt.");
        page.with(Part::Text(text.to_owned()))
    } else {
        page.with(Part::Facts(who))
    };
    if order.is_paid() && order.refunded < order.total {
        page = page
            .with(Part::Heading(words.pick("Pay back", "Betal tilbake").to_owned()))
            .with(Part::Form(refund_form(order, words)));
    }
    let notes = order.notes()?.into_iter().map(|note| {
        let whom = match note.for_customer {
            Some(true) => words.pick("The customer", "Kunden"),
            _ => words.pick("Only the shop", "Bare butikken"),
        };
        Row {
            cells: vec![
                Cell::Text(note.text.unwrap_or_default()),
                Cell::Text(whom.to_owned()),
                Cell::Time { time: note.at },
            ],
            ..Row::default()
        }
    });
    page = page
        .with(Part::Heading(words.pick("Notes", "Notater").to_owned()))
        .with(Part::Table(Table {
            name: words.pick("Notes", "Notater").to_owned(),
            columns: [
                words.pick("Note", "Notat"),
                words.pick("Who sees it", "Hvem ser det"),
                words.pick("When", "Når"),
            ]
            .map(str::to_owned)
            .to_vec(),
            rows: notes.collect(),
            empty: words.pick("There are no notes.", "Det er ingen notater.").to_owned(),
            ..Table::default()
        }));
    Ok(page.with(Part::Form(Form {
        action: "note".to_owned(),
        button: words.pick("Add the note", "Legg til notatet").to_owned(),
        row: Some(order.order.clone()),
        fields: vec![
            Field {
                required: true,
                ..field("text", words.pick("A new note", "Et nytt notat"), Kind::LongText)
            },
            switch(
                "for_customer",
                words.pick("Send it to the customer", "Send det til kunden"),
                false,
            ),
        ],
    })))
}

fn buttons(order: &Order, words: &Words) -> Vec<Button> {
    let button = |text: &str, to: &str| Button {
        text: text.to_owned(),
        action: "turn".to_owned(),
        row: Some(format!("{}:{to}", order.order)),
        ..Button::default()
    };
    let mut all = Vec::new();
    if order.gateway() == INVOICE && !order.is_paid() && !matches!(order.status.as_str(), CANCELLED | FAILED | REFUNDED)
    {
        all.push(button(words.pick("The money has come", "Pengene er kommet"), "paid"));
    }
    for (to, text) in [
        (COMPLETED, words.pick("Mark as done", "Merk som ferdig")),
        (PROCESSING, words.pick("Mark as to be sent", "Merk som skal sendes")),
        (ON_HOLD, words.pick("Put on hold", "Sett på vent")),
    ] {
        if can_become(&order.status, to) {
            all.push(button(text, to));
        }
    }
    if can_become(&order.status, CANCELLED) {
        let confirm = if order.is_paid() {
            words.pick(
                "Cancel this order? The things go back to the stock. The money doesn’t go back by itself: do that below.",
                "Avbryte denne ordren? Varene går tilbake på lageret. Pengene går ikke tilbake av seg selv: gjør det nedenfor.",
            )
        } else {
            words.pick(
                "Cancel this order? The things go back to the stock.",
                "Avbryte denne ordren? Varene går tilbake på lageret.",
            )
        };
        all.push(Button {
            confirm: Some(confirm.to_owned()),
            ..button(words.pick("Cancel the order", "Avbryt ordren"), CANCELLED)
        });
    }
    all
}

fn refund_form(order: &Order, words: &Words) -> Form {
    let left = order.total - order.refunded;
    let help = if order.gateway() == INVOICE || order.transaction_id.is_none() {
        words.pick(
            "Pay it back yourself first. The shop only writes it down, and tells the customer.",
            "Betal det tilbake selv først. Butikken skriver det bare ned, og sier fra til kunden.",
        )
    } else {
        words.pick(
            "The money goes back the way it came.",
            "Pengene går tilbake samme vei som de kom.",
        )
    };
    Form {
        action: "pay_back".to_owned(),
        button: words.pick("Pay back", "Betal tilbake").to_owned(),
        row: Some(order.order.clone()),
        fields: vec![
            Field {
                value: Some(words.typed(&order.money().plain(left))),
                help: Some(help.to_owned()),
                required: true,
                ..field("amount", words.pick("Amount", "Beløp"), Kind::Text)
            },
            field(
                "reason",
                words.pick("Reason, for the shop", "Grunn, for butikken"),
                Kind::Text,
            ),
            Field {
                help: Some(
                    words
                        .pick(
                            "Only when everything is paid back.",
                            "Bare når alt blir betalt tilbake.",
                        )
                        .to_owned(),
                ),
                ..switch(
                    "restock",
                    words.pick("Put the things back in the stock", "Legg varene tilbake på lageret"),
                    false,
                )
            },
        ],
    }
}

/// Why an order couldn't become something, for people.
pub fn why(no: &NoTurn, language: &str) -> String {
    let words = Words::of(language);
    match no {
        NoTurn::Gone => words
            .pick("The order isn’t there any more.", "Ordren finnes ikke lenger.")
            .to_owned(),
        NoTurn::NotFrom(now) if now == PENDING => words
            .pick(
                "The order waits for payment, and the provider doesn’t answer. Try again soon.",
                "Ordren venter på betaling, og leverandøren svarer ikke. Prøv igjen snart.",
            )
            .to_owned(),
        NoTurn::NotFrom(now) => {
            let begin = words.pick(
                "The order can’t become that. It’s now:",
                "Ordren kan ikke bli det. Den er nå:",
            );
            format!("{begin} {}.", status(now, language))
        }
        NoTurn::SoldOut => words
            .pick("The things are sold to others by now.", "Varene er solgt til andre nå.")
            .to_owned(),
    }
}

pub fn why_not_back(no: &NoRefund, order: &Order, language: &str) -> String {
    let words = Words::of(language);
    match no {
        NoRefund::Gone => why(&NoTurn::Gone, language),
        NoRefund::NotPaid => words.pick("The order isn’t paid.", "Ordren er ikke betalt.").to_owned(),
        NoRefund::TooMuch(left) => {
            let begin = words.pick("Write an amount up to", "Skriv et beløp opp til");
            format!("{begin} {}.", order.written(*left, language))
        }
        NoRefund::Said(why) => why.clone(),
    }
}

/// A button on one order.
pub fn turn(done: Done) -> Result<Outcome, Error> {
    let words = Words::of(&done.language);
    let row = done.row.unwrap_or_default();
    let Some((order, to)) = row.split_once(':') else {
        return Ok(gone(words));
    };
    let turned = if to == "paid" {
        made::mark_paid(order)?
    } else {
        made::by_hand(order, to, "")?
    };
    Ok(match turned {
        Ok(order) => {
            let begin = words.pick("The order is now:", "Ordren er nå:");
            Outcome::said(format!("{begin} {}.", status(&order.status, &done.language)))
        }
        Err(no) => Outcome::problem(why(&no, &done.language)),
    })
}

/// The same for those that somebody has chosen in the list.
pub fn turn_many(done: Done) -> Result<Outcome, Error> {
    let words = Words::of(&done.language);
    let to = done.row.unwrap_or_default();
    let mut left = Vec::new();
    for id in &done.picked {
        if let Err(no) = made::by_hand(id, &to, "")? {
            let number = Order::find(id)?.and_then(|order| order.number).unwrap_or_default();
            left.push(format!("{number}: {}", why(&no, &done.language)));
        }
    }
    if left.is_empty() {
        return Ok(Outcome::said(words.pick("It’s done.", "Det er gjort.")));
    }
    Ok(Outcome::problem(left.join(" ")))
}

/// Pay some of it back.
pub fn pay_back(done: Done) -> Result<Outcome, Error> {
    let words = Words::of(&done.language);
    let value = |name: &str| done.values.get(name).map(String::as_str).unwrap_or_default();
    let Some(order) = done.row.as_deref().map(Order::find).transpose()?.flatten() else {
        return Ok(gone(words));
    };
    let mut wrong = Outcome {
        is_problem: true,
        ..Outcome::default()
    };
    let Some(amount) = order.money().read(value("amount")) else {
        wrong.wrong.insert("amount".to_owned(), words.no_price(value("amount")));
        return Ok(wrong);
    };
    Ok(
        match made::pay_back(&order.order, amount, value("reason"), value("restock") == "yes")? {
            Ok(_) => Outcome::said(words.pick("It’s paid back.", "Det er betalt tilbake.")),
            Err(no @ NoRefund::TooMuch(_)) => {
                wrong
                    .wrong
                    .insert("amount".to_owned(), why_not_back(&no, &order, &done.language));
                wrong
            }
            Err(no) => Outcome::problem(why_not_back(&no, &order, &done.language)),
        },
    )
}

pub fn note(done: Done) -> Result<Outcome, Error> {
    let words = Words::of(&done.language);
    let Some(order) = done.row.as_deref().map(Order::find).transpose()?.flatten() else {
        return Ok(gone(words));
    };
    let text = done.values.get("text").map(|text| text.trim()).unwrap_or_default();
    let for_customer = done.values.get("for_customer").is_some_and(|value| value == "yes");
    if text.is_empty() {
        return Ok(Outcome::problem(
            words.pick("Write something first.", "Skriv noe først."),
        ));
    }
    made::add_note(&order, text, for_customer)?;
    Ok(Outcome::said(words.pick("The note is there.", "Notatet er lagt til.")))
}

/// Whether the owner can get emails about new orders.
pub fn has_address(settings: &Settings) -> bool {
    settings.get("orders_to").is_some_and(|to| !to.trim().is_empty())
}
