//! Where a reference in a drawing leads.

use std::borrow::Cow;

use crate::refused::Found;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link<'a> {
    /// To a part of the same drawing, by its id. Empty when it leads nowhere.
    Inside(String),
    /// To code.
    Code,
    /// The file is in the reference itself. This is what comes after `data:`, which can have line breaks in it.
    Data(&'a str),
    /// To another address.
    Outside,
}

impl<'a> Link<'a> {
    pub fn new(text: &'a str) -> Self {
        let text = text.trim_matches(|char: char| char <= ' ');
        if text.is_empty() {
            return Self::Inside(String::new());
        }
        if let Some(id) = text.strip_prefix('#') {
            let id = &without_breaks(id);
            // An id that is still in code after this, such as `%2561`, leads nowhere.
            let id = decode(id).filter(|id| !id.contains('%'));
            return Self::Inside(id.unwrap_or_default());
        }
        let Some((scheme, rest)) = text.split_once(':') else {
            return Self::Outside;
        };
        match without_breaks(scheme).to_ascii_lowercase().as_str() {
            "javascript" | "vbscript" | "livescript" | "mocha" => Self::Code,
            "data" => Self::Data(rest),
            _ => Self::Outside,
        }
    }

    /// Why the drawing is blocked when this is something that a browser would fetch.
    pub const fn danger(&self) -> Option<Found> {
        match self {
            Self::Inside(_) | Self::Data(_) => None,
            Self::Code => Some(Found::CodeLink),
            Self::Outside => Some(Found::External),
        }
    }
}

/// Browsers leave these out wherever they are, so `java\nscript:` still runs.
fn without_breaks(text: &str) -> Cow<'_, str> {
    let is_break = |char: char| matches!(char, '\t' | '\n' | '\r');
    if text.contains(is_break) {
        Cow::Owned(text.replace(is_break, ""))
    } else {
        Cow::Borrowed(text)
    }
}

/// Undo `%20` and the like.
fn decode(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let [first, after @ ..] = rest {
        let coded = (*first == b'%')
            .then(|| after.get(..2))
            .flatten()
            .and_then(|two| u8::from_str_radix(std::str::from_utf8(two).ok()?, 16).ok());
        if let Some(byte) = coded {
            bytes.push(byte);
            rest = &after[2..];
        } else {
            bytes.push(*first);
            rest = after;
        }
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::Link;

    #[test]
    fn a_link_is_where_a_browser_would_go() {
        let inside = |id: &str| Link::Inside(id.into());
        for (text, link) in [
            ("#a", inside("a")),
            (" #a ", inside("a")),
            ("#a%20b", inside("a b")),
            ("#%2561", inside("")),
            ("", inside("")),
            ("javascript:alert(1)", Link::Code),
            (" \u{1}JavaScript:alert(1)", Link::Code),
            ("java\nscript:alert(1)", Link::Code),
            ("j\ta\rvascript:alert(1)", Link::Code),
            ("DATA:image/png,x", Link::Data("image/png,x")),
            ("https://example.com/a#b", Link::Outside),
            ("//example.com/a", Link::Outside),
            ("other.svg#a", Link::Outside),
            ("file:///etc/passwd", Link::Outside),
        ] {
            assert_eq!(Link::new(text), link, "{text:?}");
        }
    }
}
