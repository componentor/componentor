//! Fetching the document in which a tool describes itself (record 0006, Decision 21).
//!
//! A stranger chooses the address, so [`outside`] says who may be asked and how. On top of that:
//!
//! - No forwarding, at most 5 KB, and at most 5 seconds.
//! - Only someone who is signed in can have a document fetched, and only so many.
//! - What came back is never shown. Only a document that is right in every way is used.

use std::time::Duration;

use async_trait::async_trait;
use futures_util::StreamExt;
use laravel::http::StatusCode;
use laravel::http::client::reqwest::Url;

use crate::outside::{self, Outside};

/// The longest address of a document, in bytes.
const LONGEST_ADDRESS: usize = 500;
const MOST_BYTES: usize = 5 * 1024;
const IN_TIME: Duration = Duration::from_secs(5);
/// How long a document can be used before it's fetched again.
const AT_MOST: Duration = Duration::from_hours(24);

/// A document as it came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetched {
    pub body: Vec<u8>,
    /// How long the site it came from lets us keep it, at most a day.
    pub keep_for: Duration,
}

/// Fetches documents. Tests have one that never asks anyone.
#[async_trait]
pub trait Documents: Send + Sync {
    /// The document at an address that [`address`] has read. `None` when there is none that we take.
    async fn fetch(&self, address: &Url) -> Option<Fetched>;
}

/// Read the address of a document, if a tool can use it as its name.
#[must_use]
pub fn address(client_id: &str) -> Option<Url> {
    let url = outside::address(client_id, LONGEST_ADDRESS)?;
    let plain = url.query().is_none() && url.fragment().is_none() && url.path() != "/";
    // Written in the one way that every program reads alike, so without `..` in it.
    (plain && url.as_str() == client_id).then_some(url)
}

/// The internet.
#[derive(Debug, Clone, Copy)]
pub struct Web;

#[async_trait]
impl Documents for Web {
    async fn fetch(&self, address: &Url) -> Option<Fetched> {
        let fetched = get(address).await;
        if fetched.is_none() {
            // The address isn't in the log, because a stranger could write anything in it.
            tracing::info!(host = address.domain(), "the document of a tool couldn't be fetched");
        }
        fetched
    }
}

async fn get(address: &Url) -> Option<Fetched> {
    let response = Outside::internet().get(address, "application/json", IN_TIME).await?;
    let ty = response.header("content-type").unwrap_or_default().to_ascii_lowercase();
    let ty = ty.split(';').next().unwrap_or_default().trim();
    if response.status() != StatusCode::OK || !(ty == "application/json" || ty.ends_with("+json")) {
        return None;
    }
    let keep_for = keep_for(response.header("cache-control").unwrap_or_default());
    let mut body = Vec::new();
    let mut chunks = response.chunks();
    while let Some(chunk) = chunks.next().await {
        body.extend_from_slice(&chunk.ok()?);
        if body.len() > MOST_BYTES {
            return None;
        }
    }
    Some(Fetched { body, keep_for })
}

/// How long a `Cache-Control` header lets us keep something. Nothing when it doesn't say.
fn keep_for(header: &str) -> Duration {
    let header = header.to_ascii_lowercase();
    let mut parts = header.split(',').map(str::trim);
    if parts.clone().any(|part| ["no-store", "no-cache"].contains(&part)) {
        return Duration::ZERO;
    }
    let seconds = parts.find_map(|part| part.strip_prefix("max-age=")?.parse().ok());
    Duration::from_secs(seconds.unwrap_or(0)).min(AT_MOST)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{address, keep_for};

    #[test]
    fn a_document_has_a_plain_public_address() {
        for good in [
            "https://claude.ai/oauth/claude-code-client-metadata",
            "https://chatgpt.com/oauth/client.json",
            "https://a.example/x/",
        ] {
            assert!(address(good).is_some(), "{good}");
        }
        for bad in [
            "",
            "http://claude.ai/oauth/client",
            "https://claude.ai",
            "https://claude.ai/",
            "https://claude.ai:8443/client",
            "https://claude.ai:443/client",
            "https://ann@claude.ai/client",
            "https://claude.ai/client?x=1",
            "https://claude.ai/client#x",
            "https://claude.ai/a/../client",
            "https://claude.ai/a/%2e%2e/client",
            "https://CLAUDE.ai/client",
            "https://127.0.0.1/client",
            "https://2130706433/client",
            "https://0x7f.1/client",
            "https://[::1]/client",
            "https://localhost/client",
            "https://app.localhost/client",
            "https://metadata.google.internal/client",
            "https://printer.local/client",
            "https://claude.ai./client",
            "file:///etc/passwd",
        ] {
            assert!(address(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn a_document_is_kept_for_a_day_at_most() {
        assert_eq!(keep_for("public, max-age=300"), Duration::from_mins(5));
        assert_eq!(keep_for("max-age=99999999"), Duration::from_hours(24));
        for none in ["", "no-store, max-age=300", "no-cache", "max-age=-1", "max-age=soon"] {
            assert_eq!(keep_for(none), Duration::ZERO, "{none}");
        }
    }
}
