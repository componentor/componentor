use std::fmt;
use std::str::FromStr;

use laravel::config::Section;
use serde::Serialize;

/// Google Analytics on the public pages (record 0003, Decision 47).
#[derive(Debug, Section)]
pub struct Analytics {
    /// Without it, the pages have no Google Analytics, ask nothing about cookies, and may not contact Google.
    #[env("GOOGLE_ANALYTICS_ID")]
    pub id: Option<MeasurementId>,
}

/// What Google calls a website that is measured, such as `G-ABC1234567`. Anybody can read it in the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MeasurementId(String);

impl FromStr for MeasurementId {
    type Err = NotAnId;

    fn from_str(text: &str) -> Result<Self, NotAnId> {
        let text = text.trim();
        let is_id = text.strip_prefix("G-").is_some_and(|rest| {
            (4..=20).contains(&rest.len()) && rest.bytes().all(|byte| byte.is_ascii_alphanumeric())
        });
        is_id.then(|| Self(text.to_owned())).ok_or(NotAnId)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotAnId;

impl fmt::Display for NotAnId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a measurement ID starts with G- and has only letters and digits after that")
    }
}

impl std::error::Error for NotAnId {}

#[cfg(test)]
mod tests {
    use super::{MeasurementId, NotAnId};

    #[test]
    fn only_a_measurement_id_is_one() {
        for text in ["G-ABC1234567", " G-ABC1234567\n"] {
            assert_eq!(text.parse(), Ok(MeasurementId("G-ABC1234567".to_owned())));
        }
        for text in [
            "",
            "G-",
            "ABC1234567",
            "UA-12345-6",
            "G-ABC\"><script>",
            "G-ABC 1234567",
            "G-ABCDEFGHIJKLMNOPQRSTU",
        ] {
            assert_eq!(text.parse::<MeasurementId>(), Err(NotAnId), "{text}");
        }
    }
}
