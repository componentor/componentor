//! What an owner can choose for a plugin (record 0018, Decisions 22, 23 and 40). The site draws the form and keeps the values.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::manifest::{LONGEST_NAME, LONGEST_TEXT, WrittenText, is_key, line, text, wrong};
use crate::{Permission, Text, Wrong};

const MOST_SETTINGS: usize = 50;
const MOST_CHOICES: usize = 50;
/// No honest setting is near this long, in bytes.
const LONGEST_VALUE: usize = 4_000;

/// One thing to choose or to type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setting {
    pub key: String,
    pub label: Text,
    pub help: Option<Text>,
    pub kind: SettingKind,
    pub required: bool,
    /// What counts until somebody chooses.
    pub default: Option<String>,
    /// It only counts when this earlier choice has this value.
    pub when: Option<(String, String)>,
    /// Where the site may send a secret. Each is a permission of the plugin.
    pub belongs_to: Vec<Permission>,
    /// Whether the site checks signatures with it. It's never sent anywhere for that.
    pub checks: bool,
    /// What a secret can begin with, for one that must be of a certain kind, such as a key for trying something out. Any at all
    /// when there's nothing here.
    pub begins_with: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingKind {
    Text,
    /// Kept encrypted, never shown again, and not given to the plugin.
    Secret,
    Number,
    /// `yes` or `no`.
    Switch,
    /// A page of the site, by the id that its languages have in common. The site says where it is.
    Page,
    /// One of these, each with its name.
    Choice(Vec<(String, Text)>),
}

