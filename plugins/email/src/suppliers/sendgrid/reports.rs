//! The calls in which `SendGrid` says which emails weren't delivered. In the plugin sandbox, the site checks the signature.

use std::time::SystemTime;

use serde_json::Value;

use super::OUR_ID;
use crate::report::is_recent;
use crate::{Call, Failure, ReportError, Settings, Why};

/// Whether this can be the key that `SendGrid` shows for its webhook.
pub(super) fn is_key(text: &str) -> bool {
    signatures::is_key(text)
}

pub(super) fn read(settings: &Settings, call: &Call<'_>, now: SystemTime) -> Result<Vec<Failure>, ReportError> {
    let key = settings.get("webhook_key").ok_or(ReportError::NotSet)?;
    let header = |name| call.header(name).ok_or(ReportError::NotSigned);
    let time = header("X-Twilio-Email-Event-Webhook-Timestamp")?;
    let signature = header("X-Twilio-Email-Event-Webhook-Signature")?;
    let signed = [time.as_bytes(), call.body].concat();
    if !signatures::is_signed(key, &signed, signature) {
        return Err(ReportError::NotSigned);
    }
    // Plain digits only: they run into the body, which must not lend them any.
    let is_plain = time.bytes().all(|byte| byte.is_ascii_digit());
    let time = time.parse().ok().filter(|_| is_plain).ok_or(ReportError::WrongTime)?;
    if !is_recent(time, now) {
        return Err(ReportError::WrongTime);
    }
    let events: Vec<Value> = serde_json::from_slice(call.body).map_err(|_| ReportError::NotUnderstood)?;
    Ok(events.into_iter().filter_map(failure).collect())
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

#[cfg(not(target_family = "wasm"))]
mod signatures {
    use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1, UnparsedPublicKey};
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;

    fn public_key(text: &str) -> Option<UnparsedPublicKey<Vec<u8>>> {
        let key = UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, STANDARD.decode(text).ok()?);
        key.parse().is_ok().then_some(key)
    }

    pub fn is_key(text: &str) -> bool {
        public_key(text).is_some()
    }

    pub fn is_signed(key: &str, text: &[u8], signature: &str) -> bool {
        let key = public_key(key).zip(STANDARD.decode(signature).ok());
        key.is_some_and(|(key, signature)| key.verify(text, &signature).is_ok())
    }
}

#[cfg(target_family = "wasm")]
mod signatures {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;

    /// The site says more, when something is signed with it.
    pub fn is_key(text: &str) -> bool {
        STANDARD.decode(text).is_ok_and(|key| key.len() > 64)
    }

    pub fn is_signed(key: &str, text: &[u8], signature: &str) -> bool {
        let text = std::str::from_utf8(text).ok();
        text.is_some_and(|text| componentor_plugin_sdk::signatures::is_signed(key, text, signature).unwrap_or(false))
    }
}
