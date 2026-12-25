//! The email itself.
//!
//! Laravel's own `Email` isn't used, because nobody but Laravel can make one, it can't be kept in a database, and it
//! gets a new ID each time it's rendered. An outbox needs all three. A view that Laravel has rendered fits right in.

use std::fmt;
use std::ops::Deref;

use serde::{Deserialize, Serialize};

const LONGEST_ID: usize = 100;
/// In bytes, from RFC 5321, 4.5.3.1.
const LONGEST_ADDRESS: usize = 254;
const LONGEST_LOCAL_PART: usize = 64;
const LONGEST_NAME: usize = 200;
const LONGEST_SUBJECT: usize = 500;
/// The text and the HTML together, in bytes.
const LONGEST_BODY: usize = 1024 * 1024;

/// An address, and the name shown with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Address {
    pub email: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl Address {
    #[must_use]
    pub fn new(email: impl Into<String>) -> Self {
        Self {
            email: email.into(),
            name: None,
        }
    }

    #[must_use]
    pub fn named(email: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            email: email.into(),
            name: Some(name.into()),
        }
    }

    fn check(&self, field: Field) -> Result<Self, Field> {
        let email = normal(&self.email).ok_or(field)?;
        let name = self.name.as_deref().map(str::trim).filter(|name| !name.is_empty());
        if name.is_some_and(|name| name.len() > LONGEST_NAME || name.chars().any(char::is_control)) {
            return Err(field);
        }
        Ok(Self {
            email,
            name: name.map(str::to_owned),
        })
    }
}

/// An email to one person. It can be kept as JSON until it's sent.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    /// The same each time this email is tried, and never used for another: letters, digits, `-` and `_`. It's sent
    /// along, so it must say nothing about anyone.
    pub id: String,
    pub from: Address,
    pub to: Address,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<Address>,
    pub subject: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
}

/// Only the ID, so that a log never has the rest by accident.
impl fmt::Debug for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Message").field("id", &self.id).finish_non_exhaustive()
    }
}

impl Message {
    /// Check every field, and write the domains in the form that all suppliers take.
    ///
    /// # Errors
    ///
    /// Fails with the first field that is wrong.
    pub fn check(&self) -> Result<Checked, Field> {
        let id_letter = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
        if self.id.is_empty() || self.id.len() > LONGEST_ID || !self.id.bytes().all(id_letter) {
            return Err(Field::Id);
        }
        let subject = self.subject.trim();
        if subject.is_empty()
            || subject.chars().count() > LONGEST_SUBJECT
            || subject.chars().any(|letter| letter.is_control())
        {
            return Err(Field::Subject);
        }
        let html = self.html.as_deref();
        let not_text = |text: &str| {
            text.trim().is_empty()
                || text
                    .chars()
                    .any(|letter| letter.is_control() && !matches!(letter, '\n' | '\r' | '\t'))
        };
        if not_text(&self.text) || self.text.len() + html.map_or(0, str::len) > LONGEST_BODY {
            return Err(Field::Text);
        }
        if html.is_some_and(not_text) {
            return Err(Field::Html);
        }
        Ok(Checked(Self {
            id: self.id.clone(),
            from: self.from.check(Field::From)?,
            to: self.to.check(Field::To)?,
            reply_to: self
                .reply_to
                .as_ref()
                .map(|address| address.check(Field::ReplyTo))
                .transpose()?,
            subject: subject.to_owned(),
            text: self.text.clone(),
            html: self.html.clone(),
        }))
    }
}

/// A message with every field checked. Suppliers get no other: its addresses are ASCII without spaces or brackets,
/// and no name or subject has a line break or another control character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked(Message);

impl Deref for Checked {
    type Target = Message;

    fn deref(&self) -> &Message {
        &self.0
    }
}

/// A field of a [`Message`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Id,
    From,
    To,
    ReplyTo,
    Subject,
    Text,
    Html,
}

impl fmt::Display for Field {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Id => "ID",
            Self::From => "sender",
            Self::To => "recipient",
            Self::ReplyTo => "address for answers",
            Self::Subject => "subject",
            Self::Text => "text",
            Self::Html => "HTML",
        })
    }
}

/// An address with its domain in ASCII, such as `ann@xn--bcher-kva.example`. `None` when it isn't one we send to.
///
/// The part before the `@` must be ASCII: few servers take anything else, and none of ours has to. Quotes, which can
/// hide spaces and line breaks, are left out too.
pub(crate) fn normal(email: &str) -> Option<String> {
    let (local, domain) = email.rsplit_once('@')?;
    let letter = |byte: u8| byte.is_ascii_alphanumeric() || b"!#$%&'*+-/=?^_`{|}~.".contains(&byte);
    if local.is_empty() || local.len() > LONGEST_LOCAL_PART || !local.bytes().all(letter) {
        return None;
    }
    let email = format!("{local}@{}", domain_in_ascii(domain)?);
    (email.len() <= LONGEST_ADDRESS).then_some(email)
}

