//! What a supplier tells us about emails that weren't delivered.

use std::fmt;
use std::time::{Duration, SystemTime};

/// A call from the supplier, as it came. The body must be the very bytes: a signature covers each of them.
#[derive(Debug, Clone, Copy)]
pub struct Call<'a> {
    pub headers: &'a [(&'a str, &'a str)],
    pub body: &'a [u8],
}

impl<'a> Call<'a> {
    /// A header that is there exactly once. With two, nobody can say which one was meant.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&'a str> {
        let mut found = self
            .headers
            .iter()
            .filter(|(other, _)| other.eq_ignore_ascii_case(name));
        let (_, value) = found.next()?;
        found.next().is_none().then_some(*value)
    }
}

/// An email that someone didn't get, or didn't want. The same for all suppliers.
#[derive(Clone, PartialEq, Eq)]
pub struct Failure {
    /// The supplier's ID for this piece of news. It can come again with the same one.
    pub event_id: String,
    /// The [`id`](crate::Message::id) of our message. `None` for an email that others sent through the same account.
    pub message_id: Option<String>,
    pub address: String,
    pub why: Why,
    /// When it happened, in seconds since 1970.
    pub at: u64,
}

impl Failure {
    /// How long a call is taken after it was signed, so how long to remember each `event_id`.
    pub const KEPT: Duration = Duration::from_hours(25);
}

/// Without the address.
impl fmt::Debug for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Failure")
            .field("event_id", &self.event_id)
            .field("message_id", &self.message_id)
            .field("why", &self.why)
            .field("at", &self.at)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The address doesn't exist, or never takes email. Ask for another one.
    Address,
    /// The receiving server said no to this email. The address itself may be fine.
    Blocked,
    /// The person has marked an email of ours as spam.
    Complaint,
    /// The supplier didn't send it, for a reason that isn't about the address.
    NotSent,
}

/// Why a call isn't believed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportError {
    /// This supplier has no such calls.
    NotSupported,
    /// The key to check the calls with isn't set.
    NotSet,
    /// The supplier hasn't signed it.
    NotSigned,
    /// It was signed too long ago, or in the future.
    WrongTime,
    /// It's signed, but isn't in a form we know.
    NotUnderstood,
}

impl fmt::Display for ReportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotSupported => "this supplier doesn't report emails that weren't delivered",
            Self::NotSet => "the key that checks reports isn't set",
            Self::NotSigned => "the report isn't signed by the supplier",
            Self::WrongTime => "the report is too old, or from the future",
            Self::NotUnderstood => "the report is in a form we don't know",
        })
    }
}

impl std::error::Error for ReportError {}

/// Whether a call signed at this time, in seconds since 1970, is one to take now.
pub(crate) fn is_recent(signed: u64, now: SystemTime) -> bool {
    /// The clocks of two computers are never quite the same.
    const AHEAD: Duration = Duration::from_mins(5);
    let Some(signed) = SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(signed)) else {
        return false;
    };
    match now.duration_since(signed) {
        Ok(age) => age <= Failure::KEPT,
        Err(ahead) => ahead.duration() <= AHEAD,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_is_taken_for_a_day_and_an_hour() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        for (signed, taken) in [
            (1_000_000, true),
            (1_000_000 - 90_000, true),
            (1_000_000 - 90_001, false),
            (1_000_300, true),
            (1_000_301, false),
            (0, false),
            (u64::MAX, false),
        ] {
            assert_eq!(is_recent(signed, now), taken, "{signed}");
        }
    }

    #[test]
    fn a_header_that_is_there_twice_isnt_there() {
        let headers = [("A", "1"), ("B", "2"), ("b", "3")];
        let call = Call {
            headers: &headers,
            body: b"",
        };
        assert_eq!(call.header("a"), Some("1"));
        assert_eq!(call.header("B"), None);
        assert_eq!(call.header("c"), None);
    }
}
