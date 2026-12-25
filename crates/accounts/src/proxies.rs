//! Whose word counts for where a visitor is (record 0003, Decision 20).

use std::net::{IpAddr, Ipv4Addr};
use std::sync::atomic::{AtomicBool, Ordering};

use laravel::config::Section;
use laravel::http::middleware::IgnoredForwarding;
use laravel::http::{Next, Request, Response, middleware};

/// The proxies in front of the app, such as `10.0.0.0/8`, separated by commas. Only they may say
/// what a visitor's address is (record 0003, Decision 20). Without this setting, none may.
///
/// [`GATEWAY`] stands for the way out of the container that the app runs in. See [`Self::addresses`].
#[derive(Debug, Section)]
pub struct Proxies {
    #[env("TRUSTED_PROXIES", separator = ",")]
    pub trusted: Vec<String>,
}

/// The word for the container's own gateway in `TRUSTED_PROXIES`.
pub const GATEWAY: &str = "gateway";

impl Proxies {
    /// The addresses to trust, with the one that [`GATEWAY`] stands for.
    ///
    /// Docker lets everything that comes through a port of `127.0.0.1` seem to come from the container's gateway. Its
    /// address differs from computer to computer, so the word saves people from looking it up, or getting it wrong.
    ///
    /// **It's never trusted without the word,** because the app can't see how its port is published. With a port that is
    /// open to the internet, strangers can come from the gateway too: always with Docker on a Mac or Windows, and on Linux
    /// where Docker passes connections on with a program of its own, as from IPv6 to a container without it. Each of
    /// them could then claim to be anyone.
    ///
    /// Without a gateway nobody is trusted for it, and the log says so: that is the safe way to be wrong.
    #[must_use]
    pub fn addresses(&self) -> Vec<String> {
        self.with_gateway(|| gateway(&std::fs::read_to_string("/proc/net/route").ok()?))
    }

    fn with_gateway(&self, find: impl Fn() -> Option<Ipv4Addr>) -> Vec<String> {
        let read = |one: &String| {
            if !one.trim().eq_ignore_ascii_case(GATEWAY) {
                return Some(one.clone());
            }
            let found = find();
            if found.is_none() {
                tracing::warn!(
                    "TRUSTED_PROXIES has the word `{GATEWAY}`, but this program has no gateway that it can find. That \
                     word is for a container. No proxy is trusted for it, so put in the proxy's address instead."
                );
            }
            found.map(|ip| ip.to_string())
        };
        self.trusted.iter().filter_map(read).collect()
    }
}

/// Where everything goes that has no way of its own, by what Linux says in `/proc/net/route`. Of several, the one that
/// it takes. A port of `127.0.0.1` always leads to IPv4, so IPv6 isn't looked at.
fn gateway(routes: &str) -> Option<Ipv4Addr> {
    /// The way is open, and leads through a gateway (`RTF_UP` and `RTF_GATEWAY`).
    const OPEN_THROUGH_GATEWAY: u32 = 0b11;
    let read = |line: &str| {
        let fields: Vec<_> = line.split_whitespace().collect();
        let [_, to, gateway, flags, _, _, metric, mask, ..] = fields[..] else {
            return None;
        };
        let hex = |field| u32::from_str_radix(field, 16).ok();
        let is_for_all = hex(to)? == 0 && hex(mask)? == 0;
        let is_open = hex(flags)? & OPEN_THROUGH_GATEWAY == OPEN_THROUGH_GATEWAY;
        // Linux writes the four bytes as a number of this processor.
        let gateway = Ipv4Addr::from(hex(gateway)?.to_ne_bytes());
        (is_for_all && is_open).then_some((metric.parse::<u32>().ok()?, gateway))
    };
    let (_, gateway) = routes.lines().filter_map(read).min_by_key(|(metric, _)| *metric)?;
    Some(gateway)
}

