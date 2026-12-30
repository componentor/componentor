//! Other servers. The site speaks with them, and only with those that an administrator has approved.
//!
//! ```no_run
//! use componentor_plugin_sdk::network::{Request, secret, words};
//!
//! # fn send() -> Result<(), componentor_plugin_sdk::Error> {
//! // The site puts the key in, and only for a host that it belongs to.
//! let answer = Request::post("api.example.com", ["v1", "messages"])
//!     .header("authorization", words!["Bearer ", secret("key")])
//!     .json(&serde_json::json!({ "text": "Hello" }))
//!     .send()?;
//! # Ok(()) }
//! ```
//!
//! | Permission | For |
//! |---|---|
//! | `network:api.example.com` | [requests](Request) over HTTPS to this host |
//! | `mail-server:host` | a [connection](Connection) to the mail server that the owner types in the setting `host` |
//!
//! The site follows no redirects, and never reaches anything inside its own network.

use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{Error, ask};

/// A part of a text that the site puts together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Part {
    Text(String),
    /// The secret in this setting.
    Secret {
        secret: String,
    },
    /// All of this in Base64, after the secrets are in it.
    Base64 {
        base64: Words,
    },
}

/// A text that can have secrets in it. A plugin only writes where they go.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Words(pub Vec<Part>);

/// Make [`Words`] of texts and secrets.
#[macro_export]
macro_rules! words {
    ($($part:expr),* $(,)?) => { $crate::network::Words(vec![$($part.into()),*]) };
}
pub use crate::words;

/// The secret in a setting, to put in [`words!`].
pub fn secret(key: impl Into<String>) -> Part {
    Part::Secret { secret: key.into() }
}

/// These words in Base64.
#[must_use]
pub const fn base64(words: Words) -> Part {
    Part::Base64 { base64: words }
}

impl<T: Into<String>> From<T> for Part {
    fn from(text: T) -> Self {
        Self::Text(text.into())
    }
}

impl<T: Into<String>> From<T> for Words {
    fn from(text: T) -> Self {
        Self(vec![text.into().into()])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

/// A request over HTTPS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub method: Method,
    pub host: String,
    /// The parts between the slashes. Each stays one part, whatever is in it.
    pub path: Vec<String>,
    #[serde(default)]
    pub query: Vec<(String, Words)>,
    #[serde(default)]
    pub headers: Vec<(String, Words)>,
    #[serde(default)]
    pub body: Option<Words>,
}

/// What the other server answered. When a secret comes back in it, the site takes it out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Response {
    pub status: u16,
    /// With small letters in their names.
    pub headers: Vec<(String, String)>,
    pub body: String,
}

/// Why there was no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NoAnswer {
    /// No connection. Nothing was sent.
    Unreachable,
    /// The mail server is in the site's own network, and whoever runs the site's server hasn't allowed it. Nothing was sent.
    Inside,
    /// The other end can't prove who it is, or can't be spoken to in secret. Nothing was sent.
    NotSecure,
    TimedOut,
    /// The connection was cut.
    Interrupted,
    /// The answer is too long.
    TooLong,
    /// The answer leads somewhere else.
    Redirected,
}

impl NoAnswer {
    /// Whether the other end may have got what was sent.
    #[must_use]
    pub const fn may_have_arrived(self) -> bool {
        matches!(self, Self::TimedOut | Self::Interrupted | Self::TooLong)
    }
}

impl fmt::Display for NoAnswer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unreachable => "the server can't be reached",
            Self::Inside => {
                "the mail server is in the site's own network. Whoever runs the site's server can allow it, with its name and \
                 port in COMPONENTOR_MAIL_SERVERS"
            }
            Self::NotSecure => "there is no secure connection to the server, for example because of its certificate",
            Self::TimedOut => "the server didn't answer in time",
            Self::Interrupted => "the connection to the server was cut",
            Self::TooLong => "the answer of the server is too long",
            Self::Redirected => "the server sends us to another address",
        })
    }
}

impl std::error::Error for NoAnswer {}

/// How the site says what came of something on the network.
#[doc(hidden)]
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Came<T> {
    Answer(T),
    None(NoAnswer),
}

impl<T> From<Came<T>> for Result<T, NoAnswer> {
    fn from(came: Came<T>) -> Self {
        match came {
            Came::Answer(answer) => Ok(answer),
            Came::None(why) => Err(why),
        }
    }
}

impl Request {
    fn new<Part: Into<String>>(method: Method, host: &str, path: impl IntoIterator<Item = Part>) -> Self {
        Self {
            method,
            host: host.to_owned(),
            path: path.into_iter().map(Into::into).collect(),
            query: Vec::new(),
            headers: Vec::new(),
            body: None,
        }
    }

    pub fn get<Part: Into<String>>(host: &str, path: impl IntoIterator<Item = Part>) -> Self {
        Self::new(Method::Get, host, path)
    }

