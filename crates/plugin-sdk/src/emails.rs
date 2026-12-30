//! Emails to the owner of the site, such as that somebody has filled in a form.
//!
//! They go to the address in one of the plugin's settings, so a plugin can never write to anybody else. It needs the
//! permission `send-email:<setting>`, and a plugin that sends emails must be there too. The site keeps the email and tries
//! again when it can't be sent right away.

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{Error, ask};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Letter {
    /// The setting with the address.
    pub to: String,
    /// On one line.
    pub subject: String,
    /// Only text. The site says below it which plugin has sent it.
    pub text: String,
}

/// Whether there is an address in the setting, and the site can send emails now. When it can't, nothing is sent later either.
///
/// # Errors
///
/// When the plugin may not, or has sent too many within an hour.
pub fn send(letter: &Letter) -> Result<bool, Error> {
    ask(&json!({ "ask": "email", "letter": letter }))
}
