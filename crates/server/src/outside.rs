//! Asking another server on the internet, at an address that someone else chose: the document of an AI tool (record
//! 0006, Decision 21), or a picture on the web (record 0009, Decision 22).
//!
//! Without care, a stranger or a tricked tool could make this server ask others inside its own network, such as a
//! database or the settings of a cloud, which nobody outside can reach. So:
//!
//! - Only HTTPS on the usual port, and only names, never numbers.
//! - The name is looked up here, and only public addresses are used. The connection goes to those that were
//!   checked, so the name can't mean something else a moment later.
//! - Nothing is followed by itself, and no proxy is used. Whoever follows a redirect asks here again, with all of these
//!   checks.
//! - Nothing goes along that says who asks for whom: no cookies, no sign-in, and no address of a page.
//!
//! How much and for how long is up to the one who asks. Whoever chose the address must not learn why it failed, because
//! that would tell them what is inside.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use laravel::http::client::reqwest::{Url, redirect};
use laravel::http::client::{self, StreamedResponse};

/// The port of HTTPS.
const PORT: u16 = 443;

/// Finds the addresses that a name stands for.
#[async_trait]
pub trait Names: Send + Sync {
    /// Every address, with a port. Empty when there's none.
    async fn find(&self, name: &str, port: u16) -> Vec<SocketAddr>;
}

/// The names of the internet.
#[derive(Debug, Clone, Copy)]
struct Dns;

#[async_trait]
impl Names for Dns {
    async fn find(&self, name: &str, port: u16) -> Vec<SocketAddr> {
        match tokio::net::lookup_host((name, port)).await {
            Ok(found) => found.collect(),
            Err(_) => Vec::new(),
        }
    }
}

/// Everything outside this server.
#[derive(Clone)]
pub struct Outside {
    names: Arc<dyn Names>,
    /// The one address that counts as public although it isn't, and is asked without HTTPS. Only for tests.
    stand_in: Option<IpAddr>,
}

impl std::fmt::Debug for Outside {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Outside").finish_non_exhaustive()
    }
}

impl Outside {
    /// The internet.
    #[must_use]
    pub fn internet() -> Self {
        Self {
            names: Arc::new(Dns),
            stand_in: None,
        }
    }

    /// For tests, which ask nobody outside: a server at `stand_in` plays the internet, and `names` says who is where.
    /// Every other address is checked as always.
    #[doc(hidden)]
    #[must_use]
    pub fn played_by(stand_in: IpAddr, names: Arc<dyn Names>) -> Self {
        Self {
            names,
            stand_in: Some(stand_in),
        }
    }

    /// Ask for what is at an address that [`address`] has read. `None` when nobody public is there or answers in time.
    /// All of it must arrive `within` this time, or the rest is an error.
    pub async fn get(&self, address: &Url, accept: &str, within: Duration) -> Option<StreamedResponse> {
        let host = address.domain()?.to_owned();
        let asked = tokio::time::timeout(within, async {
            let found = self.names.find(&host, PORT).await;
            let public: Vec<SocketAddr> = found
                .into_iter()
                .filter(|found| is_public(found.ip()) || Some(found.ip()) == self.stand_in)
                .collect();
            if public.is_empty() {
                return None;
            }
            let secure = self.stand_in.is_none();
            let mut address = address.clone();
            if !secure {
                address.set_scheme("http").ok()?;
            }
            client::get(address.as_str())
                .accept(accept)
                .user_agent("Componentor")
                .total_timeout(within)
                .configure_transport(move |transport| {
                    transport
                        .https_only(secure)
                        .no_proxy()
                        .referer(false)
                        .redirect(redirect::Policy::none())
                        .resolve_to_addrs(&host, &public)
                })
                .stream()
                .await
                .ok()
        });
        asked.await.ok().flatten()
    }
}

/// Read an address that can be asked for: HTTPS on the usual port, at a name that can be on the internet, and nothing
/// that signs someone in.
#[must_use]
pub fn address(text: &str, longest: usize) -> Option<Url> {
    if text.len() > longest {
        return None;
    }
    let url = Url::parse(text).ok()?;
    let plain =
        url.scheme() == "https" && url.port().is_none() && url.username().is_empty() && url.password().is_none();
    let host = url.domain()?;
    // A name inside a network, or on this computer, has no dot or ends in one of these.
    let public = host.contains('.')
        && !host.ends_with('.')
        && ![".localhost", ".local", ".internal", ".home.arpa", ".onion"]
            .iter()
            .any(|end| host.ends_with(end));
    (plain && public).then_some(url)
}

