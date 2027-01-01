//! Emails that never arrived: the supplier says which, and an administrator sees them on a page of their own.

use std::collections::BTreeMap;
use std::time::{Duration, SystemTime};

use componentor_email::{Call, ReportError, Sender, Why};
use componentor_plugin_sdk::addresses::{Answer, Came};
use componentor_plugin_sdk::pages::{Asked, Button, Cell, Done, Older, Outcome, Page, Part, Row, Table};
use componentor_plugin_sdk::settings::Settings;
use componentor_plugin_sdk::tables::{Changes, col, table};
use componentor_plugin_sdk::{Error, now};
use serde::Deserialize;

use super::{chosen, wait};

const AT_ONCE: u32 = 50;

/// The supplier tells what became of emails. Nothing of it is believed unless it's signed.
pub fn reports(came: Came) -> Result<Answer, Error> {
    let Ok(sender) = chosen(&Settings::read()?) else {
        return Ok(Answer::text(404, "nothing is set up here"));
    };
    let headers: Vec<_> = came
        .headers
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let call = Call {
        headers: &headers,
        body: came.body.as_bytes(),
    };
    let now = SystemTime::UNIX_EPOCH + Duration::from_millis(now()?.try_into()?);
    let failures = match sender.read_report(&call, now) {
        Ok(failures) => failures,
        Err(why) => {
            let status = match why {
                ReportError::NotSupported | ReportError::NotSet => 404,
                ReportError::NotSigned | ReportError::WrongTime => 403,
                ReportError::NotUnderstood => 400,
            };
            return Ok(Answer::text(status, why.to_string()));
        }
    };
    // Others can send through the same account, and theirs are nobody's business here.
    for failure in failures.iter().filter(|failure| failure.message_id.is_some()) {
        let at = i64::try_from(failure.at.saturating_mul(1_000)).unwrap_or(i64::MAX);
        // It can come again. Then it's here already.
        Changes::new()
            .insert("undelivered", |row| {
                row.set("event", short(&failure.event_id))
                    .set("address", short(&failure.address.to_lowercase()))
                    .set("why", name(failure.why))
                    .set("at", at)
            })
            .make()?;
    }
    Ok(Answer::text(200, "thanks"))
}

fn short(text: &str) -> String {
    text.chars().take(250).collect()
}

const fn name(why: Why) -> &'static str {
    match why {
        Why::Address => "address",
        Why::Blocked => "blocked",
        Why::Complaint => "complaint",
        Why::NotSent => "not-sent",
    }
}

#[derive(Deserialize)]
struct Kept {
    id: String,
    address: String,
    why: String,
    at: i64,
}

/// The first is English and the second Norwegian.
struct Words(usize);

impl Words {
    fn of(language: &str) -> Self {
        Self(usize::from(matches!(
            language.split('-').next(),
            Some("nb" | "nn" | "no")
        )))
    }

    fn say(&self, both: [&'static str; 2]) -> &'static str {
        both[self.0]
    }

    fn why(&self, why: &str) -> &'static str {
        self.say(match why {
            "address" => [
                "The address doesn’t exist, or takes no email",
                "Adressen finnes ikke, eller tar ikke imot e-post",
            ],
            "blocked" => ["Their mail server said no", "E-postserveren deres sa nei"],
            "complaint" => [
                "They have marked an email as spam",
                "Mottakeren har merket en e-post som søppelpost",
            ],
            _ => ["It wasn’t sent", "Den ble ikke sendt"],
        })
    }
}

pub fn show(asked: Asked) -> Result<Page, Error> {
    let words = Words::of(&asked.language);
    let sender = chosen(&Settings::read()?).ok();
    let reports = sender
        .as_ref()
        .is_some_and(|sender| sender.abilities().reports_failures);
    let forgets = sender.as_ref().is_some_and(|sender| sender.abilities().forgets);
    let from: u32 = asked
        .query
        .get("after")
        .and_then(|after| after.parse().ok())
        .unwrap_or_default();
    let rows = table("undelivered")
        .sort_down("at")
        .sort_down("id")
        .skip(from)
        .limit(AT_ONCE + 1);
    let mut rows: Vec<Kept> = rows.get()?;
    let has_older = rows.len() > AT_ONCE as usize;
    rows.truncate(AT_ONCE as usize);
    let says = if !reports {
        [
            "Nobody tells the site about these now. SendGrid can: put its verification key in the settings of the plugin, and give SendGrid the address that stands there.",
            "Ingen forteller nettstedet om disse nå. SendGrid kan det: legg verifiseringsnøkkelen i innstillingene for utvidelsen, og gi SendGrid adressen som står der.",
        ]
    } else if forgets {
        [
            "The supplier took these, and they didn’t arrive. Once you know that an address works again, say so here. Then the supplier sends to it again.",
            "Leverandøren tok imot disse, og de kom ikke frem. Når du vet at en adresse virker igjen, si fra her. Da sender leverandøren til den igjen.",
        ]
    } else {
        [
            "The supplier took these, and they didn’t arrive. It may send nothing more to an address until you take it off their lists.",
            "Leverandøren tok imot disse, og de kom ikke frem. Den sender kanskje ikke mer til en adresse før du fjerner den fra listene deres.",
        ]
    };
    let again = words.say(["It works again", "Den virker igjen"]);
    let row = |one: &Kept| Row {
        cells: vec![
            one.address.clone().into(),
            words.why(&one.why).into(),
            Cell::Time { time: one.at },
        ],
        opens: None,
        buttons: vec![Button {
            text: if forgets {
                again
            } else {
                words.say(["Remove from this list", "Fjern fra denne listen"])
            }
            .to_owned(),
            action: "forget".to_owned(),
            row: Some(one.id.clone()),
            confirm: None,
        }],
    };
    let table = Table {
        name: words.say(["Not delivered", "Ikke levert"]).to_owned(),
        columns: [["To", "Til"], ["Why", "Hvorfor"], ["When", "Når"]]
            .map(|both| words.say(both).to_owned())
            .to_vec(),
        rows: rows.iter().map(row).collect(),
        empty: words.say(["There are none.", "Det er ingen."]).to_owned(),
        older: has_older.then(|| Older {
            text: words.say(["Older ones", "Eldre"]).to_owned(),
            after: (from + AT_ONCE).to_string(),
        }),
        ..Table::default()
    };
    Ok(Page::new()
        .with(Part::Text(words.say(says).to_owned()))
        .with(Part::Table(table)))
}

/// Somebody says that an address works again.
pub fn forget(done: Done) -> Result<Outcome, Error> {
    let words = Words::of(&done.language);
    let row = match done.row {
        Some(id) => table("undelivered").filter(col("id").is(id)).first::<Kept>()?,
        None => None,
    };
    let Some(row) = row else {
        return Ok(Outcome::problem(
            words.say(["It isn’t there any more.", "Den er ikke der lenger."]),
        ));
    };
    let sender = chosen(&Settings::read()?)
        .ok()
        .filter(|sender: &Sender| sender.abilities().forgets);
    if let Some(sender) = sender
        && let Err(later) = wait(sender.forget(&row.address))?
    {
        let says = words.say([
            "The supplier didn’t do it, so it’s still here:",
            "Leverandøren gjorde det ikke, så den står her fortsatt:",
        ]);
        return Ok(Outcome::problem(format!("{says} {}", later.reason)));
    }
    Changes::new()
        .delete(table("undelivered").filter(col("address").is(row.address)))
        .make()?;
    Ok(Outcome {
        goes_to: Some(BTreeMap::new()),
        ..Outcome::said(words.say(["It’s off the list.", "Den er fjernet fra listen."]))
    })
}
