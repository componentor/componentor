//! The email plugin as a site runs it. `../plugin.json` goes with it.
//!
//! It never has a key: `componentor-email` gets the name of the setting in its place, and the site puts the key in when it
//! speaks with the supplier.

use std::collections::BTreeMap;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use componentor_email::{Address, Kind, Message, Outcome, Reason, Sender, Suppliers, Surroundings};
use componentor_plugin_sdk::hooks::{Email, Sent, send_email};
use componentor_plugin_sdk::settings::Settings;
use componentor_plugin_sdk::{Error, plugin};

mod undelivered;

plugin! {
    "send" => send_email(|email| send(&email)),
    "reports" => undelivered::reports,
    "undelivered" => undelivered::show,
    "forget" => undelivered::forget,
}

fn send(email: &Email) -> Result<Sent, Error> {
    let settings = Settings::read()?;
    let (sender, from) = match (chosen(&settings), settings.get("from")) {
        (Ok(sender), Some(from)) => (sender, from),
        (Err(error), _) => return Ok(needs_a_person(error)),
        (_, None) => return Ok(needs_a_person("the address to send from is missing".into())),
    };
    let message = Message {
        id: email.id.clone(),
        from: Address::named(from, settings.get("from_name").unwrap_or(&email.site)),
        to: Address {
            email: email.to.clone(),
            name: email.name.clone(),
        },
        reply_to: None,
        subject: email.subject.clone(),
        text: email.text.clone(),
        html: email.html.clone(),
    };
    Ok(match wait(sender.send(&message))? {
        Outcome::Accepted { .. } => Sent::Accepted,
        Outcome::TryAgain { after, reason, .. } => Sent::Later {
            after: after.map(|after| after.as_secs()),
            needs_a_person: reason.problem.needs_a_person(),
            why: reason.to_string(),
        },
        Outcome::Refused {
            reason: Reason { problem, code },
        } => Sent::Refused(Reason { problem, code }.to_string()),
    })
}

/// Whoever sends, with its settings.
fn chosen(settings: &Settings) -> Result<Sender, String> {
    let suppliers = Suppliers::ours();
    let chosen = settings.get("supplier").unwrap_or_default();
    let values = values(settings, &suppliers, chosen);
    Sender::open(&suppliers, chosen, &values, Surroundings::default()).map_err(|error| error.to_string())
}

const fn needs_a_person(why: String) -> Sent {
    Sent::Later {
        after: None,
        why,
        needs_a_person: true,
    }
}

/// What the supplier needs. Here each setting begins with its name, such as `smtp_port`.
fn values(settings: &Settings, suppliers: &Suppliers, chosen: &str) -> BTreeMap<String, String> {
    let known = suppliers.iter().find(|supplier| supplier.slug() == chosen);
    let known = known.map(|supplier| supplier.settings()).unwrap_or_default();
    let value = |key: &str, kind: Kind| {
        let whole = format!("{chosen}_{key}");
        match kind {
            Kind::Secret => settings.has_secret(&whole).then_some(whole),
            Kind::Text | Kind::Choice(_) => settings.get(&whole).map(str::to_owned),
        }
    };
    known
        .iter()
        .filter_map(|one| Some((one.key.to_owned(), value(one.key, one.kind)?)))
        .collect()
}

/// The site has answered every question when it returns, so there's nothing to wait for.
fn wait<T>(work: impl Future<Output = T>) -> Result<T, Error> {
    match pin!(work).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(done) => Ok(done),
        Poll::Pending => Err(Error::new("it waits for something that never comes")),
    }
}
