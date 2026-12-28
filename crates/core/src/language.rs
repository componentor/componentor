//! Language tags (record 0004, decision 4).

use std::fmt;
use std::str::FromStr;

use crate::{Error, Result};

/// The most characters a language tag has.
pub const MAX_TAG: usize = 35;

/// A language tag as the web writes it (BCP 47), such as `nb`, `pt-BR` or `zh-Hant-TW`.
///
/// It holds a language, and perhaps a script, a region and variants. Upper and lower case mean the
/// same in a tag, so each has one spelling here, and two equal languages are always equal text.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LanguageTag(String);

impl LanguageTag {
    /// The tag as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether it's written from right to left. The script decides when the tag has one, and otherwise what the language is
    /// usually written with.
    #[must_use]
    pub fn is_right_to_left(&self) -> bool {
        const SCRIPTS: [&str; 10] = [
            "Adlm", "Arab", "Aran", "Hebr", "Mand", "Nkoo", "Rohg", "Samr", "Syrc", "Thaa",
        ];
        const LANGUAGES: [&str; 26] = [
            "ar", "arc", "arz", "azb", "bal", "bgn", "bqi", "ckb", "dv", "fa", "glk", "he", "khw", "ks", "lrc", "mzn",
            "nqo", "pnb", "prs", "ps", "rhg", "sd", "skr", "syr", "ug", "ur",
        ];
        let mut parts = self.0.split('-');
        let language = parts.next().unwrap_or_default();
        match parts
            .next()
            .filter(|part| part.len() == 4 && part.is_ascii() && part.as_bytes()[0].is_ascii_alphabetic())
        {
            Some(script) => SCRIPTS.contains(&script),
            None => LANGUAGES.contains(&language) || matches!(language, "iw" | "yi" | "ji"),
        }
    }

    /// Whether `text` is a tag in its one spelling, as every stored tag is.
    #[must_use]
    pub fn is_canonical(text: &str) -> bool {
        text.parse::<Self>().is_ok_and(|tag| tag.0 == text)
    }
}

impl fmt::Display for LanguageTag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for LanguageTag {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        canonical(text)
            .filter(|tag| tag.len() <= MAX_TAG)
            .map(Self)
            .ok_or_else(|| Error::Invalid(format!("`{text}` is not a language tag")))
    }
}

fn canonical(text: &str) -> Option<String> {
    let letters = |part: &str, sizes: std::ops::RangeInclusive<usize>| {
        sizes.contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_alphabetic())
    };
    let mut parts = text.split('-').peekable();
    let language = parts.next().filter(|part| letters(part, 2..=3))?;
    let mut tag = vec![language.to_ascii_lowercase()];
    if let Some(script) = parts.next_if(|part| letters(part, 4..=4)) {
        let (first, rest) = script.split_at(1);
        tag.push(first.to_ascii_uppercase() + &rest.to_ascii_lowercase());
    }
    let is_area = |part: &str| part.len() == 3 && part.bytes().all(|byte| byte.is_ascii_digit());
    if let Some(region) = parts.next_if(|part| letters(part, 2..=2) || is_area(part)) {
        tag.push(region.to_ascii_uppercase());
    }
    for variant in parts {
        let starts_with_digit = variant.bytes().next().is_some_and(|byte| byte.is_ascii_digit());
        let fits = (5..=8).contains(&variant.len()) || (variant.len() == 4 && starts_with_digit);
        let variant = variant.to_ascii_lowercase();
        if !fits || !variant.bytes().all(|byte| byte.is_ascii_alphanumeric()) || tag.contains(&variant) {
            return None;
        }
        tag.push(variant);
    }
    Some(tag.join("-"))
}

#[cfg(test)]
mod tests {
    use super::LanguageTag;

    #[test]
    fn a_tag_has_one_spelling() {
        for (written, expected) in [
            ("nb", "nb"),
            ("NB", "nb"),
            ("pt-br", "pt-BR"),
            ("ZH-hANT-tw", "zh-Hant-TW"),
            ("es-419", "es-419"),
            ("sl-Rozaj", "sl-rozaj"),
            ("de-CH-1901", "de-CH-1901"),
            ("yue", "yue"),
        ] {
            assert_eq!(written.parse::<LanguageTag>().unwrap().as_str(), expected);
            assert_eq!(LanguageTag::is_canonical(written), written == expected, "{written}");
        }
    }

    #[test]
    fn a_tag_knows_which_way_it_is_written() {
        for tag in ["ar", "he-IL", "fa", "ur-PK", "ckb", "yi", "pa-Arab", "az-Arab-IR", "ug"] {
            assert!(tag.parse::<LanguageTag>().unwrap().is_right_to_left(), "{tag}");
        }
        for tag in ["en", "nb", "ja", "ar-Latn", "ku", "pa", "de-1901", "ks-Deva"] {
            assert!(!tag.parse::<LanguageTag>().unwrap().is_right_to_left(), "{tag}");
        }
    }

    #[test]
    fn what_is_not_a_tag_is_refused() {
        for text in [
            "",
            "n",
            "norsk",
            "nb_NO",
            "nb-",
            "-nb",
            "nb--NO",
            "nb NO",
            "nb-NO-NO",
            "en-u-ca-buddhist",
            "x-mine",
            "sl-rozaj-rozaj",
            "de-abcd-ab-abc",
            "å",
            "nb-æøåæø",
            "de-1901-1902-1903-1904-1905-1906-1907-1908",
        ] {
            assert!(text.parse::<LanguageTag>().is_err(), "{text:?}");
        }
    }

    /// Whatever the case of each letter, the same language is the same text, and reading it again
    /// changes nothing.
    #[test]
    fn case_never_makes_another_language() {
        for tag in ["nb", "pt-BR", "zh-Hant-TW", "sl-IT-rozaj"] {
            for mask in 0_u32..1 << tag.len() {
                let written: String = tag
                    .chars()
                    .enumerate()
                    .map(|(index, char)| {
                        if mask >> index & 1 == 1 {
                            char.to_ascii_uppercase()
                        } else {
                            char.to_ascii_lowercase()
                        }
                    })
                    .collect();
                assert_eq!(written.parse::<LanguageTag>().unwrap().as_str(), tag);
            }
        }
    }
}