/// A name of a computer or domain, in ASCII and lower case.
pub(crate) fn domain_in_ascii(domain: &str) -> Option<String> {
    let ascii = idna::domain_to_ascii_strict(domain).ok()?;
    (!ascii.is_empty() && !ascii.ends_with('.')).then_some(ascii)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message() -> Message {
        Message {
            id: "01-a_B".into(),
            from: Address::named("account@example.com", "Componentor"),
            to: Address::new("ann@example.org"),
            reply_to: Some(Address::new("help@example.com")),
            subject: "Hello".into(),
            text: "Hi\n".into(),
            html: Some("<p>Hi</p>".into()),
        }
    }

    #[test]
    fn a_domain_can_be_in_any_language() {
        assert_eq!(
            normal("ann@Bücher.example").as_deref(),
            Some("ann@xn--bcher-kva.example")
        );
        assert_eq!(
            normal("a.b+c@例え.テスト").as_deref(),
            Some("a.b+c@xn--r8jz45g.xn--zckzah")
        );
        assert_eq!(normal("Ann@localhost").as_deref(), Some("Ann@localhost"));
    }

    #[test]
    fn an_address_that_could_be_more_than_one_is_refused() {
        let (long_local, long_domain) = (
            format!("{}@a.example", "a".repeat(65)),
            format!("a@{}", "a.".repeat(130)),
        );
        for email in [
            "",
            "ann",
            "@example.org",
            "ann@",
            "ann@example.org.",
            "ann@@example.org",
            "ann@exa mple.org",
            "ann @example.org",
            "ann@example.org\r\nRCPT TO:<eve@example.org>",
            "ann\r\n@example.org",
            "ann\0@example.org",
            "a>,<eve@example.org",
            "ann@example.org>",
            "ann,eve@example.org",
            "\"ann\"@example.org",
            "ann(x)@example.org",
            "ann@[127.0.0.1]",
            "ann@a_b.example",
            "bjørn@example.org",
            &long_local,
            &long_domain,
        ] {
            assert_eq!(normal(email), None, "{email:?}");
        }
    }

    #[test]
    fn a_line_break_is_refused_in_every_field_of_one_line() {
        assert!(message().check().is_ok());
        type Change = fn(&mut Message, String);
        let fields: [(Field, Change); 8] = [
            (Field::Id, |message, value| message.id = value),
            (Field::From, |message, value| message.from.email = value),
            (Field::From, |message, value| message.from.name = Some(value)),
            (Field::To, |message, value| message.to.email = value),
            (Field::To, |message, value| message.to.name = Some(value)),
            (Field::ReplyTo, |message, value| {
                message.reply_to = Some(Address::new(value))
            }),
            (Field::ReplyTo, |message, value| {
                message.reply_to = Some(Address::named("a@example.com", value));
            }),
            (Field::Subject, |message, value| message.subject = value),
        ];
        for (field, change) in fields {
            for bad in [
                "a\r\nBcc: eve@example.org",
                "a\nb",
                "a\rb",
                "a\0b",
                "a\u{85}b",
                "a\u{1b}b",
            ] {
                let mut message = message();
                change(&mut message, bad.into());
                assert_eq!(message.check(), Err(field), "{field:?} {bad:?}");
            }
        }
    }

    #[test]
    fn the_rest_has_limits_too() {
        type Change = fn(&mut Message);
        let changes: [(Field, Change); 9] = [
            (Field::Id, |message| message.id.clear()),
            (Field::Id, |message| message.id = "a".repeat(101)),
            (Field::From, |message| message.from.name = Some("a".repeat(201))),
            (Field::Subject, |message| message.subject = " ".into()),
            (Field::Subject, |message| message.subject = "å".repeat(501)),
            (Field::Text, |message| message.text.clear()),
            (Field::Text, |message| message.text = "a\0".into()),
            (Field::Text, |message| message.html = Some("a".repeat(1024 * 1024))),
            (Field::Html, |message| message.html = Some(String::new())),
        ];
        for (field, change) in changes {
            let mut message = message();
            change(&mut message);
            assert_eq!(message.check(), Err(field));
        }
        let mut longest = message();
        longest.subject = "å".repeat(500);
        assert!(longest.check().is_ok());
    }

    #[test]
    fn it_can_be_kept_as_json_and_never_prints_itself() {
        let kept = serde_json::to_string(&message()).unwrap();
        assert_eq!(serde_json::from_str::<Message>(&kept).unwrap(), message());
        assert_eq!(format!("{:?}", message()), r#"Message { id: "01-a_B", .. }"#);
        assert!(!format!("{:?}", message().check().unwrap()).contains("Hi"));
    }
}
