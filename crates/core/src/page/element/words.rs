//! The texts of an element: its name, and what its settings are called. They are Fluent files, as everywhere else
//! (record 0004, decision 24), but only the simplest part of it: a name, and a text without anything to fill in. That
//! is all an element needs, it can be read without a library, and nothing in it can go wrong when it's shown.

use std::collections::BTreeMap;

/// The languages that our own elements have. The first is the one that others fall back to.
pub const LANGUAGES: [&str; 2] = ["en", "nb"];

/// The one of [`LANGUAGES`] that is closest to a language tag.
pub(crate) fn closest(tag: &str) -> usize {
    let language = tag.split('-').next().unwrap_or_default();
    usize::from(["nb", "nn", "no"].iter().any(|one| language.eq_ignore_ascii_case(one)))
}

/// Texts by their names, in one language.
#[derive(Debug, Default)]
pub(crate) struct Words(BTreeMap<String, String>);

impl Words {
    /// Read a file. An error says what is wrong in which line.
    pub fn read(file: &str) -> Result<Self, String> {
        let mut texts = BTreeMap::new();
        let mut last: Option<String> = None;
        for (index, line) in file.lines().enumerate() {
            let wrong = |what: &str| format!("line {}: {what}", index + 1);
            if line.trim().is_empty() || line.starts_with('#') {
                last = None;
                continue;
            }
            if line.contains(['{', '}']) {
                return Err(wrong("nothing can be filled in here"));
            }
            if line.starts_with(' ') {
                let name = last.as_ref().ok_or_else(|| wrong("it belongs to no text"))?;
                let text: &mut String = texts.get_mut(name).ok_or_else(|| wrong("it belongs to no text"))?;
                text.push(' ');
                text.push_str(line.trim());
                continue;
            }
            let (name, text) = line.split_once('=').ok_or_else(|| wrong("it has no ="))?;
            let name = name.trim().to_owned();
            let is_name = name.starts_with(|first: char| first.is_ascii_lowercase())
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
            if !is_name || text.trim().is_empty() {
                return Err(wrong("a text is written as name = text"));
            }
            if texts.insert(name.clone(), text.trim().to_owned()).is_some() {
                return Err(wrong("there is one with this name already"));
            }
            last = Some(name);
        }
        Ok(Self(texts))
    }

    /// The text called `name`.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str)
    }

    #[cfg(test)]
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_with_texts_is_read_or_says_what_is_wrong() {
        let words = Words::read("# A comment\nname = Section\n\nabout = One = two,\n    and three\n").unwrap();
        assert_eq!(words.get("name"), Some("Section"));
        assert_eq!(words.get("about"), Some("One = two, and three"));
        assert_eq!(words.get("other"), None);
        for wrong in [
            "name",
            "name =",
            "Name = x",
            "  more",
            "a = 1\na = 2",
            "a = { $b }",
            "a = 1\n\n  more",
        ] {
            assert!(Words::read(wrong).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn norwegian_of_every_kind_is_norwegian() {
        assert_eq!(
            ["nb", "nn-NO", "no", "en", "de", "ar", ""].map(closest),
            [1, 1, 1, 0, 0, 0, 0]
        );
    }
}
