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
//! Plugins ask others here too (record 0018, Decision 22): with [`Outside::send`], and with a [`Mail`] connection to the mail
//! server that the owner has typed. That one can be in the owner's own network, when whoever runs the server allows it.
//!
//! How much and for how long is up to the one who asks. Whoever chose the address must not learn why it failed, because
//! that would tell them what is inside.

mod inside;
mod mail;

use std::error::Error as _;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use laravel::http::Method;
use laravel::http::client::reqwest::{Url, redirect};
use laravel::http::client::{self, PendingRequest, StreamedResponse};

pub use inside::{Allowed, MailServers};
pub use mail::Mail;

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
    /// The only authority for certificates of mail servers, instead of the usual ones. Only for tests.
    trust: Option<Vec<u8>>,
    /// The mail servers in the owner's own network that whoever runs the server allows.
    mail_servers: MailServers,
}

/// Why there was no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failed {
    /// Nobody public is there. Nothing was sent.
    Unreachable,
    /// A mail server in the owner's own network, and whoever runs the server hasn't allowed it. Nothing was sent.
    Inside,
    /// It can't prove who it is.
    NotSecure,
    TimedOut,
    Interrupted,
    TooLong,
    /// The request itself can't be sent like this.
    Invalid,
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
            trust: None,
            mail_servers: MailServers::default(),
        }
    }

    /// With these mail servers in the owner's own network.
    #[must_use]
    pub fn allowing(self, mail_servers: MailServers) -> Self {
        Self { mail_servers, ..self }
    }

    /// For tests, which ask nobody outside: a server at `stand_in` plays the internet, and `names` says who is where.
    /// Every other address is checked as always.
    #[doc(hidden)]
    #[must_use]
    pub fn played_by(stand_in: IpAddr, names: Arc<dyn Names>) -> Self {
        Self {
            names,
            stand_in: Some(stand_in),
            trust: None,
            mail_servers: MailServers::default(),
        }
    }

    /// For tests: mail servers need a certificate from this authority, in DER.
    #[doc(hidden)]
    #[must_use]
    pub fn trusting(self, authority: Vec<u8>) -> Self {
        Self {
            trust: Some(authority),
            ..self
        }
    }

    /// The public addresses of a name.
    async fn find(&self, name: &str, port: u16) -> Vec<SocketAddr> {
        let found = self.names.find(name, port).await.into_iter();
        found.filter(|found| self.is_outside(found.ip())).collect()
    }

    fn is_outside(&self, ip: IpAddr) -> bool {
        is_public(ip) || Some(ip) == self.stand_in
    }

    /// Ask for what is at an address that [`address`] has read. `None` when nobody public is there or answers in time.
    /// All of it must arrive `within` this time, or the rest is an error.
    pub async fn get(&self, address: &Url, accept: &str, within: Duration) -> Option<StreamedResponse> {
        let ask = |request: PendingRequest| request.accept(accept);
        self.send(Method::GET, address, within, ask).await.ok()
    }

    /// Send something to an address that [`address`] has read. `with` adds what goes along.
    pub(crate) async fn send(
        &self,
        method: Method,
        address: &Url,
        within: Duration,
        with: impl FnOnce(PendingRequest) -> PendingRequest,
    ) -> Result<StreamedResponse, Failed> {
        let host = address.domain().ok_or(Failed::Invalid)?.to_owned();
        let asked = tokio::time::timeout(within, async {
            let public = self.find(&host, PORT).await;
            if public.is_empty() {
                return Err(Failed::Unreachable);
            }
            let secure = self.stand_in.is_none();
            let mut address = address.clone();
            if !secure {
                address.set_scheme("http").map_err(|()| Failed::Invalid)?;
            }
            let request = client::request(method, address.as_str())
                .user_agent("Componentor")
                .total_timeout(within)
                .redact_url()
                .configure_transport(move |transport| {
                    transport
                        .https_only(secure)
                        .no_proxy()
                        .referer(false)
                        .redirect(redirect::Policy::none())
                        .resolve_to_addrs(&host, &public)
                });
            with(request).stream().await.map_err(|error| why(&error))
        });
        asked.await.unwrap_or(Err(Failed::TimedOut))
    }
}

fn why(error: &client::Error) -> Failed {
    if matches!(error, client::Error::Invalid(_)) {
        return Failed::Invalid;
    }
    if error.is_timeout() {
        return Failed::TimedOut;
    }
    let mut cause = error.source();
    while let Some(one) = cause {
        if one.is::<rustls::Error>() {
            return Failed::NotSecure;
        }
        if one
            .downcast_ref::<client::reqwest::Error>()
            .is_some_and(client::reqwest::Error::is_connect)
        {
            // One that failed at TLS says so further down.
            return if is_about_tls(one) {
                Failed::NotSecure
            } else {
                Failed::Unreachable
            };
        }
        cause = one.source();
    }
    Failed::Interrupted
}

fn is_about_tls(error: &(dyn std::error::Error + 'static)) -> bool {
    if error.is::<rustls::Error>() {
        return true;
    }
    // An I/O error skips the error it holds when it's asked for its source.
    let held = error.downcast_ref::<std::io::Error>().and_then(std::io::Error::get_ref);
    held.map(|held| held as &(dyn std::error::Error + 'static))
        .or_else(|| error.source())
        .is_some_and(is_about_tls)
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

/// Whether this can be the name of a server on the internet. Where it leads is checked each time.
#[must_use]
pub fn is_name(host: &str) -> bool {
    address(&format!("https://{host}/"), 300).is_some_and(|url| url.domain() == Some(host) && url.path() == "/")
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
