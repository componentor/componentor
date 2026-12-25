//! Addresses as people read them before they decide about a link that an AI tool changed.
//!
//! An address can be made to look like another one. So the website is told apart from the rest, characters that can't
//! be seen or that turn the text around are written out, and where the browser really goes is said when that isn't
//! what it looks like.

use serde::Serialize;
use serde_json::{Value as Json, json};
use url::Url;

use crate::hidden::is_hidden;

/// An address in parts, to show as text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Shown {
    /// What comes before the website, such as `https://`.
    before: String,
    /// The website. Empty for anything that isn't on one.
    host: String,
    /// The rest.
    after: String,
    /// The website that a browser goes to, when that is written in another way: `xn--` and more for one with other
    /// letters than a to z.
    goes_to: Option<String>,
}

impl Shown {
    pub fn of(address: &str) -> Self {
        let (before, host, after) = parts(address);
        let real = Url::parse(address).ok();
        let real = real.as_ref().filter(|url| url.has_authority()).and_then(Url::host_str);
        let goes_to = real.filter(|real| !real.eq_ignore_ascii_case(host));
        Self {
            before: written_out(before),
            host: written_out(host),
            after: written_out(after),
            goes_to: goes_to.map(str::to_owned),
        }
    }
}

/// An address on one line of text.
pub fn plain(address: &str) -> String {
    let Shown {
        before,
        host,
        after,
        goes_to,
    } = Shown::of(address);
    let real = goes_to.map(|host| format!(" ({host})")).unwrap_or_default();
    format!("{before}{host}{after}{real}")
}

/// Add how their addresses are shown to the changed links in `list`.
pub fn show_links<'a>(list: impl Iterator<Item = &'a mut Json>) {
    for one in list {
        for link in one.get_mut("links").and_then(Json::as_array_mut).into_iter().flatten() {
            let side = |name: &str| link[name].as_str().map(Shown::of);
            link["shown"] = json!({ "was": side("was"), "now": side("now") });
        }
    }
}

/// The marks of an entry with how addresses are shown.
pub fn in_marks(mut marks: Json) -> Json {
    let all = marks["marks"].as_array_mut().into_iter().flatten();
    show_links(all.filter_map(|mark| mark["did"].as_array_mut()).flatten());
    marks
}

/// The website in an address, and what is before and after it.
fn parts(address: &str) -> (&str, &str, &str) {
    let Some(start) = address.find("://").map(|at| at + 3) else {
        return ("", "", address);
    };
    if !address[..start]
        .bytes()
        .all(|byte| byte.is_ascii_alphabetic() || b":/".contains(&byte))
    {
        return ("", "", address);
    }
    // Browsers take a backslash for a slash.
    let end = address[start..].find(['/', '\\', '?', '#']);
    let end = end.map_or(address.len(), |at| start + at);
    // What is before the last @ is a name to sign in with, however much it looks like a website.
    let start = address[start..end].rfind('@').map_or(start, |at| start + at + 1);
    let host = &address[start..end];
    let port = host
        .rfind(':')
        .filter(|at| host[at + 1..].bytes().all(|byte| byte.is_ascii_digit()));
    let end = port.map_or(end, |at| start + at);
    (&address[..start], &address[start..end], &address[end..])
}

/// `text` with everything that isn't seen, or that changes how the rest is seen, as a browser would send it.
fn written_out(text: &str) -> String {
    let mut all = String::with_capacity(text.len());
    for character in text.chars() {
        if !is_hidden(character) && !character.is_whitespace() {
            all.push(character);
        } else {
            let mut bytes = [0; 4];
            for byte in character.encode_utf8(&mut bytes).bytes() {
                all.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Shown, in_marks, plain};

    #[track_caller]
    fn check(address: &str, before: &str, host: &str, after: &str, goes_to: Option<&str>) {
        let wanted = Shown {
            before: before.into(),
            host: host.into(),
            after: after.into(),
            goes_to: goes_to.map(str::to_owned),
        };
        assert_eq!(Shown::of(address), wanted);
    }

    #[test]
    fn the_website_is_told_apart_from_what_only_looks_like_one() {
        check(
            "https://example.com/a?b=c#d",
            "https://",
            "example.com",
            "/a?b=c#d",
            None,
        );
        check("HTTP://Example.com:8080", "HTTP://", "Example.com", ":8080", None);
        check(
            "https://bank.example.evil.example/bank.example",
            "https://",
            "bank.example.evil.example",
            "/bank.example",
            None,
        );
        check(
            "https://bank.example@evil.example/",
            "https://bank.example@",
            "evil.example",
            "/",
            None,
        );
        check(
            r"https://evil.example\@bank.example/",
            "https://",
            "evil.example",
            r"\@bank.example/",
            None,
        );
        for plain in [
            "/about",
            "#top",
            "mailto:post@example.com",
            "tel:+4712345678",
            "/x?to=https://bank.example",
        ] {
            check(plain, "", "", plain, None);
        }
    }

    #[test]
    fn other_letters_are_shown_with_where_they_lead() {
        check(
            "https://bl\u{e5}b\u{e6}r.no/br\u{f8}d",
            "https://",
            "bl\u{e5}b\u{e6}r.no",
            "/br\u{f8}d",
            Some("xn--blbr-roah.no"),
        );
        // A Cyrillic letter in a Latin name, letters of full width, and a number for an address.
        check(
            "https://gem\u{456}ni.com",
            "https://",
            "gem\u{456}ni.com",
            "",
            Some("xn--gemni-p2e.com"),
        );
        check(
            "https://\u{ff45}vil.com",
            "https://",
            "\u{ff45}vil.com",
            "",
            Some("evil.com"),
        );
        check("http://2130706433/", "http://", "2130706433", "/", Some("127.0.0.1"));
    }

    #[test]
    fn what_is_not_seen_is_written_out() {
        check(
            "https://example.com/\u{202e}gpj.exe\u{200b}",
            "https://",
            "example.com",
            "/%E2%80%AEgpj.exe%E2%80%8B",
            None,
        );
        assert_eq!(
            plain("https://\u{e5}.no/\u{202e}"),
            "https://\u{e5}.no/%E2%80%AE (xn--5ca.no)"
        );
        // Letters that are read from the right are letters. The page shows them in the order they are written.
        assert_eq!(plain("/\u{5d0}\u{5d1}"), "/\u{5d0}\u{5d1}");
    }

    #[test]
    fn marks_get_what_is_shown() {
        let link = json!({ "text": "here", "was": null, "now": "https://example.com" });
        let marks =
            in_marks(json!({ "marks": [{ "did": [{ "what": "text", "links": [link] }, { "what": "moved" }] }] }));
        let link = &marks["marks"][0]["did"][0]["links"][0];
        assert_eq!(link["shown"]["was"], json!(null));
        assert_eq!(link["shown"]["now"]["host"], "example.com");
        assert_eq!(marks["marks"][0]["did"][1], json!({ "what": "moved" }));
    }
}
