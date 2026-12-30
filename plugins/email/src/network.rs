//! The only way out of the plugin: to the hosts of the chosen supplier, with TLS, within limits.
//!
//! In the plugin sandbox the site does it, and the plugin only asks (`sandbox`). In a program that has this crate built in,
//! it's done here (`native`). A supplier doesn't see which.

use std::error::Error;
use std::fmt;

use crate::Words;

#[cfg(not(target_family = "wasm"))]
mod native;
#[cfg(target_family = "wasm")]
mod sandbox;

#[cfg(all(feature = "testing", not(target_family = "wasm")))]
pub use native::StandIn;
#[cfg(not(target_family = "wasm"))]
pub use native::{Connection, Network, Response};
#[cfg(target_family = "wasm")]
pub use sandbox::{Connection, Network, Response};

/// A host that a supplier may reach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Host {
    /// A name in ASCII, or an IP address.
    pub name: String,
    pub port: u16,
}

impl Host {
    /// A host that answers HTTPS.
    #[must_use]
    pub fn https(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            port: 443,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Delete,
}

/// A request over HTTPS.
pub struct Request<'a> {
    pub method: Method,
    pub host: &'a str,
    /// The parts of the path. Each is written so that it stays one part, whatever is in it.
    pub path: &'a [&'a str],
    pub headers: Vec<(&'static str, Words)>,
    pub json: Option<serde_json::Value>,
}

/// Without the path, the headers and the body, which can have an address, a key and an email in them.
impl fmt::Debug for Request<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Request")
            .field("method", &self.method)
            .field("host", &self.host)
            .finish_non_exhaustive()
    }
}

/// Why there is no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkError {
    /// No connection. Nothing was sent.
    Unreachable,
    /// The mail server is in the owner's own network, and whoever runs the server hasn't allowed it. Nothing was sent.
    Inside,
    /// The other end can't prove who it is, or can't be spoken to in secret. Nothing was sent.
    NotSecure,
    /// The answer didn't come in time.
    TimedOut,
    /// The connection was cut.
    Interrupted,
    /// The answer is too long.
    TooLong,
    /// The answer leads somewhere else. We never follow it.
    Redirected,
    /// The supplier may not go there, or send this.
    NotAllowed,
}

impl NetworkError {
    /// Whether the other end may have got what a [`Request`] sent.
    #[must_use]
    pub fn may_have_arrived(self) -> bool {
        matches!(self, Self::TimedOut | Self::Interrupted | Self::TooLong)
    }
}

impl fmt::Display for NetworkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unreachable => "the supplier can't be reached",
            Self::Inside => {
                "the mail server is in your own network. Whoever runs the site's server can allow it, with its name and port in \
                 COMPONENTOR_MAIL_SERVERS"
            }
            Self::NotSecure => "there is no secure connection to the supplier, for example because of its certificate",
            Self::TimedOut => "the supplier didn't answer in time",
            Self::Interrupted => "the connection to the supplier was cut",
            Self::TooLong => "the answer of the supplier is too long",
            Self::Redirected => "the supplier sends us to another address",
            Self::NotAllowed => "the plugin may not do this",
        })
    }
}

impl Error for NetworkError {}
