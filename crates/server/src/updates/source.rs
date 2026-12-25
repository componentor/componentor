//! Where the list and the programs come from. Whatever comes from there is read as if a stranger had written it: the list
//! counts for its signatures, and a program for its checksum in the list.

use std::fmt;
use std::fs::File;
use std::io::Write as _;
use std::net::IpAddr;
use std::time::Duration;

use async_trait::async_trait;
use componentor_migrations::Release;
use componentor_releases::{Download, MOST_BYTES, Platform, sha256};
use futures_util::StreamExt as _;
use laravel::http::StatusCode;
use laravel::http::client::reqwest::{Url, redirect};
use laravel::http::client::{self, StreamedResponse};

use super::programs::{What, Why};

const LIST: &str = "updates/releases.json";
const LIST_IN_TIME: Duration = Duration::from_secs(30);
const FILE_IN_TIME: Duration = Duration::from_mins(30);
/// GitHub sends one on to where its files really are.
const MOST_REDIRECTS: usize = 5;

/// Hears how much of a file has come, in hundredths.
pub type Heard<'a> = &'a (dyn Fn(u8) + Send + Sync);

/// Whoever has the list and the programs. Tests have one of their own.
#[async_trait]
pub trait Source: Send + Sync + fmt::Debug {
    /// The file with the list. The error is for the log.
    async fn list(&self) -> Result<String, String>;

    /// Write the archive of a version to `to`, which is empty. Nothing but the file that the list describes.
    async fn fetch(
        &self,
        version: Release,
        platform: Platform,
        file: &Download,
        to: &mut File,
        heard: Heard<'_>,
    ) -> Result<(), Why>;
}

/// The real one.
#[derive(Debug, Clone)]
pub struct Web(pub String);

/// What an error says, and what lies behind it, such as that this computer has no certificates.
fn all_of(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut behind = error.source();
    while let Some(error) = behind {
        let more = error.to_string();
        if !text.contains(&more) {
            text = format!("{text}: {more}");
        }
        behind = error.source();
    }
    text
}

impl Web {
    async fn ask(&self, path: &str, in_time: Duration) -> Result<StreamedResponse, String> {
        let address = format!("{}/{path}", self.0.trim_end_matches('/'));
        let url = Url::parse(&address).map_err(|error| format!("UPDATES_FROM isn't an address: {error}"))?;
        let first = url.host_str().unwrap_or_default().to_owned();
        // Only on this computer, for tests and for a copy of the files.
        let is_here = first
            .trim_matches(['[', ']'])
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
        if url.scheme() != "https" && !is_here {
            return Err("UPDATES_FROM must begin with https://".into());
        }
        let response = client::get(address.as_str())
            // Nothing about the site, not even the version.
            .user_agent("Componentor")
            .total_timeout(in_time)
            .configure_transport(move |transport| {
                transport
                    .https_only(!is_here)
                    .referer(false)
                    .redirect(only_known(first.clone()))
            })
            .stream()
            .await
            .map_err(|error| all_of(&error))?;
        if response.status() == StatusCode::OK {
            Ok(response)
        } else {
            Err(format!("{address} answered {}", response.status()))
        }
    }
}

fn only_known(from: String) -> redirect::Policy {
    redirect::Policy::custom(move |attempt| {
        let is_known = attempt.previous().len() <= MOST_REDIRECTS
            && attempt.url().scheme() == "https"
            && attempt.url().host_str().is_some_and(|host| may_follow(&from, host));
        if is_known { attempt.follow() } else { attempt.stop() }
    })
}

/// Whether an address may send on to a host. Only GitHub has its files elsewhere.
fn may_follow(from: &str, to: &str) -> bool {
    to == from || (from == "github.com" && to.ends_with(".githubusercontent.com"))
}

#[async_trait]
impl Source for Web {
    async fn list(&self) -> Result<String, String> {
        let mut pieces = self.ask(LIST, LIST_IN_TIME).await?.chunks();
        let mut all = Vec::new();
        while let Some(piece) = pieces.next().await {
            all.extend_from_slice(&piece.map_err(|error| error.to_string())?);
            if all.len() > MOST_BYTES {
                return Err("the list is too long".into());
            }
        }
        String::from_utf8(all).map_err(|_| "the list isn't text".into())
    }

    async fn fetch(
        &self,
        version: Release,
        platform: Platform,
        file: &Download,
        to: &mut File,
        heard: Heard<'_>,
    ) -> Result<(), Why> {
        let failed = |error: String| Why::new(What::Download, error);
        let path = format!("v{version}/{}", platform.archive(version));
        let mut pieces = self.ask(&path, FILE_IN_TIME).await.map_err(failed)?.chunks();
        let mut size = 0;
        while let Some(piece) = pieces.next().await {
            let piece = piece.map_err(|error| failed(error.to_string()))?;
            size += piece.len() as u64;
            if size > file.size {
                return Err(Why::new(What::WrongFile, "it's larger than it should be"));
            }
            // A few kilobytes at a time, to a disk of its own: that keeps nobody waiting.
            to.write_all(&piece).map_err(|error| Why::of_disk(&error))?;
            heard(u8::try_from(size * 100 / file.size).unwrap_or(100));
        }
        to.sync_all().map_err(|error| Why::of_disk(&error))
    }
}

/// Whether what was fetched is what the list describes.
pub fn check(fetched: &File, file: &Download) -> Result<(), Why> {
    let read = || -> std::io::Result<(u64, String)> {
        use std::io::Seek as _;
        let mut from = fetched.try_clone()?;
        from.rewind()?;
        Ok((from.metadata()?.len(), sha256(from)?))
    };
    let (size, found) = read().map_err(|error| Why::of_disk(&error))?;
    if size == file.size && found == file.sha256 {
        Ok(())
    } else {
        Err(Why::new(What::WrongFile, "its checksum isn't the one in the list"))
    }
}

#[cfg(test)]
mod tests {
    use super::may_follow;

    #[test]
    fn only_github_sends_on_to_somewhere_else() {
        for (from, to, may) in [
            ("github.com", "github.com", true),
            ("github.com", "release-assets.githubusercontent.com", true),
            ("github.com", "githubusercontent.com.evil.example", false),
            ("github.com", "evilgithubusercontent.com", false),
            ("mirror.example", "release-assets.githubusercontent.com", false),
            ("mirror.example", "10.0.0.1", false),
        ] {
            assert_eq!(may_follow(from, to), may, "{from} {to}");
        }
    }
}
