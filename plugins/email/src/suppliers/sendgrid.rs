//! `SendGrid`, over its Web API v3.
//!
//! Read on 2026-12-23, all under <https://www.twilio.com/docs/sendgrid/>:
//!
//! - Sending: `api-reference/mail-send/mail-send`, and `errors` and `limitations` next to it.
//! - Answers: `api-reference/how-to-use-the-sendgrid-v3-api/responses` and `rate-limits`.
//! - Failed deliveries: `for-developers/tracking-events/event`, `getting-started-event-webhook-security-features`,
//!   `getting-started-event-webhook` and `twilio-sendgrid-event-webhook-overview`. That the key is an ordinary
//!   public key in Base64 is only in the code of their library `sendgrid-python`.
//! - Its lists: `api-reference/bounces-api/delete-a-bounce`, and the same for blocks, spam reports and invalid emails.
//! - What a key may do: `api-reference/api-key-permissions`.

use std::time::{Duration, SystemTime};

use async_trait::async_trait;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1, UnparsedPublicKey};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::report::is_recent;
use crate::{
    Abilities, Address, Call, Checked, Context, Failure, Host, Kind, Later, Method, Outcome, Problem, Reason,
    ReportError, Request, Response, Secret, Setting, Settings, SettingsError, Supplier, Why, Wrong,
};

/// The second one keeps the data in the EU.
const HOSTS: &[&str] = &["api.sendgrid.com", "api.eu.sendgrid.com"];
/// The lists that hold an address we wrote to. The one of people who unsubscribed isn't here: we never offer that, so
/// nobody comes on it through us.
const LISTS: [&str; 4] = ["bounces", "blocks", "invalid_emails", "spam_reports"];
/// Sent along with each email, and given back with each report.
const OUR_ID: &str = "componentor_message";
/// Waiting longer than this for a limit on requests makes no sense.
const LONGEST_WAIT: Duration = Duration::from_hours(24);

#[derive(Debug, Clone, Copy)]
pub struct SendGrid;

#[async_trait]
impl Supplier for SendGrid {
    fn slug(&self) -> &'static str {
        "sendgrid"
    }

    fn name(&self) -> &'static str {
        "SendGrid"
    }

    fn settings(&self) -> &'static [Setting] {
        const {
            &[
                Setting {
                    key: "host",
                    label: "Server",
                    kind: Kind::Choice(HOSTS),
                    required: true,
                },
                Setting {
                    key: "key",
                    label: "API key that may only send email",
                    kind: Kind::Secret,
                    required: true,
                },
                Setting {
                    key: "webhook_key",
                    label: "Verification key of the event webhook",
                    kind: Kind::Text,
                    required: false,
                },
                Setting {
                    key: "suppression_key",
                    label: "API key that may only delete suppressions",
                    kind: Kind::Secret,
                    required: false,
                },
            ]
        }
    }

    fn check(&self, settings: &Settings, _: bool) -> Result<(), SettingsError> {
        // The keys go in a header.
        for key in ["key", "suppression_key"] {
            let value = settings.secret(key).map_or("", Secret::expose);
            if !value.bytes().all(|byte| byte.is_ascii_graphic()) {
                return Err(SettingsError::new(key, Wrong::NotValid));
            }
        }
        match settings.get("webhook_key").map(public_key) {
            Some(None) => Err(SettingsError::new("webhook_key", Wrong::NotValid)),
            _ => Ok(()),
        }
    }

    fn hosts(&self, settings: &Settings) -> Vec<Host> {
        vec![Host::https(host(settings))]
    }

    fn abilities(&self, settings: &Settings) -> Abilities {
        Abilities {
            delivers: true,
            reports_failures: settings.get("webhook_key").is_some(),
            forgets: settings.secret("suppression_key").is_some(),
            skips_repeats: false,
        }
    }

    async fn send(&self, context: &Context<'_>, message: &Checked) -> Outcome {
        let request = Request {
            method: Method::Post,
            host: host(context.settings),
            path: &["v3", "mail", "send"],
            headers: bearer(context.settings.secret("key")),
            json: Some(body(message)),
        };
        match context.network.request(request).await {
            Ok(response) => outcome(response).await,
            Err(error) => Outcome::TryAgain {
                after: None,
                maybe_sent: error.may_have_arrived(),
                reason: error.into(),
            },
        }
    }

    fn read_report(&self, settings: &Settings, call: &Call<'_>, now: SystemTime) -> Result<Vec<Failure>, ReportError> {
        let key = settings
            .get("webhook_key")
            .and_then(public_key)
            .ok_or(ReportError::NotSet)?;
        let time = call
            .header("X-Twilio-Email-Event-Webhook-Timestamp")
            .ok_or(ReportError::NotSigned)?;
        let signature = call
            .header("X-Twilio-Email-Event-Webhook-Signature")
            .and_then(|signature| STANDARD.decode(signature).ok())
            .ok_or(ReportError::NotSigned)?;
        let signed = [time.as_bytes(), call.body].concat();
        key.verify(&signed, &signature).map_err(|_| ReportError::NotSigned)?;
        // Plain digits only: they run into the body, which must not lend them any.
        let time = time
            .bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| time.parse().ok())
            .flatten()
            .ok_or(ReportError::WrongTime)?;
        if !is_recent(time, now) {
            return Err(ReportError::WrongTime);
        }
        let events: Vec<Value> = serde_json::from_slice(call.body).map_err(|_| ReportError::NotUnderstood)?;
        Ok(events.into_iter().filter_map(failure).collect())
    }

    async fn forget(&self, context: &Context<'_>, address: &str) -> Result<(), Later> {
        let key = context.settings.secret("suppression_key").ok_or(Problem::NotSet)?;
        for list in LISTS {
            let request = Request {
                method: Method::Delete,
                host: host(context.settings),
                path: &["v3", "suppression", list, address],
                headers: bearer(Some(key)),
                json: None,
            };
            let response = context.network.request(request).await?;
            // Their pages don't say what comes when the address isn't on the list. Gone is gone.
            if !matches!(response.status(), 200..=299 | 404) {
                return Err(Later {
                    after: wait(&response, SystemTime::now()),
                    reason: reason(response.status()),
                });
            }
        }
        Ok(())
    }
}

