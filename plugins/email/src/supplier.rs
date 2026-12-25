//! What every supplier implements, and the answers they all give.

use std::fmt;
use std::time::{Duration, SystemTime};

use async_trait::async_trait;

use crate::{
    Call, Checked, Failure, Field, Host, Network, NetworkError, ReportError, Setting, Settings, SettingsError,
};

/// Someone who sends email for us.
///
/// A supplier must reach the outside only through [`Context::network`], and never log or return a key or any part of
/// an email.
#[async_trait]
pub trait Supplier: Send + Sync + 'static {
    /// The name in the settings, such as `sendgrid`.
    fn slug(&self) -> &'static str;

    /// The name that people read.
    fn name(&self) -> &'static str;

    fn settings(&self) -> &'static [Setting];

    /// Check what [`Setting`] can't say, such as two settings that only work together.
    ///
    /// # Errors
    ///
    /// Fails with the setting that is wrong.
    fn check(&self, _settings: &Settings, _development: bool) -> Result<(), SettingsError> {
        Ok(())
    }

    /// The only hosts it may reach with these settings.
    fn hosts(&self, settings: &Settings) -> Vec<Host>;

    fn abilities(&self, settings: &Settings) -> Abilities;

    async fn send(&self, context: &Context<'_>, message: &Checked) -> Outcome;

    /// Check and read a call about emails that weren't delivered.
    ///
    /// # Errors
    ///
    /// Fails when the call can't be trusted or read.
    fn read_report(
        &self,
        _settings: &Settings,
        _call: &Call<'_>,
        _now: SystemTime,
    ) -> Result<Vec<Failure>, ReportError> {
        Err(ReportError::NotSupported)
    }

    /// Remove an address from the supplier's own lists. Nothing to do for one that has none.
    ///
    /// # Errors
    ///
    /// Fails when it must be tried again later.
    async fn forget(&self, _context: &Context<'_>, _address: &str) -> Result<(), Later> {
        Ok(())
    }
}

/// All that a supplier gets to work with.
#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    pub settings: &'a Settings,
    pub network: &'a Network,
    pub development: bool,
}

/// What a supplier can do with its present settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Abilities {
    /// Its emails reach people. `false` for the log: "accepted" then doesn't mean that anyone was told.
    pub delivers: bool,
    /// It calls us about emails that weren't delivered.
    pub reports_failures: bool,
    /// It keeps lists of addresses, and can remove one.
    pub forgets: bool,
    /// It sends an email with the same ID only once.
    pub skips_repeats: bool,
}

/// What became of an email.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The supplier has taken it, and this is its ID for it, if it gave one.
    Accepted { id: Option<String> },
    /// Not now. Send the same message again later.
    TryAgain {
        /// How long the supplier asks us to wait, if it said.
        after: Option<Duration>,
        /// The connection was lost so late that the supplier may have taken it. The person can get it twice.
        maybe_sent: bool,
        reason: Reason,
    },
    /// This email will never be taken.
    Refused { reason: Reason },
}

/// Something to try again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Later {
    pub after: Option<Duration>,
    pub reason: Reason,
}

impl<R: Into<Reason>> From<R> for Later {
    fn from(reason: R) -> Self {
        Self {
            after: None,
            reason: reason.into(),
        }
    }
}

/// Why something didn't work. It has no text from outside, so it can't hold a key, an address or a part of the email.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reason {
    pub problem: Problem,
    /// The number the supplier answered with.
    pub code: Option<u16>,
}

impl From<Problem> for Reason {
    fn from(problem: Problem) -> Self {
        Self { problem, code: None }
    }
}

impl From<NetworkError> for Reason {
    fn from(error: NetworkError) -> Self {
        Problem::Network(error).into()
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.problem)?;
        match self.code {
            Some(code) => write!(f, " ({code})"),
            None => Ok(()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Network(NetworkError),
    /// Too many emails at once, or the supplier is resting.
    Busy,
    /// The supplier has a problem of its own.
    Supplier,
    /// The supplier answered something we don't know.
    Unexpected,
    /// The supplier doesn't accept the key, or the name and password.
    Key,
    /// The supplier knows us, but doesn't let us do this. For example, the sender isn't verified there.
    NotAllowed,
    /// A setting that this needs is empty.
    NotSet,
    /// A field of the email is wrong. It was never sent to the supplier.
    Message(Field),
    /// The supplier won't send to this address.
    Address,
    /// The email is too large for the supplier.
    TooLarge,
    /// The supplier won't take this email.
    Rejected,
}

impl Problem {
    /// Whether it stays wrong until a person changes something, here or at the supplier.
    #[must_use]
    pub fn needs_a_person(self) -> bool {
        match self {
            Self::Key | Self::NotAllowed | Self::NotSet => true,
            Self::Network(error) => matches!(
                error,
                NetworkError::NotSecure | NetworkError::Redirected | NetworkError::NotAllowed
            ),
            _ => false,
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Network(error) => return error.fmt(f),
            Self::Busy => "the supplier asks us to wait",
            Self::Supplier => "the supplier has a problem",
            Self::Unexpected => "the supplier gave an answer we don't know",
            Self::Key => "the supplier doesn't accept the key or password",
            Self::NotAllowed => "the supplier doesn't allow this, for example because the sender isn't verified",
            Self::NotSet => "a setting that this needs is empty",
            Self::Message(field) => return write!(f, "the email has a wrong {field}"),
            Self::Address => "the supplier doesn't send to this address",
            Self::TooLarge => "the email is too large",
            Self::Rejected => "the supplier doesn't take this email",
        })
    }
}
