//! Which passwords we refuse. Length is what makes one hard to guess, so nothing is asked of which characters it has.

use std::sync::LazyLock;

use super::Typed;

/// In characters, as people count them.
pub const SHORTEST: usize = 12;
/// Room for a long sentence, or for what any password manager makes.
pub const LONGEST: usize = 500;

/// The most used passwords that are long enough, sorted and in lower case. See `LICENSE-common.txt`.
static COMMON: LazyLock<Vec<&str>> = LazyLock::new(|| include_str!("common.txt").lines().collect());

/// Words that a number or a sign after them doesn't make a password of.
const WORDS: [&str; 14] = [
    "password",
    "passord",
    "passwort",
    "qwerty",
    "letmein",
    "welcome",
    "velkommen",
    "iloveyou",
    "administrator",
    "admin",
    "changeme",
    "hemmelig",
    "secret",
    "componentor",
];
/// What fingers type by themselves. Digits go round.
const ROWS: [&str; 5] = [
    "01234567890123456789012345678901234567890",
    "abcdefghijklmnopqrstuvwxyz",
    "qwertyuiopasdfghjklzxcvbnm",
    "1qaz2wsx3edc4rfv5tgb6yhn7ujm8ik9ol0p",
    "1q2w3e4r5t6y7u8i9o0p",
];

/// What a password can't just be: anyone who knows these tries them first.
#[derive(Debug, Clone, Copy)]
pub struct About<'a> {
    pub email: &'a str,
    pub name: &'a str,
    /// The name of the site.
    pub site: &'a str,
}

/// The name of the text that says why this password won't do, or nothing.
#[must_use]
pub fn refusal(typed: &Typed, about: About<'_>) -> Option<&'static str> {
    let length = typed.0.chars().count();
    if length < SHORTEST {
        return Some("password-too-short");
    }
    if length > LONGEST {
        return Some("password-too-long");
    }
    let lower = typed.0.to_lowercase();
    if is_about(&lower, about) {
        return Some("password-about-you");
    }
    is_common(&lower).then_some("password-common")
}

fn is_common(lower: &str) -> bool {
    let plain = plain(lower);
    COMMON.binary_search(&lower).is_ok()
        || is_repeated(lower)
        || is_in_a_row(&plain)
        || WORDS.contains(&plain.trim_matches(|one: char| !one.is_alphabetic()))
}

/// The same few characters again and again.
fn is_repeated(text: &str) -> bool {
    let letters: Vec<char> = text.chars().collect();
    (1..=6).any(|length| {
        letters
            .iter()
            .zip(letters.iter().skip(length))
            .all(|(one, next)| one == next)
    })
}

/// A piece of the alphabet or of the keyboard, forwards or backwards.
fn is_in_a_row(plain: &str) -> bool {
    let backwards: String = plain.chars().rev().collect();
    !plain.is_empty() && ROWS.iter().any(|row| row.contains(plain) || row.contains(&backwards))
}

/// Just the person's address or name or the site's name, perhaps with digits and signs around it or in it.
fn is_about(lower: &str, about: About<'_>) -> bool {
    let typed = plain(lower);
    if typed.is_empty() {
        return false;
    }
    let without_digits = typed.trim_matches(char::is_numeric);
    let email = about.email.to_lowercase();
    let (local, domain) = email.split_once('@').unwrap_or((&email, ""));
    let known = [&email, local, domain, about.name, about.site].map(|one| plain(&one.to_lowercase()));
    known.iter().filter(|one| !one.is_empty()).any(|one| {
        // Digits alone are no name.
        let same = !without_digits.is_empty() && one.trim_matches(char::is_numeric) == without_digits;
        same || typed.replace(one.as_str(), "").is_empty()
    })
}

/// Only its letters and digits.
fn plain(text: &str) -> String {
    text.chars().filter(|one| one.is_alphanumeric()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANN: About<'_> = About {
        email: "ann.berg@bakery.example",
        name: "Ann Christine Berg",
        site: "The Corner Bakery",
    };

    fn said(text: &str) -> Option<&'static str> {
        refusal(&Typed::new(text), ANN)
    }

    #[test]
    fn the_list_can_be_searched() {
        assert!(COMMON.is_sorted());
        assert!(COMMON.len() > 500);
        assert!(
            COMMON
                .iter()
                .all(|one| one.chars().count() >= SHORTEST && *one == one.to_lowercase())
        );
    }

    #[test]
    fn length_is_all_that_is_asked() {
        for good in [
            "correct horse battery staple",
            "grønne epler på tunet",
            "  spaces around count  ",
            "雨の日は家でパンを焼くのが好き",
            "🥐🥖🍞🥨🥯🧇🥞🍪🎂🍰🧁🥧",
            "ann bakes at four",
            &"æ long sentence ".repeat(30),
        ] {
            assert_eq!(said(good), None, "{good}");
        }
        assert_eq!(said("eleven char"), Some("password-too-short"));
        assert_eq!(said(""), Some("password-too-short"));
        assert_eq!(said(&"ab c".repeat(126)), Some("password-too-long"));
    }

    #[test]
    fn what_everyone_tries_first_is_refused() {
        for common in [
            "passwordpassword",
            "PasswordPassword",
            "Password2026!",
            "velkommen12345",
            "111111111111",
            "            ",
            "abcabcabcabcabc",
            "123456789012",
            "210987654321",
            "abcdefghijklm",
            "qwertyuiopasd",
            "1qaz2wsx3edc",
        ] {
            assert_eq!(said(common), Some("password-common"), "{common}");
        }
        for about in [
            "ann.berg@bakery.example",
            "Ann.Berg@Bakery.Example1",
            "bakery.example",
            "AnnChristineBerg",
            "ann christine berg 1984",
            "The Corner Bakery!",
            "annbergannberg",
        ] {
            assert_eq!(said(about), Some("password-about-you"), "{about}");
        }
    }
}
