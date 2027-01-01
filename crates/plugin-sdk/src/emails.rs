//! Emails, to the owner of the site and to people whom the plugin has in a table of its own.
//!
//! | Permission | Who gets it |
//! |---|---|
//! | `send-email:<setting>` | [the owner](send), at the address in one of the plugin's settings |
//! | `email-people:<table>` | [a person](send_to) in one of the plugin's tables, such as whoever has bought something |
//!
//! A plugin that sends emails must be there too. The site keeps the email and tries again when it can't be sent right away.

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

/// An email to somebody whom the plugin has in a table.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToPerson {
    pub table: String,
    /// The id of the row about them. The site reads the address there, so a plugin has to keep it before it can write to it.
    pub row: String,
    /// The column with their address. It's one that says `"person": true` in `plugin.json`.
    pub column: String,
    /// On one line.
    pub subject: String,
    /// Only text. The site says below it which site it's from.
    pub text: String,
}

/// Whether there is an address in the row, and the site can send emails now. When it can't, nothing is sent later either.
///
/// # Errors
///
/// When the plugin may not, there's no such row, or it has sent too many within an hour.
pub fn send_to(letter: &ToPerson) -> Result<bool, Error> {
    ask(&json!({ "ask": "email-to-person", "letter": letter }))
}
