use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::manifest::is_key;

/// Something that a plugin can be allowed. There is one for each kind of question that the site answers, and no others:
/// what isn't here can't be asked for.
///
/// The order is that of the page: the sensitive ones first.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Permission {
    /// The names and email addresses of the site's users.
    ReadUsers,
    /// Who is signed in, when they come to one of its addresses.
    ReadVisitor,
    /// The secret in this setting itself, and not only to use it.
    ReadSecret(String),
    /// Connections to the mail server that the owner types in this setting.
    MailServer(String),
    /// Requests over HTTPS to this host.
    Network(String),
    /// Emails to the address that the owner types in this setting.
    SendEmail(String),
    /// Entries of one type that every visitor can read, such as `post`.
    ReadPublished(String),
}

const READ_USERS: &str = "read-users";
const READ_VISITOR: &str = "read-visitor";
const READ_SECRET: &str = "read-secret";
const MAIL_SERVER: &str = "mail-server";
const NETWORK: &str = "network";
const SEND_EMAIL: &str = "send-email";
const READ_PUBLISHED: &str = "read-published";

impl Permission {
    /// Whether it needs a second look: personal data, signing in, payments, and scripts in visitors' browsers.
    #[must_use]
    pub const fn is_sensitive(&self) -> bool {
        match self {
            Self::ReadUsers | Self::ReadVisitor | Self::ReadSecret(_) => true,
            Self::MailServer(_) | Self::Network(_) | Self::SendEmail(_) | Self::ReadPublished(_) => false,
        }
    }

    /// What it's called, without what it's for.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::ReadUsers => READ_USERS,
            Self::ReadVisitor => READ_VISITOR,
            Self::ReadSecret(_) => READ_SECRET,
            Self::MailServer(_) => MAIL_SERVER,
            Self::Network(_) => NETWORK,
            Self::SendEmail(_) => SEND_EMAIL,
            Self::ReadPublished(_) => READ_PUBLISHED,
        }
    }

    /// What it's for, such as a type of entries.
    #[must_use]
    pub fn of(&self) -> Option<&str> {
        match self {
            Self::ReadUsers | Self::ReadVisitor => None,
            Self::ReadSecret(of)
            | Self::MailServer(of)
            | Self::Network(of)
            | Self::SendEmail(of)
            | Self::ReadPublished(of) => Some(of),
        }
    }
}

/// One host by its whole name, such as `api.example.com`. The site checks where it leads each time.
fn is_host(name: &str) -> bool {
    let part = |part: &str| {
        (1..=63).contains(&part.len())
            && !part.starts_with('-')
            && !part.ends_with('-')
            && part
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    };
    // The last part of a number is a number.
    let last = name.rsplit('.').next().unwrap_or_default();
    name.len() <= 253
        && name.contains('.')
        && name.split('.').all(part)
        && last.starts_with(|b: char| b.is_ascii_lowercase())
}

impl fmt::Display for Permission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.of() {
            Some(of) => write!(f, "{}:{of}", self.name()),
            None => f.write_str(self.name()),
        }
    }
}

impl FromStr for Permission {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let is_name = |name: &str| {
            (1..=64).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
        };
        match text.split_once(':') {
            None if text == READ_USERS => Ok(Self::ReadUsers),
            None if text == READ_VISITOR => Ok(Self::ReadVisitor),
            Some((READ_SECRET, key)) if is_key(key) => Ok(Self::ReadSecret(key.to_owned())),
            Some((MAIL_SERVER, key)) if is_key(key) => Ok(Self::MailServer(key.to_owned())),
            Some((NETWORK, host)) if is_host(host) => Ok(Self::Network(host.to_owned())),
            Some((SEND_EMAIL, key)) if is_key(key) => Ok(Self::SendEmail(key.to_owned())),
            // The types that begin with _ are the program's own, such as the templates.
            Some((READ_PUBLISHED, ty)) if is_name(ty) && !ty.starts_with('_') => Ok(Self::ReadPublished(ty.to_owned())),
            _ => Err(format!("the permission `{text}`")),
        }
    }
}

impl Serialize for Permission {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Permission {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(|what| serde::de::Error::custom(format!("unknown: {what}")))
    }
}
