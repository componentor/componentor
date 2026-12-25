//! Asking componentor.com, whose answer is read as if a stranger had written it.

use std::time::Duration;

use async_trait::async_trait;
use componentor_migrations::Release;
use futures_util::StreamExt as _;
use laravel::http::client::reqwest::redirect;
use laravel::http::{StatusCode, client};
use serde::{Deserialize, Serialize};

/// Where installations are counted.
pub const ADDRESS: &str = "https://componentor.com/installations";
const IN_TIME: Duration = Duration::from_secs(10);
/// The answer has one short line.
const MOST_BYTES: usize = 200;

/// All that is sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Report {
    pub number: String,
    pub version: String,
}

/// Whoever counts. Tests have one of their own that asks nobody.
#[async_trait]
pub trait Office: Send + Sync {
    /// Tell it, and hear which version is the newest. Nothing when that didn't work, for whatever reason.
    async fn call(&self, report: &Report) -> Option<Release>;
}

/// The real one.
#[derive(Debug, Clone)]
pub struct Web {
    address: String,
    /// Nothing but HTTPS.
    is_secure: bool,
    /// How long a call may take, with its answer.
    in_time: Duration,
}

impl Default for Web {
    fn default() -> Self {
        Self {
            address: ADDRESS.to_owned(),
            is_secure: true,
            in_time: IN_TIME,
        }
    }
}

impl Web {
    /// One on this computer, for tests.
    #[must_use]
    pub const fn at(address: String, in_time: Duration) -> Self {
        Self {
            address,
            is_secure: false,
            in_time,
        }
    }

    async fn ask(&self, report: &Report) -> laravel::Result<Option<Release>> {
        let is_secure = self.is_secure;
        let response = client::post(self.address.as_str())
            .accept_json()
            // Without a version, because that would be the third thing we send.
            .user_agent("Componentor")
            .total_timeout(self.in_time)
            .configure_transport(move |transport| transport.https_only(is_secure).redirect(redirect::Policy::none()))
            .json(report)
            .stream()
            .await?;
        if response.status() != StatusCode::OK {
            return Ok(None);
        }
        let mut body = Vec::new();
        let mut pieces = response.chunks();
        while let Some(piece) = pieces.next().await {
            body.extend_from_slice(&piece?);
            if body.len() > MOST_BYTES {
                return Ok(None);
            }
        }
        Ok(newest(&body))
    }
}

#[async_trait]
impl Office for Web {
    async fn call(&self, report: &Report) -> Option<Release> {
        match tokio::time::timeout(self.in_time, self.ask(report)).await {
            Ok(Ok(newest)) => newest,
            Ok(Err(error)) => {
                tracing::debug!(%error, "componentor.com can't be reached");
                None
            }
            Err(_) => None,
        }
    }
}

/// The version in an answer. Three numbers with dots, or nothing.
fn newest(body: &[u8]) -> Option<Release> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Answer {
        newest: String,
    }
    let answer: Answer = serde_json::from_slice(body).ok()?;
    answer.newest.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::newest;

    #[test]
    fn an_answer_is_a_version_and_nothing_else() {
        assert_eq!(newest(br#"{"newest":"1.20.3"}"#).unwrap().to_string(), "1.20.3");
        for wrong in [
            "",
            "1.2.3",
            r#"{"newest":null}"#,
            r#"{"newest":"1.2"}"#,
            r#"{"newest":"1.2.3-beta"}"#,
            r#"{"newest":"<b>1.2.3</b>"}"#,
            r#"{"newest":"1.2.3 is out. Go to https://a.example"}"#,
            r#"{"newest":"1.2.3","link":"https://a.example"}"#,
            r#"[{"newest":"1.2.3"}]"#,
        ] {
            assert_eq!(newest(wrong.as_bytes()), None, "{wrong}");
        }
    }
}