fn host(settings: &Settings) -> &str {
    settings.get("host").unwrap_or(HOSTS[0])
}

fn bearer(key: Option<&Secret>) -> Vec<(&'static str, Secret)> {
    let key = key.map_or("", Secret::expose);
    vec![("authorization", Secret::new(format!("Bearer {key}")))]
}

fn body(message: &Checked) -> Value {
    let address = |address: &Address| match &address.name {
        Some(name) => json!({ "email": address.email, "name": name }),
        None => json!({ "email": address.email }),
    };
    // The text must come before the HTML.
    let mut content = vec![json!({ "type": "text/plain", "value": message.text })];
    if let Some(html) = &message.html {
        content.push(json!({ "type": "text/html", "value": html }));
    }
    let mut body = json!({
        "personalizations": [{ "to": [address(&message.to)] }],
        "from": address(&message.from),
        "subject": message.subject,
        "content": content,
        "custom_args": { OUR_ID: message.id },
        // Said each time, so that the settings of the account don't matter (record 0007, Decision 5).
        "tracking_settings": {
            "click_tracking": { "enable": false, "enable_text": false },
            "open_tracking": { "enable": false },
            "subscription_tracking": { "enable": false },
            "ganalytics": { "enable": false },
        },
    });
    if let Some(reply_to) = &message.reply_to {
        body["reply_to"] = address(reply_to);
    }
    body
}

async fn outcome(response: Response) -> Outcome {
    let status = response.status();
    let mut reason = reason(status);
    match status {
        202 => {
            let id = response
                .header("x-message-id")
                .filter(|id| (1..=200).contains(&id.len()) && id.bytes().all(|byte| byte.is_ascii_graphic()));
            Outcome::Accepted {
                id: id.map(str::to_owned),
            }
        }
        400 => {
            if is_about_the_address(response).await {
                reason.problem = Problem::Address;
            }
            Outcome::Refused { reason }
        }
        413 => Outcome::Refused { reason },
        // The email is fine, but something else isn't, and that can be put right while it waits.
        _ => Outcome::TryAgain {
            after: wait(&response, SystemTime::now()),
            maybe_sent: matches!(status, 200..=299 | 500..=599),
            reason,
        },
    }
}

fn reason(status: u16) -> Reason {
    let problem = match status {
        400 => Problem::Rejected,
        401 => Problem::Key,
        403 => Problem::NotAllowed,
        413 => Problem::TooLarge,
        429 => Problem::Busy,
        500..=599 => Problem::Supplier,
        _ => Problem::Unexpected,
    };
    Reason {
        problem,
        code: Some(status),
    }
}

/// Whether the only thing wrong is the address of the person who should get it.
async fn is_about_the_address(response: Response) -> bool {
    #[derive(Deserialize)]
    struct Wrong {
        errors: Vec<Error>,
    }
    #[derive(Deserialize)]
    struct Error {
        field: Option<String>,
    }
    let Ok(body) = response.body().await else {
        return false;
    };
    serde_json::from_slice::<Wrong>(&body).is_ok_and(|wrong| {
        !wrong.errors.is_empty()
            && wrong.errors.iter().all(|error| {
                let field = error.field.as_deref().unwrap_or_default();
                field.starts_with("personalizations") && field.ends_with(".email")
            })
    })
}

/// How long to wait, from `Retry-After` in seconds or the time at which their limit starts over.
fn wait(response: &Response, now: SystemTime) -> Option<Duration> {
    let number = |name| response.header(name)?.trim().parse::<u64>().ok();
    let wait = match number("retry-after") {
        Some(seconds) => Duration::from_secs(seconds),
        None if response.status() == 429 => SystemTime::UNIX_EPOCH
            .checked_add(Duration::from_secs(number("x-ratelimit-reset")?))?
            .duration_since(now)
            .ok()?,
        None => return None,
    };
    (wait <= LONGEST_WAIT).then_some(wait)
}

fn public_key(text: &str) -> Option<UnparsedPublicKey<Vec<u8>>> {
    let key = UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, STANDARD.decode(text).ok()?);
    key.parse().is_ok().then_some(key)
}

/// Read one event. `None` for those that aren't about a failure, such as `delivered` and `deferred`.
fn failure(event: Value) -> Option<Failure> {
    let text = |key: &str| event.get(key).and_then(Value::as_str);
    let why = match text("event")? {
        "bounce" if text("type") == Some("blocked") => Why::Blocked,
        "bounce" => Why::Address,
        "dropped" => match text("reason") {
            Some("Bounced Address" | "Invalid") => Why::Address,
            Some("Spam Reporting Address") => Why::Complaint,
            _ => Why::NotSent,
        },
        // Their page writes it in both ways.
        "spamreport" | "spam report" => Why::Complaint,
        _ => return None,
    };
    let (Some(event_id), Some(address)) = (text("sg_event_id"), text("email")) else {
        tracing::warn!("SendGrid reported an email that wasn't delivered, without saying which one");
        return None;
    };
    Some(Failure {
        event_id: event_id.to_owned(),
        message_id: text(OUR_ID).map(str::to_owned),
        address: address.to_owned(),
        why,
        at: event.get("timestamp").and_then(Value::as_u64).unwrap_or_default(),
    })
}
