//! Tell other systems about something, at the addresses that the owner of the site has typed in one of the plugin's settings.
//!
//! ```json
//! "permissions": ["webhook:tell"],
//! "settings": [
//!   { "key": "tell", "label": "Tell these addresses about each order", "kind": "text" },
//!   { "key": "tell_key", "label": "Secret", "kind": "secret", "for": ["webhook:tell"] }
//! ]
//! ```
//!
//! ```no_run
//! use componentor_plugin_sdk::webhooks::Message;
//! use serde_json::json;
//!
//! # fn tell(id: &str) -> Result<(), componentor_plugin_sdk::Error> {
//! for sent in Message::new("tell", "order.created", id, json!({ "total": 4900 })).signed_with("tell_key").send()? {
//!     if !sent.has_arrived() { /* write it down, and try sent.address again at a set time, with the same id */ }
//! }
//! # Ok(()) }
//! ```
//!
//! - **The site sends it,** with `POST` as JSON, over HTTPS, and only to servers on the internet. There can be 10 addresses, with
//!   spaces between them.
//! - **The headers** are `x-webhook-topic`, `x-webhook-id`, and with a secret `x-webhook-signature`: the HMAC with SHA-256 of the
//!   body, in Base64. So whoever gets it can see that it's from this site. The plugin never sees the secret.
//! - **The plugin only learns the status.** What the other end says is nobody's to read.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::network::NoAnswer;
use crate::{Error, ask};

/// What to tell.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    /// The setting with the addresses.
    pub to: String,
    /// Only to this one of them.
    #[serde(default)]
    pub only: Option<String>,
    /// What has happened, such as `order.created`.
    pub topic: String,
    /// The same when it's sent again, so that whoever gets it does nothing twice.
    pub id: String,
    pub body: Value,
    /// The setting with a secret that both sides know.
    #[serde(default)]
    pub secret: Option<String>,
}

/// What came of it at one address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent {
    pub address: String,
    pub status: Result<u16, NoAnswer>,
}

impl Sent {
    /// Whether the other end has said that it's fine.
    #[must_use]
    pub const fn has_arrived(&self) -> bool {
        matches!(self.status, Ok(200..=299))
    }
}

impl Message {
    #[must_use]
    pub fn new(to: &str, topic: &str, id: &str, body: Value) -> Self {
        Self {
            to: to.to_owned(),
            only: None,
            topic: topic.to_owned(),
            id: id.to_owned(),
            body,
            secret: None,
        }
    }

    /// The site signs it with the secret in this setting, when somebody has typed one.
    #[must_use]
    pub fn signed_with(mut self, setting: &str) -> Self {
        self.secret = Some(setting.to_owned());
        self
    }

    /// Only to this address, which must still be in the setting.
    #[must_use]
    pub fn only_to(mut self, address: &str) -> Self {
        self.only = Some(address.to_owned());
        self
    }

    /// Send it to all of them at once, and wait for what they say. Nobody has typed an address when the list is empty.
    ///
    /// # Errors
    ///
    /// When the plugin may not.
    pub fn send(&self) -> Result<Vec<Sent>, Error> {
        ask(&json!({ "ask": "webhook", "message": self }))
    }
}
