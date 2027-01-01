//! Fetching a picture or a font on the web for an AI tool (record 0009, Decision 22).
//!
//! The tool chooses the address, and someone can have tricked the tool. [`outside`] says who may be asked, and each
//! redirect is a new address that goes through all of it. What went wrong is never told: every failure gives the same
//! answer, so it says nothing about what is inside the network of this server.

use std::time::Duration;

use futures_util::{Stream, StreamExt as _};
use laravel::axum::body::Bytes;
use laravel::http::client::reqwest::Url;
use percent_encoding::percent_decode_str;
use tokio::time::Instant;

use super::Wrong;
use crate::outside::{self, Outside};

/// The longest address, in bytes.
const LONGEST_ADDRESS: usize = 2_000;
/// How many times an address can lead to another one.
const MOST_REDIRECTS: usize = 3;
/// For everything together: the redirects, and all of the file.
const IN_TIME: Duration = Duration::from_secs(30);
/// What a picture is asked for by.
pub const PICTURES: &str = "image/webp,image/png,image/jpeg,image/gif,image/svg+xml";

/// A file that is on its way.
#[allow(missing_debug_implementations)] // A stream has none.
pub struct Fetched<S> {
    /// What the address calls the file. Empty when it doesn't.
    pub name: String,
    /// The file, piece by piece. Whoever reads it counts the bytes, and stops at the most there can be.
    pub file: S,
}

/// Ask for the file at `address`. `accept` says which kinds.
///
/// # Errors
///
/// [`Wrong::NotFetched`], whatever the reason.
pub async fn fetch(
    outside: &Outside,
    address: &str,
    accept: &str,
) -> Result<Fetched<impl Stream<Item = laravel::Result<Bytes>> + Send + use<>>, Wrong> {
    let mut url = outside::address(address, LONGEST_ADDRESS).ok_or(Wrong::NotFetched)?;
    let name = file_name(&url);
    let until = Instant::now() + IN_TIME;
    for _ in 0..=MOST_REDIRECTS {
        let left = until.saturating_duration_since(Instant::now());
        let Some(response) = outside.get(&url, accept, left).await else {
            break;
        };
        if response.status().is_success() {
            let file = response.chunks().map(|piece| piece.map_err(Into::into));
            return Ok(Fetched { name, file });
        }
        let next = response.status().is_redirection().then(|| response.header("location"));
        let next = next.flatten().and_then(|next| url.join(next).ok());
        let Some(next) = next.and_then(|next| outside::address(next.as_str(), LONGEST_ADDRESS)) else {
            break;
        };
        url = next;
    }
    // The address isn't in the log, because the tool could write anything in it.
    tracing::info!("a file on the web couldn't be fetched");
    Err(Wrong::NotFetched)
}

/// The last part of the path.
fn file_name(url: &Url) -> String {
    let last = url.path_segments().and_then(|mut parts| parts.next_back());
    percent_decode_str(last.unwrap_or_default())
        .decode_utf8_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::{Url, file_name};

    #[test]
    fn a_picture_is_called_what_its_address_calls_it() {
        for (address, name) in [
            ("https://a.example/photos/br%C3%B8d.jpg?w=600", "brød.jpg"),
            ("https://a.example/photos/", ""),
            ("https://a.example", ""),
            ("https://a.example/..%2F..%2Fetc%2Fpasswd", "../../etc/passwd"),
        ] {
            assert_eq!(file_name(&Url::parse(address).unwrap()), name);
        }
    }
}
