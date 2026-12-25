//! Where a tool may have people sent back to, with the code that connects it.
//!
//! The address must be exactly one that the tool named before. The one exception is a program on this computer
//! (RFC 8252, section 7.3): it gets a free port each time, so the port doesn't count there.

use laravel::http::client::reqwest::Url;

/// The longest address, in bytes.
const LONGEST: usize = 1_000;

/// Whether an address is on the computer of whoever opens it.
pub(super) fn is_this_computer(url: &Url) -> bool {
    matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

/// Read an address that people could be sent back to. `None` for one that we never send anyone to.
///
/// A scheme of an app's own, such as `example://`, isn't one: any other app can take it.
#[must_use]
pub fn read(address: &str) -> Option<Url> {
    if address.len() > LONGEST {
        return None;
    }
    let url = Url::parse(address).ok()?;
    // Written in the one way that every program reads alike. So what we compare and show is where browsers go.
    let same = url.as_str() == address || url.as_str().strip_suffix('/') == Some(address);
    let safe = match url.scheme() {
        "https" => true,
        "http" => is_this_computer(&url),
        _ => false,
    };
    let plain = url.username().is_empty() && url.password().is_none() && url.fragment().is_none();
    (same && safe && plain && url.host_str().is_some()).then_some(url)
}

/// Whether `asked` is one of the addresses that the tool named.
#[must_use]
pub fn is_known(asked: &str, known: &[String]) -> bool {
    let Some(asked_url) = read(asked) else {
        return false;
    };
    known.iter().any(|known| {
        known == asked
            || (is_this_computer(&asked_url)
                && without_port(&asked_url) == read(known).and_then(|url| without_port(&url)))
    })
}

fn without_port(url: &Url) -> Option<Url> {
    let mut url = url.clone();
    (url.scheme() == "http" && url.set_port(None).is_ok()).then_some(url)
}

/// Whether people would be sent to a program on their own computer.
#[must_use]
pub fn leads_to_this_computer(address: &str) -> bool {
    read(address).is_some_and(|url| is_this_computer(&url))
}

/// The name of the site that people would be sent to.
#[must_use]
pub fn host(address: &str) -> String {
    let url = Url::parse(address).ok();
    let host = url.as_ref().and_then(Url::host_str);
    host.unwrap_or_default().to_owned()
}

/// The address with an answer added after the `?`.
#[must_use]
pub fn with_answer(address: &str, answer: &[(&str, &str)]) -> Option<String> {
    let mut url = read(address)?;
    url.query_pairs_mut().extend_pairs(answer);
    Some(url.into())
}

#[cfg(test)]
mod tests {
    use super::{is_known, read, with_answer};

    #[test]
    fn people_are_never_sent_to_an_unsafe_address() {
        for good in [
            "https://claude.ai/api/mcp/auth_callback",
            "https://example.com",
            "https://example.com/a?b=c",
            "http://localhost:3118/callback",
            "http://127.0.0.1/callback",
            "http://[::1]:5000/callback",
        ] {
            assert!(read(good).is_some(), "{good}");
        }
        for bad in [
            "",
            "/callback",
            "http://example.com/callback",
            "http://localhost.example.com/callback",
            "http://localhost@example.com/callback",
            "https://claude.ai@example.com/callback",
            "https://example.com/callback#part",
            "https://example.com\\@claude.ai/",
            "https:/example.com/callback",
            "https://example.com/a/../b",
            "HTTPS://example.com/callback",
            "https://example.com/callback\n",
            " https://example.com/callback",
            "javascript:alert(1)",
            "data:text/html,x",
            "cursor://callback",
        ] {
            assert!(read(bad).is_none(), "{bad:?}");
        }
        assert!(read(&format!("https://example.com/{}", "a".repeat(1_000))).is_none());
    }

    #[test]
    fn an_address_is_known_only_if_it_is_the_same() {
        let known = [
            "https://claude.ai/callback".to_owned(),
            "https://a.example/?x=1".to_owned(),
        ];
        assert!(is_known("https://claude.ai/callback", &known));
        for other in [
            "https://claude.ai/callback/",
            "https://claude.ai/callback2",
            "https://claude.ai/callback?next=https://evil.example",
            "https://claude.ai/Callback",
            "https://claude.ai:444/callback",
            "https://claude.ai.evil.example/callback",
            "https://sub.claude.ai/callback",
            "http://claude.ai/callback",
            "https://a.example/?x=2",
            "https://a.example/",
        ] {
            assert!(!is_known(other, &known), "{other}");
        }
    }

    #[test]
    fn only_the_port_of_a_program_on_this_computer_may_change() {
        let known = [
            "http://localhost/callback".to_owned(),
            "http://127.0.0.1:1000/callback".to_owned(),
        ];
        assert!(is_known("http://localhost:3118/callback", &known));
        assert!(is_known("http://localhost/callback", &known));
        assert!(is_known("http://127.0.0.1:2000/callback", &known));
        for other in [
            "http://localhost:3118/other",
            "http://localhost:3118/callback?x=1",
            "https://localhost:3118/callback",
            "http://[::1]:3118/callback",
        ] {
            assert!(!is_known(other, &known), "{other}");
        }
    }

    #[test]
    fn an_answer_keeps_what_the_address_had() {
        let answer = with_answer(
            "https://a.example/back?x=1",
            &[("state", "a&b=c"), ("iss", "https://b.example")],
        );
        assert_eq!(
            answer.as_deref(),
            Some("https://a.example/back?x=1&state=a%26b%3Dc&iss=https%3A%2F%2Fb.example")
        );
    }
}
