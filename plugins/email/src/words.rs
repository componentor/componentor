//! Texts with a key somewhere in them.
//!
//! In a program, the key is here. In the plugin sandbox it isn't: a [`Secret`] only has the name of its setting, and the site
//! puts the key in (record 0018, Decision 23). So a supplier says where a key goes, and never looks into it.

use crate::Secret;

#[derive(Debug, Clone)]
enum Part {
    Text(String),
    Secret(Secret),
    Base64(Words),
}

/// A text that can have a key or a password in it.
#[derive(Debug, Clone, Default)]
pub struct Words(Vec<Part>);

impl From<&str> for Words {
    fn from(text: &str) -> Self {
        Self(vec![Part::Text(text.to_owned())])
    }
}

impl From<String> for Words {
    fn from(text: String) -> Self {
        Self(vec![Part::Text(text)])
    }
}

impl From<&String> for Words {
    fn from(text: &String) -> Self {
        text.as_str().into()
    }
}

impl From<&Secret> for Words {
    fn from(secret: &Secret) -> Self {
        Self(vec![Part::Secret(secret.clone())])
    }
}

impl Words {
    /// These, and then more.
    #[must_use]
    pub fn and(mut self, more: impl Into<Self>) -> Self {
        self.0.extend(more.into().0);
        self
    }

    /// These, and then others in Base64.
    #[must_use]
    pub fn and_in_base64(mut self, more: impl Into<Self>) -> Self {
        self.0.push(Part::Base64(more.into()));
        self
    }
}

#[cfg(not(target_family = "wasm"))]
impl Words {
    /// All of it, to send to the supplier and to nobody else.
    pub(crate) fn expose(&self) -> zeroize::Zeroizing<String> {
        use base64::Engine as _;
        use base64::engine::general_purpose::STANDARD;

        let mut all = zeroize::Zeroizing::new(String::new());
        for part in &self.0 {
            match part {
                Part::Text(text) => all.push_str(text),
                Part::Secret(secret) => all.push_str(secret.expose()),
                Part::Base64(words) => all.push_str(&zeroize::Zeroizing::new(STANDARD.encode(words.expose().as_str()))),
            }
        }
        all
    }
}

#[cfg(target_family = "wasm")]
impl Words {
    pub(crate) fn into_site(self) -> componentor_plugin_sdk::network::Words {
        use componentor_plugin_sdk::network::{base64, secret};

        let parts = self.0.into_iter().map(|part| match part {
            Part::Text(text) => text.into(),
            Part::Secret(name) => secret(name.expose()),
            Part::Base64(words) => base64(words.into_site()),
        });
        componentor_plugin_sdk::network::Words(parts.collect())
    }

    /// The site refuses keys that have one.
    pub(crate) fn has_line_break(&self) -> bool {
        self.0
            .iter()
            .any(|part| matches!(part, Part::Text(text) if text.contains(['\r', '\n', '\0'])))
    }
}
