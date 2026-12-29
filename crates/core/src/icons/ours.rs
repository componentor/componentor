//! The set that every site has. Each is drawn for Componentor (record 0001, decision 61): a grid of 24 units, 2 of them free
//! around it, a line of 1.5, and the color of the text. A name never changes its meaning, because sites have it stored.
//! Marks of other companies aren't here: they are theirs to give, and no licence of theirs says that anyone may.
//!
//! They are data, in `crates/core/icons`: the drawings, and in each language what they're called.

use std::fmt::Write as _;
use std::sync::LazyLock;

use serde_json::Value as Json;

use crate::page::words::{LANGUAGES, Words, closest};

/// An icon in the set.
#[derive(Debug, PartialEq, Eq)]
pub struct Ours {
    /// Its name, which is what is stored.
    pub name: String,
    /// The line that it's drawn with, in the box `0 0 24 24`.
    pub path: String,
    /// Whether it points somewhere, so that it turns around in a language that is written from right to left.
    pub turns: bool,
}

struct Set {
    icons: Vec<Ours>,
    words: [Words; LANGUAGES.len()],
}

static SET: LazyLock<Set> = LazyLock::new(|| {
    // The files are built in, so a mistake in one is found by the first test.
    let list: Vec<Json> = serde_json::from_str(include_str!("../../icons/icons.json"))
        .unwrap_or_else(|error| panic!("the icons can't be read: {error}"));
    let text = |icon: &Json, key: &str| icon[key].as_str().unwrap_or_default().to_owned();
    let read = |file| Words::read(file).unwrap_or_else(|error| panic!("the names of the icons: {error}"));
    Set {
        icons: list
            .iter()
            .map(|icon| Ours {
                name: text(icon, "name"),
                path: text(icon, "path"),
                turns: icon["turns"] == true,
            })
            .collect(),
        words: [
            read(include_str!("../../icons/languages/en.ftl")),
            read(include_str!("../../icons/languages/nb.ftl")),
        ],
    }
});

/// All of them, in the order that they are offered.
#[must_use]
pub fn ours() -> &'static [Ours] {
    &SET.icons
}

/// The one called `name`.
#[must_use]
pub fn find(name: &str) -> Option<&'static Ours> {
    SET.icons.iter().find(|icon| icon.name == name)
}

impl Ours {
    /// What it's called in a language, and after the first comma other words that people look for it by.
    #[must_use]
    pub fn words(&self, language: &str) -> &'static str {
        SET.words[closest(language)].get(&self.name).unwrap_or_default()
    }

    /// Only what it's called.
    #[must_use]
    pub fn label(&self, language: &str) -> &'static str {
        self.words(language).split(',').next().unwrap_or_default()
    }

    /// Whether each word of `find` begins one of its words, in this language.
    #[must_use]
    pub fn is_about(&self, find: &str, language: &str) -> bool {
        let words = self.words(language).to_lowercase();
        let parts = words.split([',', ' ', '-']).filter(|word| !word.is_empty());
        let find = find.to_lowercase();
        find.split_whitespace()
            .all(|part| parts.clone().any(|word| word.starts_with(part)))
    }

    /// It as SVG. The page says how large it is.
    pub(crate) fn write(&self, html: &mut String, class: &str) {
        html.push_str("<svg");
        let class = match (class, self.turns) {
            ("", true) => "turns",
            ("icon", true) => "icon turns",
            (class, _) => class,
        };
        if !class.is_empty() {
            let _ = write!(html, " class=\"{class}\"");
        }
        let _ = write!(
            html,
            " viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"{}\"></path></svg>",
            self.path
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_only_a_line_and_has_a_name_in_every_language() {
        for icon in ours() {
            let is_line = icon
                .path
                .bytes()
                .all(|byte| byte.is_ascii_digit() || b"MmLlHhVvAaCcSsZz .-".contains(&byte));
            assert!(is_line && icon.path.starts_with(['M', 'm']), "{}", icon.name);
            let is_name = |byte: u8| byte.is_ascii_lowercase() || byte == b'-';
            assert!(icon.name.bytes().all(is_name), "{}", icon.name);
            assert_eq!(ours().iter().filter(|other| other.name == icon.name).count(), 1);
            for language in LANGUAGES {
                assert!(!icon.label(language).is_empty(), "{}", icon.name);
            }
        }
        for words in &SET.words {
            assert!(words.names().all(|name| find(name).is_some()));
        }
        assert_eq!(find("wheat").unwrap().label("nn"), "Hvete");
        assert!(find("nothing").is_none());
    }

    #[test]
    fn an_icon_is_found_by_the_words_about_it() {
        let cart = find("cart").unwrap();
        for (find, is_found) in [
            ("", true),
            ("sho", true),
            ("BUY shop", true),
            ("hop", false),
            ("shop cat", false),
        ] {
            assert_eq!(cart.is_about(find, "en"), is_found, "{find}");
        }
        assert!(cart.is_about("handle", "nb"));
    }
}
