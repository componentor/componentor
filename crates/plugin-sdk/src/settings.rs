//! What the owner has chosen for the plugin.
//!
//! `plugin.json` lists the settings, and the site makes a page of them and keeps the values:
//!
//! ```json
//! "settings": [
//!   { "key": "size", "label": "Size", "kind": "number", "default": "10" },
//!   { "key": "key", "label": "API key", "kind": "secret", "for": ["network:api.example.com"] }
//! ]
//! ```
//!
//! The kinds are `text`, `secret`, `number`, `switch`, `choice` and `page`. [`pages`] says where a page is. A plugin never gets a
//! secret. It writes in a [request](crate::network) where one goes, and the site puts it in.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{Error, ask};

/// The settings as they are now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// Those that aren't secret and aren't empty. All of them are texts, and a switch is `yes` or `no`.
    pub values: BTreeMap<String, String>,
    /// The names of the secrets that somebody has typed.
    pub secrets: BTreeSet<String>,
}

impl Settings {
    /// Ask the site for them.
    ///
    /// # Errors
    ///
    /// When the site can't answer.
    pub fn read() -> Result<Self, Error> {
        ask(&json!({ "ask": "settings" }))
    }

    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    #[must_use]
    pub fn number(&self, key: &str) -> Option<i64> {
        self.get(key)?.parse().ok()
    }

    #[must_use]
    pub fn is_on(&self, key: &str) -> bool {
        self.get(key) == Some("yes")
    }

    #[must_use]
    pub fn has_secret(&self, key: &str) -> bool {
        self.secrets.contains(key)
    }
}

/// Where the pages are that the owner has chosen in settings of the kind `page`, such as `/terms`, by the names of the settings.
/// It's the page in this language if there is one, and otherwise in the main language of the site. One that visitors can't open
/// isn't there.
///
/// # Errors
///
/// When the site can't answer.
pub fn pages(language: &str) -> Result<BTreeMap<String, String>, Error> {
    ask(&json!({ "ask": "pages", "language": language }))
}

/// A secret itself, such as to sign something with it. This needs the permission `read-secret:<key>`. Using one in a
/// request doesn't.
///
/// # Errors
///
/// When the plugin may not, or nobody has typed it.
pub fn read_secret(key: &str) -> Result<String, Error> {
    ask(&json!({ "ask": "secret", "key": key }))
}
