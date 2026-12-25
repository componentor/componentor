//! What a site name may be (record 0003, Decisions 21 and 22). It knows nothing of the database or of pages.
//!
//! A name is never changed silently. Capitals and spaces around it are the only things [`Name::parse`] puts right,
//! because an address reads the same either way. Everything else is a [`Problem`], and [`ideas`] has names to choose
//! instead.

mod words;

use std::fmt;

use laravel::str::Str;

use words::Refused;

pub const SHORTEST: usize = 3;
pub const LONGEST: usize = 40;

/// Nobody types more than this on purpose, and we don't look at the rest for an idea.
const LOOKED_AT: usize = 200;

/// Where the sites will be (Decision 2).
pub const DOMAIN: &str = "componentor.app";

/// A name that anyone may have, if it's free.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name(String);

/// Why something can't be a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Empty,
    /// It has something else than `a` to `z`, `0` to `9` and hyphens.
    Characters,
    /// A hyphen is first or last, or there are two in a row. That also rules out the `xn--` names, which browsers
    /// show as letters of other alphabets.
    Hyphens,
    TooShort,
    TooLong,
    NoLetter,
    /// It has a technical meaning, or would seem to be ours, or looks like such a name.
    Official,
    /// It's an offensive word or a well-known brand. A person can look at it.
    ForAPerson,
}

