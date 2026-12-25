//! The plugin against stand-ins on this computer. Nothing here reaches a real supplier.

mod log;
mod manifest;
mod other_supplier;
mod sendgrid;
mod sendgrid_reports;
mod smtp;
mod stand_in;

use std::collections::BTreeMap;

use componentor_email::{Address, Message, Sender, SettingsError, StandIn, Suppliers, Surroundings};

fn values(values: &[(&str, &str)]) -> BTreeMap<String, String> {
    values
        .iter()
        .map(|(key, value)| ((*key).into(), (*value).into()))
        .collect()
}

fn open(
    supplier: &str,
    settings: &[(&str, &str)],
    development: bool,
    stand_in: Option<StandIn>,
) -> Result<Sender, SettingsError> {
    let surroundings = Surroundings { development, stand_in };
    Sender::open(&Suppliers::ours(), supplier, &values(settings), surroundings)
}

fn message() -> Message {
    Message {
        id: "0197-abc".into(),
        from: Address::named("account@example.com", "Componentor"),
        to: Address::named("ann@bücher.example", "Ånn, \"the\" Ærlig 例え"),
        reply_to: Some(Address::new("help@example.com")),
        subject: "Your login was removed – hør her 例え".into(),
        text: "Hi Ann,\n.\nThe text is SECRET-TEXT. Blåbær.\n".into(),
        html: Some("<p>Hi Ann, the text is SECRET-HTML. Blåbær.</p>".into()),
    }
}