    pub fn post<Part: Into<String>>(host: &str, path: impl IntoIterator<Item = Part>) -> Self {
        Self::new(Method::Post, host, path)
    }

    pub fn put<Part: Into<String>>(host: &str, path: impl IntoIterator<Item = Part>) -> Self {
        Self::new(Method::Put, host, path)
    }

    pub fn patch<Part: Into<String>>(host: &str, path: impl IntoIterator<Item = Part>) -> Self {
        Self::new(Method::Patch, host, path)
    }

    pub fn delete<Part: Into<String>>(host: &str, path: impl IntoIterator<Item = Part>) -> Self {
        Self::new(Method::Delete, host, path)
    }

    #[must_use]
    pub fn query(mut self, name: &str, value: impl Into<Words>) -> Self {
        self.query.push((name.to_owned(), value.into()));
        self
    }

    #[must_use]
    pub fn header(mut self, name: &str, value: impl Into<Words>) -> Self {
        self.headers.push((name.to_owned(), value.into()));
        self
    }

    #[must_use]
    pub fn body(mut self, body: impl Into<Words>) -> Self {
        self.body = Some(body.into());
        self
    }

    /// Send this as JSON.
    #[must_use]
    pub fn json(self, json: &Value) -> Self {
        self.header("content-type", "application/json").body(json.to_string())
    }

    /// Send it, and wait for the answer.
    ///
    /// # Errors
    ///
    /// The outer error is the site's: the plugin isn't allowed to ask this. The inner one says why the other server gave no
    /// answer, for a plugin that does something about it. With `??` both are errors.
    pub fn send(self) -> Result<Result<Response, NoAnswer>, Error> {
        let mut question = json!({ "ask": "request" });
        question["request"] = serde_json::to_value(self)?;
        ask::<Came<Response>>(&question).map(Into::into)
    }
}

/// An open connection to the mail server that the owner has typed. It isn't secret until [`secure`](Self::secure), and before
/// that the site puts no secrets in it. It ends with the call.
#[derive(Debug)]
pub struct Connection {
    is_inside: bool,
}

/// What a plugin can do with its open connection.
#[doc(hidden)]
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Step {
    /// The setting with the name of the host, and the port.
    Open(String, u16),
    Secure,
    ReadLine,
    Write(Words),
}

fn step<T: serde::de::DeserializeOwned>(step: &Step) -> Result<Result<T, NoAnswer>, Error> {
    ask::<Came<T>>(&json!({ "ask": "mail-server", "step": step })).map(Into::into)
}

impl Connection {
    /// Connect to the host in this setting. The port is one of those that mail servers have: 465, 587, 2525 or 25. In the
    /// site's own network it's one that whoever runs the server has allowed. A call has one connection at a time, and this one
    /// takes the place of another.
    ///
    /// # Errors
    ///
    /// As [`Request::send`].
    pub fn open(setting: &str, port: u16) -> Result<Result<Self, NoAnswer>, Error> {
        let opened = step(&Step::Open(setting.to_owned(), port))?;
        Ok(opened.map(|is_inside| Self { is_inside }))
    }

    /// Whether it's in the site's own network, on the way to which nobody else can listen.
    #[must_use]
    pub const fn is_inside(&self) -> bool {
        self.is_inside
    }

    /// Turn on TLS. The site checks the certificate.
    ///
    /// # Errors
    ///
    /// As [`Request::send`].
    pub fn secure(&mut self) -> Result<Result<(), NoAnswer>, Error> {
        step(&Step::Secure)
    }

    /// One line, without its end.
    ///
    /// # Errors
    ///
    /// As [`Request::send`].
    pub fn read_line(&mut self) -> Result<Result<String, NoAnswer>, Error> {
        step(&Step::ReadLine)
    }

    /// Exactly this.
    ///
    /// # Errors
    ///
    /// As [`Request::send`].
    pub fn write(&mut self, words: impl Into<Words>) -> Result<Result<(), NoAnswer>, Error> {
        step(&Step::Write(words.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_only_named() {
        let request = Request::post("api.example.com", ["v1", "a/b"])
            .header("authorization", words!["Bearer ", secret("key")])
            .header("x-basic", words![base64(words!["ann:", secret("key")])]);
        let json = serde_json::to_value(&request).unwrap();
        assert_eq!(
            json,
            json!({ "method": "post", "host": "api.example.com", "path": ["v1", "a/b"], "query": [], "body": null,
                "headers": [["authorization", ["Bearer ", { "secret": "key" }]],
                    ["x-basic", [{ "base64": ["ann:", { "secret": "key" }] }]]] })
        );
        assert_eq!(serde_json::from_value::<Request>(json).unwrap(), request);
        let step = json!({ "open": ["host", 587] });
        assert_eq!(serde_json::to_value(Step::Open("host".into(), 587)).unwrap(), step);
    }
}