/// Whether an address is on the open internet. Everything that has another use is left out (the special-purpose
/// address registries of IANA).
fn is_public(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => is_public_v4(ip),
        IpAddr::V6(ip) => is_public_v6(ip),
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let special: [([u8; 4], u32); 15] = [
        ([0, 0, 0, 0], 8),
        ([10, 0, 0, 0], 8),
        ([100, 64, 0, 0], 10),
        ([127, 0, 0, 0], 8),
        ([169, 254, 0, 0], 16),
        ([172, 16, 0, 0], 12),
        ([192, 0, 0, 0], 24),
        ([192, 0, 2, 0], 24),
        ([192, 88, 99, 0], 24),
        ([192, 168, 0, 0], 16),
        ([198, 18, 0, 0], 15),
        ([198, 51, 100, 0], 24),
        ([203, 0, 113, 0], 24),
        ([224, 0, 0, 0], 4),
        ([240, 0, 0, 0], 4),
    ];
    !special
        .iter()
        .any(|(start, bits)| (ip.to_bits() ^ u32::from_be_bytes(*start)) >> (32 - bits) == 0)
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    let within = |start: Ipv6Addr, bits: u32| (ip.to_bits() ^ start.to_bits()) >> (128 - bits) == 0;
    let v6 = |a, b, c| Ipv6Addr::new(a, b, c, 0, 0, 0, 0, 0);
    // Only this part is given out. The rest is for a network's own use, or isn't in use. Some of it holds
    // other addresses, such as 2002::/16, which holds one of version 4.
    within(v6(0x2000, 0, 0), 3)
        && ![
            (v6(0x2001, 0, 0), 23),
            (v6(0x2001, 0xdb8, 0), 32),
            (v6(0x2002, 0, 0), 16),
            (v6(0x2620, 0x4f, 0x8000), 48),
            (v6(0x3fff, 0, 0), 20),
        ]
        .iter()
        .any(|(start, bits)| within(*start, *bits))
}

#[cfg(test)]
mod tests {
    use super::{address, is_public};

    #[test]
    fn only_a_name_on_the_internet_over_https_is_an_address() {
        for good in [
            "https://pictures.example/bread.jpg",
            "https://pictures.example",
            "https://pictures.example/a?width=600&name=br%C3%B8d#top",
            "HTTPS://Pictures.Example:443/a/../b.jpg",
            "https://br\u{f8}d.example/x",
        ] {
            assert!(address(good, 500).is_some(), "{good}");
        }
        for bad in [
            "",
            "bread.jpg",
            "//pictures.example/x",
            "http://pictures.example/x",
            "https://pictures.example:8443/x",
            "https://ann@pictures.example/x",
            "https://:secret@pictures.example/x",
            "https://127.0.0.1/x",
            "https://2130706433/x",
            "https://0x7f.1/x",
            "https://0177.0.0.1/x",
            "https://169.254.169.254/latest/meta-data",
            "https://[::1]/x",
            "https://[::ffff:127.0.0.1]/x",
            "https://localhost/x",
            "https://db/x",
            "https://app.localhost/x",
            "https://metadata.google.internal/x",
            "https://printer.local/x",
            "https://router.home.arpa/x",
            "https://pictures.example./x",
            "https://\u{ff11}27.0.0.1/x",
            "file:///etc/passwd",
            "ftp://pictures.example/x",
            "data:image/png;base64,AAAA",
            "gopher://pictures.example/x",
        ] {
            assert!(address(bad, 500).is_none(), "{bad}");
        }
        assert!(address(&format!("https://a.example/{}", "a".repeat(500)), 500).is_none());
    }

    #[test]
    fn only_the_open_internet_is_asked() {
        for public in [
            "8.8.8.8",
            "172.15.0.1",
            "172.32.0.1",
            "100.63.0.1",
            "192.0.1.1",
            "2606:4700::1",
            "2a00:1450::1",
        ] {
            assert!(is_public(public.parse().unwrap()), "{public}");
        }
        for not in [
            "0.0.0.0",
            "10.1.2.3",
            "100.64.0.1",
            "127.0.0.1",
            "169.254.169.254",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.1",
            "198.18.0.1",
            "224.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "::127.0.0.1",
            "64:ff9b::7f00:1",
            "2001::1",
            "2001:db8::1",
            "2002:7f00:1::",
            "3fff::1",
            "fc00::1",
            "fd00:ec2::254",
            "fe80::1",
            "ff02::1",
        ] {
            assert!(!is_public(not.parse().unwrap()), "{not}");
        }
    }
}
