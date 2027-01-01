//! What plugins tell other systems (record 0019, Decision 29): only at addresses that an administrator has typed in the settings of
//! the plugin, never inside the site's own network, and signed by the site when there is a secret for it.

use std::time::Duration;

use aws_lc_rs::hmac;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use componentor_plugin_package::Permission;
use componentor_plugin_sdk::network::NoAnswer;
use componentor_plugin_sdk::webhooks::{Message, Sent};
use laravel::http::Method;
use laravel::http::client::PendingRequest;
use serde_json::Value;

use super::questions::Answers;
use super::settings::Given;
use crate::outside::{self, Outside};

const IN_TIME: Duration = Duration::from_secs(10);
pub(super) const MOST: usize = 10;
pub(super) const LONGEST_ADDRESS: usize = 2_000;
/// In bytes.
const LONGEST: usize = 512 * 1024;

pub(super) async fn send(call: &Answers, message: Message) -> laravel::Result<Result<Value, String>> {
    let permission = Permission::Webhook(message.to.clone());
    if let Err(no) = call.check(&permission) {
        return Ok(Err(no));
    }
    let is_a_word = |text: &str| (1..=191).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_graphic());
    if !is_a_word(&message.topic) || !is_a_word(&message.id) {
        return Ok(Err(
            "`topic` and `id` have 1 to 191 letters, digits and signs".to_owned()
        ));
    }
    let body = message.body.to_string();
    if body.len() > LONGEST {
        return Ok(Err(format!("`body` can have {LONGEST} bytes")));
    }
    let kept = call.settings().await?;
    let now = kept.now(&call.manifest);
    let is_given = |key: &str| {
        let setting = call.manifest.settings.iter().find(|one| one.key == key);
        setting.is_none_or(|one| one.counts(&now) && kept.given(one, &now) == Given::Yes)
    };
    let signature = match &message.secret {
        // When nobody has typed the secret, it goes without a signature.
        Some(key) if is_given(key) => match kept.secret(&call.manifest, key, Some(&permission.to_string())) {
            Ok(secret) => {
                let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
                Some(STANDARD.encode(hmac::sign(&key, body.as_bytes())))
            }
            Err(no) => return Ok(Err(no)),
        },
        _ => None,
    };
    let all = now
        .get(&message.to)
        .map(String::as_str)
        .unwrap_or_default()
        .split_whitespace();
    let all: Vec<&str> = all
        .filter(|one| message.only.as_ref().is_none_or(|only| only == one))
        .take(MOST)
        .collect();
    if call.is_a_try {
        return Ok(Ok(Value::Array(Vec::new())));
    }
    let outside = laravel::resolve::<Outside>().await?;
    let tell = async |address: &str| {
        let status = match outside::address(address, LONGEST_ADDRESS) {
            Some(url) => {
                let with = |asked: PendingRequest| {
                    let asked = asked
                        .body(body.clone(), "application/json")
                        .header("x-webhook-topic", &message.topic)
                        .header("x-webhook-id", &message.id);
                    match &signature {
                        Some(signature) => asked.header("x-webhook-signature", signature),
                        None => asked,
                    }
                };
                let answer = outside.send(Method::POST, &url, IN_TIME, with).await;
                answer.map(|answer| answer.status().as_u16()).map_err(NoAnswer::from)
            }
            None => Err(NoAnswer::Unreachable),
        };
        Sent {
            address: address.to_owned(),
            status,
        }
    };
    let sent = futures_util::future::join_all(all.into_iter().map(tell)).await;
    Ok(Ok(serde_json::to_value(sent)?))
}
