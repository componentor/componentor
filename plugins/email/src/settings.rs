//! The settings of a supplier.

use std::collections::BTreeMap;
use std::fmt;

use zeroize::Zeroizing;

/// No setting of any supplier is near this long.
const LONGEST: usize = 2000;

/// A key or password. It never prints itself, and is wiped from memory when it's no longer used. In the plugin sandbox it's
/// only the name of the setting.
#[derive(Clone)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(Zeroizing::new(value.into()))
    }

    /// The key itself, to give to the supplier and nobody else.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret")
    }
}

/// One setting of a supplier, as the page with settings shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Setting {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    pub required: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    /// Kept encrypted, and never shown again.
    Secret,
    /// One of these. The first is used when nothing is chosen.
    Choice(&'static [&'static str]),
}

/// The settings of the chosen supplier, checked.
#[derive(Clone)]
pub struct Settings(BTreeMap<&'static str, Value>);

#[derive(Clone)]
enum Value {
    Plain(String),
    Secret(Secret),
}

impl Settings {
    /// Check the values against what a supplier asks for.
    ///
    /// # Errors
    ///
    /// Fails with the first setting that is unknown, missing or wrong.
    pub fn check(known: &'static [Setting], values: &BTreeMap<String, String>) -> Result<Self, SettingsError> {
        if let Some(key) = values
            .keys()
            .find(|key| known.iter().all(|setting| setting.key != **key))
        {
            return Err(SettingsError::new(key, Wrong::Unknown));
        }
        let mut checked = BTreeMap::new();
        for setting in known {
            // A copied key often brings a line break along.
            let value = values.get(setting.key).map_or("", |value| value.trim());
            let value = match setting.kind {
                Kind::Choice(choices) if value.is_empty() => choices[0],
                Kind::Choice(choices) if !choices.contains(&value) => {
                    return Err(SettingsError::new(setting.key, Wrong::NotAChoice));
                }
                _ => value,
            };
            if value.is_empty() {
                if setting.required {
                    return Err(SettingsError::new(setting.key, Wrong::Missing));
                }
                continue;
            }
            if value.len() > LONGEST || value.chars().any(char::is_control) {
                return Err(SettingsError::new(setting.key, Wrong::NotValid));
            }
            let value = match setting.kind {
                Kind::Secret => Value::Secret(Secret::new(value)),
                Kind::Text | Kind::Choice(_) => Value::Plain(value.to_owned()),
            };
            checked.insert(setting.key, value);
        }
        Ok(Self(checked))
    }

    /// A setting that isn't secret. `None` when it's empty.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        match self.0.get(key)? {
            Value::Plain(value) => Some(value),
            Value::Secret(_) => None,
        }
    }

    /// A secret setting. `None` when it's empty.
    #[must_use]
    pub fn secret(&self, key: &str) -> Option<&Secret> {
        match self.0.get(key)? {
            Value::Secret(secret) => Some(secret),
            Value::Plain(_) => None,
        }
    }
}

impl fmt::Debug for Settings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut map = f.debug_map();
        for (key, value) in &self.0 {
            match value {
                Value::Plain(value) => map.entry(key, value),
                Value::Secret(secret) => map.entry(key, secret),
            };
        }
        map.finish()
    }
}

/// Which setting is wrong, and how. It never has the value in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsError {
    pub setting: String,
    pub wrong: Wrong,
}

impl SettingsError {
    #[must_use]
    pub fn new(setting: &str, wrong: Wrong) -> Self {
        Self {
            setting: setting.to_owned(),
            wrong,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrong {
    Unknown,
    Missing,
    NotAChoice,
    NotValid,
    /// It would send without TLS, which only development on the same computer may do.
    NotSecure,
    /// This computer has no list of certificates to trust.
    NoCertificates,
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self.wrong {
            Wrong::Unknown => "isn't known",
            Wrong::Missing => "is missing",
            Wrong::NotAChoice => "isn't one of the choices",
            Wrong::NotValid => "isn't valid",
            Wrong::NotSecure => "must be a secure connection",
            Wrong::NoCertificates => "can't be reached safely, because this computer has no certificates to trust",
        };
        write!(f, "the email setting `{}` {what}", self.setting.escape_debug())
    }
}

impl std::error::Error for SettingsError {}