/// The address that sent this request, if it isn't trusted and yet said who the visitor is, as proxies do. What it
/// said was ignored.
///
/// Anyone can send such a header, so for a stranger's request this says nothing. A browser never adds one by
/// itself. So when an administrator's own request has it, there is a proxy on the way.
#[must_use]
pub fn untrusted(request: &Request) -> Option<IpAddr> {
    request.extension::<IgnoredForwarding>().map(|_| request.ip())
}

/// Whether the log has it already.
#[derive(Debug, Default)]
pub(crate) struct Said(AtomicBool);

/// Says in the log that a proxy may be missing in `TRUSTED_PROXIES`: once until the app starts again, and without
/// anything from the request, because a stranger may have sent it. That is also why it has no `parent`, which would
/// name the request.
#[middleware]
pub(crate) async fn say_once(request: Request, next: Next) -> laravel::Result<Response> {
    if untrusted(&request).is_some() && !laravel::resolve::<Said>().await?.0.swap(true, Ordering::Relaxed) {
        tracing::warn!(
            parent: None,
            "a request said who its visitor is, as proxies do, but it didn't come from an address in \
             TRUSTED_PROXIES, so that was ignored. If you run a proxy in front of this app, put the proxy's \
             address there, or the word `gateway` if this app runs in a container whose port only this computer \
             can reach: until then, all visitors share one limit for signing in. If you run none, change \
             nothing: anyone can send such a request, and it does no harm. This is said only once."
        );
    }
    Ok(next.run(request).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n";

    /// As Linux writes it on this processor.
    fn hex(ip: [u8; 4]) -> String {
        format!("{:08X}", u32::from_ne_bytes(ip))
    }

    fn route(to: [u8; 4], gateway: [u8; 4], flags: &str, metric: u32, mask: [u8; 4]) -> String {
        let [to, gateway, mask] = [to, gateway, mask].map(hex);
        format!("eth0\t{to}\t{gateway}\t{flags}\t0\t0\t{metric}\t{mask}\t0\t0\t0\n")
    }

    #[test]
    fn the_gateway_is_where_everything_else_goes() {
        let all = [0; 4];
        let near = route([172, 17, 0, 0], all, "0001", 0, [255, 255, 0, 0]);
        let other = route([10, 0, 0, 0], [172, 17, 0, 9], "0003", 0, [255, 0, 0, 0]);
        let out = route(all, [172, 17, 0, 1], "0003", 5, all);
        assert_eq!(
            gateway(&format!("{HEAD}{near}{other}{out}")),
            Some([172, 17, 0, 1].into())
        );
        // Of two, the one that Linux takes.
        let better = route(all, [192, 168, 215, 1], "0003", 1, all);
        assert_eq!(
            gateway(&format!("{HEAD}{out}{better}")),
            Some([192, 168, 215, 1].into())
        );
        let closed = route(all, [172, 17, 0, 1], "0002", 0, all);
        let direct = route(all, all, "0001", 0, all);
        for none in ["", HEAD, "nonsense\n\n", &near, &other, &closed, &direct] {
            assert_eq!(gateway(none), None, "{none}");
        }
    }

    #[test]
    fn the_gateway_is_trusted_only_when_someone_asks_for_it() {
        let with = |trusted: &[&str], found: Option<[u8; 4]>| {
            let trusted = trusted.iter().map(ToString::to_string).collect();
            Proxies { trusted }.with_gateway(|| found.map(Ipv4Addr::from))
        };
        let there = Some([172, 17, 0, 1]);
        assert_eq!(with(&[], there), [""; 0]);
        assert_eq!(with(&["10.0.0.0/8"], there), ["10.0.0.0/8"]);
        assert_eq!(with(&["10.0.0.0/8", " Gateway"], there), ["10.0.0.0/8", "172.17.0.1"]);
        assert_eq!(with(&["10.0.0.0/8", "gateway"], None), ["10.0.0.0/8"]);
    }
}
