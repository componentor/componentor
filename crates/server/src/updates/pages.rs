//! Asking a site on this computer for pages, to see whether it works.

use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs as _};
use std::time::Duration;

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;
use tokio::time::{sleep, timeout};

/// Whether the program is well.
pub const UP: &str = "/up";
/// Whether the site is: its front page, and the first one of the dashboard.
pub const OF_THE_SITE: [&str; 2] = ["/", "/dashboard/sign-in"];
/// How long one page may take.
pub const TO_ANSWER: Duration = Duration::from_secs(30);

/// A site can have any page, or none, at its first address. Only a failure of the program counts.
pub const fn is_failure(status: u16) -> bool {
    status >= 500
}

/// The pages that a site answers with a failure already. A new version that does the same isn't to blame.
pub async fn failing(address: &str, host: &str) -> Vec<String> {
    let mut failing = Vec::new();
    for page in OF_THE_SITE {
        if let Ok(Ok(status)) = timeout(TO_ANSWER, ask(address, host, page)).await
            && is_failure(status)
        {
            failing.push(page.to_owned());
        }
    }
    failing
}

/// Ask for a page, and say with which number it was answered.
pub async fn ask(address: &str, host: &str, page: &str) -> io::Result<u16> {
    let address = here(address)?;
    let mut stream = loop {
        match TcpStream::connect(address).await {
            Ok(stream) => break stream,
            // Too many at once. Whoever asked us to wait has a limit for all of this.
            Err(error) if error.kind() == io::ErrorKind::ConnectionReset => sleep(Duration::from_millis(100)).await,
            Err(error) => return Err(error),
        }
    };
    let request =
        format!("GET {page} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: Componentor\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await?;
    let mut answer = Vec::new();
    // Only the first line.
    stream.take(64).read_to_end(&mut answer).await?;
    let text = String::from_utf8_lossy(&answer);
    let status = text
        .strip_prefix("HTTP/1.1 ")
        .and_then(|rest| rest.get(..3)?.parse().ok());
    status.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "that is no answer"))
}

/// The address that a server on this computer has. One that listens on all of them has this one too.
fn here(address: &str) -> io::Result<SocketAddr> {
    let mut address = address
        .to_socket_addrs()?
        .next()
        .ok_or_else(|| io::Error::from(io::ErrorKind::AddrNotAvailable))?;
    if address.ip().is_unspecified() {
        address.set_ip(if address.is_ipv4() {
            Ipv4Addr::LOCALHOST.into()
        } else {
            Ipv6Addr::LOCALHOST.into()
        });
    }
    Ok(address)
}

#[cfg(test)]
mod tests {
    use super::here;

    #[test]
    fn a_server_on_all_addresses_is_asked_on_this_computer() {
        for (listens, asked) in [
            ("0.0.0.0:8000", "127.0.0.1:8000"),
            ("[::]:8000", "[::1]:8000"),
            ("127.0.0.1:81", "127.0.0.1:81"),
        ] {
            assert_eq!(here(listens).unwrap().to_string(), asked);
        }
        assert!(here("nonsense").is_err());
    }
}