/// Why a value can't be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WrongValue {
    Missing,
    NotAChoice,
    NotANumber,
    NotValid,
    /// A secret that begins with something else than it should.
    NotThisKind,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Written {
    key: String,
    label: WrittenText,
    help: Option<WrittenText>,
    kind: String,
    #[serde(default)]
    choices: Vec<WrittenChoice>,
    #[serde(default)]
    required: bool,
    default: Option<String>,
    #[serde(default)]
    when: BTreeMap<String, String>,
    #[serde(default, rename = "for")]
    belongs_to: Vec<String>,
    #[serde(default)]
    checks: bool,
    #[serde(default)]
    begins_with: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenChoice {
    value: String,
    label: WrittenText,
}

impl Setting {
    /// The value as it's kept, or nothing when it's empty and may be.
    ///
    /// # Errors
    ///
    /// Fails when it can't be used. A missing one only counts when the setting does, which [`Setting::counts`] says.
    pub fn check(&self, value: &str) -> Result<Option<String>, WrongValue> {
        // A copied key often brings a space or a line break along.
        let value = value.trim();
        if value.is_empty() {
            return match (self.required, &self.kind) {
                (true, _) if self.default.is_none() => Err(WrongValue::Missing),
                _ => Ok(None),
            };
        }
        if value.len() > LONGEST_VALUE || value.chars().any(char::is_control) {
            return Err(WrongValue::NotValid);
        }
        let begins = |start: &String| value.starts_with(start.as_str());
        if !self.begins_with.is_empty() && !self.begins_with.iter().any(begins) {
            return Err(WrongValue::NotThisKind);
        }
        match &self.kind {
            SettingKind::Choice(choices) if !choices.iter().any(|(one, _)| one == value) => Err(WrongValue::NotAChoice),
            SettingKind::Switch if !matches!(value, "yes" | "no") => Err(WrongValue::NotAChoice),
            SettingKind::Number if value.parse::<i64>().is_err() => Err(WrongValue::NotANumber),
            _ => Ok(Some(value.to_owned())),
        }
    }

    /// Whether it means anything with these other values.
    #[must_use]
    pub fn counts(&self, others: &BTreeMap<String, String>) -> bool {
        let when = self.when.as_ref();
        when.is_none_or(|(key, value)| others.get(key) == Some(value))
    }

    #[must_use]
    pub fn is_secret(&self) -> bool {
        self.kind == SettingKind::Secret
    }

    fn read(written: Written, before: &[Self], permissions: &[Permission]) -> Result<Self, Wrong> {
        let key = written.key;
        let no = |why: &str| wrong(format!("the setting `{}` {why}", key.escape_debug()));
        if !is_key(&key) || before.iter().any(|other| other.key == key) {
            return Err(no("must have a name of its own, with only small letters, digits and _"));
        }
        let kind = match written.kind.as_str() {
            "text" => SettingKind::Text,
            "secret" => SettingKind::Secret,
            "number" => SettingKind::Number,
            "switch" => SettingKind::Switch,
            "page" => SettingKind::Page,
            "choice" => {
                let choices = written.choices.into_iter().map(|WrittenChoice { value, label }| {
                    line("value", &value, LONGEST_NAME)?;
                    Ok((value, text("label", label, LONGEST_NAME)?))
                });
                SettingKind::Choice(choices.collect::<Result<_, Wrong>>()?)
            }
            kind => return Err(Wrong::Newer(format!("a setting of the kind `{kind}`"))),
        };
        if matches!(&kind, SettingKind::Choice(choices) if !(1..=MOST_CHOICES).contains(&choices.len())) {
            return Err(no("needs its `choices`"));
        }
        let mut when = written.when.into_iter();
        let (when, more) = (when.next(), when.next());
        if let Some((key, value)) = &when {
            let choice = before.iter().find(|other| other.key == *key).map(|other| &other.kind);
            let is_one = matches!(choice, Some(SettingKind::Choice(all)) if all.iter().any(|(one, _)| one == value));
            if !is_one || more.is_some() {
                return Err(no("has a `when` that isn't one choice before it"));
            }
        }
        let belongs_to = written.belongs_to.iter().map(|one| one.parse().map_err(Wrong::Newer));
        let belongs_to: Vec<Permission> = belongs_to.collect::<Result<_, _>>()?;
        let is_secret = kind == SettingKind::Secret;
        let may_read = permissions.contains(&Permission::ReadSecret(key.clone()));
        if is_secret && belongs_to.is_empty() && !may_read && !written.checks {
            return Err(no("is a secret, and must say what it's `for`"));
        }
        if !is_secret && (written.checks || !written.begins_with.is_empty()) {
            return Err(no("isn't a secret, so it has no `checks` and no `begins_with`"));
        }
        if written.begins_with.len() > MOST_CHOICES {
            return Err(no("has too much in `begins_with`"));
        }
        for start in &written.begins_with {
            line("begins_with", start, LONGEST_NAME)?;
        }
        let leads = |one: &Permission| {
            matches!(
                one,
                Permission::Network(_) | Permission::MailServer(_) | Permission::Webhook(_)
            )
        };
        if !(is_secret || belongs_to.is_empty())
            || !belongs_to.iter().all(|one| leads(one) && permissions.contains(one))
        {
            return Err(no(
                "can only be a secret `for` places that the plugin has a permission for",
            ));
        }
        let setting = Self {
            label: text("label", written.label, LONGEST_NAME)?,
            help: written.help.map(|help| text("help", help, LONGEST_TEXT)).transpose()?,
            required: written.required,
            default: None,
            kind,
            when,
            belongs_to,
            checks: written.checks,
            begins_with: written.begins_with,
            key: key.clone(),
        };
        let default = match &written.default {
            Some(_) if setting.kind == SettingKind::Page => {
                return Err(no("is a page of the site, and can't have a `default`"));
            }
            Some(_) if is_secret => return Err(no("is a secret, and can't have a `default`")),
            Some(default) => setting
                .check(default)
                .map_err(|_| no("has a `default` that isn't one of its values"))?,
            None => None,
        };
        Ok(Self { default, ..setting })
    }
}

pub(crate) fn read(written: Vec<Written>, permissions: &[Permission]) -> Result<Vec<Setting>, Wrong> {
    if written.len() > MOST_SETTINGS {
        return Err(wrong("it has too many settings"));
    }
    let mut settings = Vec::new();
    for one in written {
        let one = Setting::read(one, &settings, permissions)?;
        settings.push(one);
    }
    for permission in permissions {
        let (key, needs_secret) = match permission {
            Permission::MailServer(key) | Permission::SendEmail(key) | Permission::Webhook(key) => (key, false),
            Permission::ReadSecret(key) => (key, true),
            _ => continue,
        };
        let setting = settings.iter().find(|one| one.key == *key);
        let kind = setting.map(|one| &one.kind);
        // Only the owner says who gets something.
        if matches!(permission, Permission::SendEmail(_) | Permission::Webhook(_))
            && setting.is_some_and(|one| one.default.is_some())
        {
            return Err(wrong(format!("the setting for `{permission}` can't have a `default`")));
        }
        let fits = if needs_secret {
            SettingKind::Secret
        } else {
            SettingKind::Text
        };
        if kind != Some(&fits) {
            return Err(wrong(format!(
                "`{permission}` needs a setting of that name, of the right kind"
            )));
        }
    }
    Ok(settings)
}
