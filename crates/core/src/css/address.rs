//! What can be in `url()`: files of the site itself, and nothing else.
//!
//! A picture of the library is written as its id, `url("picture:…")`. So it goes on being the same one when its file is replaced,
//! when the site moves, and after a backup is put back. And the library knows that it's in use.

use crate::Id;

/// What comes before the id of a picture.
pub const PICTURE: &str = "picture:";

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Address {
    Picture(Id),
    /// A file of the site, or something on the page itself, such as `#mask`.
    Own(String),
}

pub(super) fn read(text: &str) -> Result<Address, String> {
    let text = text.trim();
    let lower = text.to_ascii_lowercase();
    if lower.starts_with(PICTURE) {
        let id = text[PICTURE.len()..].trim().parse().ok();
        return id.map(Address::Picture).ok_or_else(|| {
            format!(
                "`{}` is no picture of the library. Choose one, and its address is written for you",
                brief(text)
            )
        });
    }
    if let Some(name) = text.strip_prefix('#') {
        let is_name = |letter: char| letter.is_alphanumeric() || "-_".contains(letter);
        if !name.is_empty() && name.chars().all(is_name) {
            return Ok(Address::Own(text.to_owned()));
        }
    }
    // `/media/<key>/<file>`, as it's in the address of a picture on the site.
    if let Some(file) = text.strip_prefix("/media/") {
        let parts: Vec<&str> = file.split('/').collect();
        let is_part = |part: &&str| {
            !part.is_empty()
                && !part.starts_with('.')
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
        };
        if parts.len() == 2 && parts.iter().all(is_part) {
            return Ok(Address::Own(text.to_owned()));
        }
    }
    let says = if lower.starts_with("data:") {
        "a file can't be written into the CSS itself. Put it in the library, and choose it from there"
    } else if lower.starts_with("//") || lower.contains("://") {
        "a page never gets anything from other websites. Put the file in the library, and choose it from there"
    } else {
        "`url()` takes a picture of the library, as in `url(\"picture:…\")`"
    };
    Err(says.to_owned())
}

/// The start of a text, for a message.
pub(super) fn brief(text: &str) -> String {
    let mut words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.chars().count() > 40 {
        words = words.chars().take(39).chain(['…']).collect();
    }
    words.replace('`', "'")
}
