//! Mail servers in the owner's own network, such as on the same machine (record 0018, Decision 22). Only whoever runs the
//! server can allow one, with its exact name and port in `COMPONENTOR_MAIL_SERVERS`. Nobody can do that in the dashboard,
//! and no plugin can ask for it.

use std::net::IpAddr;
use std::str::FromStr;

use laravel::config::Section;

use super::is_public;

#[derive(Debug, Section)]
pub struct Allowed {
    /// Such as `localhost:25, mail.office.lan:587`.
    #[env("COMPONENTOR_MAIL_SERVERS")]
    pub mail_servers: Option<MailServers>,
}

/// Names as somebody types them in the settings, each with one port.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MailServers(Vec<(String, u16)>);

impl MailServers {
    pub(super) fn has(&self, name: &str, port: u16) -> bool {
        self.0.iter().any(|(one, on)| one == name && *on == port)
    }

    pub(super) fn has_name(&self, name: &str) -> bool {
        self.0.iter().any(|(one, _)| one == name)
    }
}

impl FromStr for MailServers {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let one = |text: &str| {
            let (name, port) = text.rsplit_once(':')?;
            // As an address of version 6 is written with a port.
            let name = name
                .strip_prefix('[')
                .and_then(|name| name.strip_suffix(']'))
                .unwrap_or(name);
            let port = port.parse().ok().filter(|port| *port > 0)?;
            is_host(name).then(|| (name.to_ascii_lowercase(), port))
        };
        let all = text.split(',').map(str::trim).filter(|text| !text.is_empty());
        let all = all.map(|text| one(text).ok_or_else(|| format!("`{text}` isn't a name and a port, as localhost:25")));
        all.collect::<Result<_, _>>().map(Self)
    }
}

/// Whether this can be the name of a computer in any network, or its address.
pub(super) fn is_host(name: &str) -> bool {
    let is_part = |part: &str| {
        (1..=63).contains(&part.len())
            && !part.starts_with('-')
            && !part.ends_with('-')
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    };
    name.parse::<IpAddr>().is_ok() || (name.len() <= 253 && name.split('.').all(is_part))
}

/// Whether a mail server that is allowed can be at this address: on the internet, in an ordinary network, or on this
/// computer. Never where a cloud gives its servers their keys, whatever name leads there.
pub(super) fn can_be_at(ip: IpAddr) -> bool {
    const KEYS_OF_CLOUDS: [&str; 5] = [
        "100.100.100.200",
        "192.0.0.192",
        "168.63.129.16",
        "fd00:ec2::254",
        "fd20:ce::254",
    ];
    let ip = ip.to_canonical();
    if KEYS_OF_CLOUDS.iter().any(|known| known.parse() == Ok(ip)) {
        return false;
    }
    is_public(ip)
        || match ip {
            // 100.64.0.0/10 is what some networks between the owner's own computers use.
            IpAddr::V4(v4) => {
                v4.is_loopback() || v4.is_private() || (v4.octets()[0] == 100 && v4.octets()[1] & 0xc0 == 64)
            }
            IpAddr::V6(v6) => v6.is_loopback() || v6.is_unique_local(),
        }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_has_exact_names_and_ports() {
        let list: MailServers = "localhost:25, Mail.Office.lan:587,[::1]:2525, 10.0.0.5:1025,"
            .parse()
            .unwrap();
        for (name, port) in [
            ("localhost", 25),
            ("mail.office.lan", 587),
            ("::1", 2525),
            ("10.0.0.5", 1025),
        ] {
            assert!(list.has(name, port) && list.has_name(name), "{name}");
        }
        assert!(!list.has("localhost", 26) && !list.has("office.lan", 587) && !list.has_name("10.0.0.6"));
        for wrong in [
            "localhost",
            "localhost:0",
            "localhost:70000",
            "*:25",
            "10.0.0.0/8:25",
            "http://a:25",
            ":25",
        ] {
            assert!(wrong.parse::<MailServers>().is_err(), "{wrong}");
        }
    }

    #[test]
    fn no_allowed_server_is_where_clouds_keep_keys() {
        for fine in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.1.5",
            "172.20.0.1",
            "100.64.0.9",
            "::1",
            "fd12::5",
            "8.8.8.8",
        ] {
            assert!(can_be_at(fine.parse().unwrap()), "{fine}");
        }
        for never in [
            "169.254.169.254",
            "169.254.1.1",
            "::ffff:169.254.169.254",
            "fd00:ec2::254",
            "fd20:ce::254",
            "100.100.100.200",
            "192.0.0.192",
            "168.63.129.16",
            "fe80::1",
            "0.0.0.0",
            "::",
            "224.0.0.1",
            "255.255.255.255",
        ] {
            assert!(!can_be_at(never.parse().unwrap()), "{never}");
        }
    }
}