impl Name {
    pub fn parse(typed: &str) -> Result<Self, Problem> {
        let name = typed.trim().to_ascii_lowercase();
        check_shape(&name)?;
        match words::refused(&name) {
            Some(Refused::Official) => Err(Problem::Official),
            Some(Refused::ForAPerson) => Err(Problem::ForAPerson),
            None => Ok(Self(name)),
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

fn check_shape(name: &str) -> Result<(), Problem> {
    let is_letter = |byte: u8| byte.is_ascii_lowercase();
    if name.is_empty() {
        return Err(Problem::Empty);
    }
    if !name
        .bytes()
        .all(|byte| is_letter(byte) || byte.is_ascii_digit() || byte == b'-')
    {
        return Err(Problem::Characters);
    }
    if name.starts_with('-') || name.ends_with('-') || name.contains("--") {
        return Err(Problem::Hyphens);
    }
    if name.len() < SHORTEST {
        return Err(Problem::TooShort);
    }
    if name.len() > LONGEST {
        return Err(Problem::TooLong);
    }
    if !name.bytes().any(is_letter) {
        return Err(Problem::NoLetter);
    }
    Ok(())
}

/// Names like what someone typed, the closest first. All of them are allowed, but any of them can be taken. None if
/// what they typed is refused for what it means: a variation of that is no better.
#[must_use]
pub fn ideas(typed: &str) -> Vec<Name> {
    let base = closest(typed);
    if base.is_empty() || words::refused(&base).is_some() {
        return Vec::new();
    }
    let mut ideas: Vec<Name> = Vec::new();
    for (before, after) in [
        ("", ""),
        ("my-", ""),
        ("", "-online"),
        ("the-", ""),
        ("", "-home"),
        ("", "-2"),
        ("", "-3"),
        ("", "-4"),
    ] {
        let room = LONGEST - before.len() - after.len();
        let idea = Name::parse(&format!("{before}{}{after}", shorten(&base, room)));
        // The name that they typed isn't an idea.
        if let Ok(idea) = idea
            && idea.as_str() != typed.trim().to_ascii_lowercase()
            && !ideas.contains(&idea)
        {
            ideas.push(idea);
        }
    }
    ideas
}

/// What someone probably meant, in the characters that a name can have: `Kafé Åsen` is `kafe-asen`. It can still be
/// too short or too long.
fn closest(typed: &str) -> String {
    let typed: String = typed.trim().chars().take(LOOKED_AT).collect();
    let typed = typed.ascii().to_ascii_lowercase();
    // Someone may type the whole address.
    let typed = typed.trim_start_matches("https://").trim_end_matches('/');
    let typed = typed.strip_suffix(DOMAIN).unwrap_or(typed);

    let mut name = String::with_capacity(typed.len());
    for letter in typed.chars() {
        if letter.is_ascii_alphanumeric() {
            name.push(letter);
        } else if !matches!(letter, '\'' | '"') && !name.is_empty() && !name.ends_with('-') {
            name.push('-');
        }
    }
    name.trim_end_matches('-').to_owned()
}

/// At most `most` characters, without half a word at the end if there's a whole one before it.
fn shorten(name: &str, most: usize) -> &str {
    if name.len() <= most {
        return name;
    }
    // It's all ASCII. If the next character is a hyphen, the last word is whole.
    let cut = name[..=most].rfind('-').filter(|cut| *cut >= SHORTEST);
    name[..cut.unwrap_or(most)].trim_end_matches('-')
}

#[cfg(test)]
mod tests {
    use super::{Name, Problem, ideas};

    fn problem(typed: &str) -> Option<Problem> {
        Name::parse(typed).err()
    }

    #[track_caller]
    fn assert_ideas(typed: &str, first: &str) {
        let ideas = ideas(typed);
        assert_eq!(ideas.first().map(Name::as_str), Some(first), "{typed:?}: {ideas:?}");
    }

    #[test]
    fn a_name_has_letters_digits_and_single_hyphens() {
        for name in [
            "bakery",
            "abc",
            "a1b",
            "my-shop",
            "myshop",
            "a-b-c",
            "24seven",
            "7-11-oslo",
        ] {
            assert_eq!(Name::parse(name).unwrap().as_str(), name);
        }
        for (typed, expected) in [
            ("", Problem::Empty),
            (" \t\n", Problem::Empty),
            ("ab", Problem::TooShort),
            ("-abc", Problem::Hyphens),
            ("abc-", Problem::Hyphens),
            ("a--b", Problem::Hyphens),
            ("xn--kaf-dma", Problem::Hyphens),
            ("-", Problem::Hyphens),
            ("2026", Problem::NoLetter),
            ("20-26", Problem::NoLetter),
            ("kafé", Problem::Characters),
            ("my shop", Problem::Characters),
            ("my_shop", Problem::Characters),
            ("my.shop", Problem::Characters),
            ("my\0shop", Problem::Characters),
            ("<script>", Problem::Characters),
            // A Cyrillic letter, a full-width one and the sign for kelvin. None of them is lowered to ours.
            ("b\u{0430}kery", Problem::Characters),
            ("\u{ff42}akery", Problem::Characters),
            ("ba\u{212a}ery", Problem::Characters),
            // Nothing that can't be seen gets through.
            ("bak\u{200b}ery", Problem::Characters),
            ("bakery\u{202e}", Problem::Characters),
        ] {
            assert_eq!(problem(typed), Some(expected), "{typed:?}");
        }
    }

    #[test]
    fn it_has_3_to_40_characters() {
        for (length, expected) in [
            (2, Some(Problem::TooShort)),
            (3, None),
            (40, None),
            (41, Some(Problem::TooLong)),
            (100_000, Some(Problem::TooLong)),
        ] {
            assert_eq!(problem(&"x".repeat(length)), expected, "{length}");
        }
    }

    #[test]
    fn only_capitals_and_spaces_around_it_are_put_right() {
        assert_eq!(Name::parse("  Bakery\n").unwrap().as_str(), "bakery");
        assert_eq!(Name::parse("BAKERY-2").unwrap().as_str(), "bakery-2");
    }

    #[test]
    fn everything_else_gets_an_idea() {
        for (typed, first) in [
            ("kafé", "kafe"),
            ("Kafé Åsen", "kafe-asen"),
            ("Rødgrød & Søn", "rodgrod-son"),
            ("straße", "strasse"),
            ("Ann's shop", "anns-shop"),
            ("my_shop", "my-shop"),
            ("--my--shop--", "my-shop"),
            ("bakery.componentor.app", "bakery"),
            ("https://bakery.componentor.app/", "bakery"),
            ("ab", "my-ab"),
            ("2026", "my-2026"),
            ("bakery", "my-bakery"),
            (
                "the bakery on the corner of the long street",
                "the-bakery-on-the-corner-of-the-long",
            ),
        ] {
            assert_ideas(typed, first);
        }
        for typed in ["", "!!!", "\u{200b}", "---"] {
            assert_eq!(ideas(typed), [], "{typed:?}");
        }
    }

    #[test]
    fn every_idea_is_allowed_and_differs_from_what_was_typed() {
        let long = ["x".repeat(40), "x".repeat(500), "ab-".repeat(30), "é".repeat(300)];
        let short = ["bakery", "Bakery", "ab", "pay", "sup", "app-", "李小龍", "😀😀"];
        for typed in long.iter().map(String::as_str).chain(short) {
            let ideas = ideas(typed);
            for idea in &ideas {
                assert_eq!(Name::parse(idea.as_str()).as_ref(), Ok(idea));
                assert_ne!(idea.as_str(), typed.to_lowercase());
            }
        }
        assert!(ideas(&"x".repeat(40)).len() >= 3);
    }

    #[test]
    fn nothing_is_suggested_instead_of_a_name_that_is_refused_for_what_it_means() {
        for typed in ["admin", "Ádmin", "paypal", "my paypal", "fuck"] {
            assert_eq!(ideas(typed), [], "{typed:?}");
        }
    }
}
