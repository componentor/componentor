//! What a tool calls itself. Anyone can write any name there, so it's shown as what it is: a claim.

use crate::hidden::is_hidden;

/// The longest name, in characters.
const LONGEST: usize = 64;

/// A name without anything that can't be seen, or that makes the text around it look different. Empty when
/// nothing is left.
#[must_use]
pub fn clean(name: &str) -> String {
    let seen: String = name
        .chars()
        .filter(|one| one.is_whitespace() || !is_hidden(*one))
        .collect();
    let name = seen.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = name.chars().take(LONGEST).collect();
    short.trim_end().to_owned()
}

/// Names that people trust, and the sites they belong to.
const KNOWN: [(&[&str], &[&str]); 3] = [
    (&["claude", "anthropic"], &["claude.ai", "claude.com", "anthropic.com"]),
    (&["chatgpt", "openai"], &["chatgpt.com", "openai.com"]),
    (&["gemini", "google"], &["google.com"]),
];

/// Whether a tool has a name that people trust, or one that looks like it, but comes from somewhere else. `host` is a
/// site that surely has to do with it: the one its document is at, or the one that gets the code.
#[must_use]
pub fn pretends(name: &str, host: &str) -> bool {
    let looks = [Look::of(name, lowercase_first), Look::of(name, look_first)];
    KNOWN.iter().any(|(names, hosts)| {
        let theirs = |site: &&str| host == *site || host.strip_suffix(*site).is_some_and(|start| start.ends_with('.'));
        let looks_like = |known: &&str| looks.iter().any(|look| look.is_like(known));
        names.iter().any(looks_like) && !hosts.iter().any(theirs)
    })
}

/// Whether somebody can take one name for the other: they look the same, or differ by one letter.
#[must_use]
pub fn are_alike(one: &str, other: &str) -> bool {
    let letters = |name: &str, plain| -> Vec<char> { Look::of(name, plain).letters.iter().map(stroke).collect() };
    [lowercase_first, look_first]
        .into_iter()
        .any(|plain| differ_by_one(&letters(one, plain), &letters(other, plain)))
}

/// Whether they are the same, or one letter is another, too many, or in the place of the next.
fn differ_by_one(one: &[char], other: &[char]) -> bool {
    /// With fewer letters, almost every word is like another.
    const FEWEST: usize = 5;
    if one == other {
        return !one.is_empty();
    }
    if one.len().min(other.len()) < FEWEST {
        return false;
    }
    let start = one.iter().zip(other).take_while(|(one, other)| one == other).count();
    let (one, other) = (&one[start..], &other[start..]);
    let end = one.iter().rev().zip(other.iter().rev());
    let end = end.take_while(|(one, other)| one == other).count();
    match (&one[..one.len() - end], &other[..other.len() - end]) {
        ([] | [_], [] | [_]) => true,
        ([a, b], [c, d]) => (a, b) == (d, c),
        _ => false,
    }
}

/// An `i` can be taken for an `l`.
const fn stroke(one: &char) -> char {
    if *one == 'i' { 'l' } else { *one }
}

/// How a name looks: every letter as the plain one it can be taken for, and nothing between them.
struct Look {
    letters: Vec<char>,
    /// Whether a word begins at each of the letters. Also after the last one.
    begins: Vec<bool>,
}

impl Look {
    /// `plain` gives the letters that a character looks like.
    fn of(name: &str, plain: fn(char) -> String) -> Self {
        let characters: Vec<char> = name.chars().collect();
        let (mut letters, mut begins) = (Vec::new(), Vec::new());
        let mut is_gap = true;
        for (index, one) in characters.iter().enumerate() {
            let before = index.checked_sub(1).map(|index| characters[index]);
            let after = characters.get(index + 1);
            // `ClaudeCode`, `OpenAIChat` and `Claude3` are two words each.
            let is_word = is_gap
                || (one.is_uppercase()
                    && (before.is_some_and(|one| !one.is_uppercase()) || after.is_some_and(|one| one.is_lowercase())))
                || (one.is_numeric() && before.is_some_and(|one| !one.is_numeric()));
            let plain = plain(*one);
            let mut added = plain.chars().filter(|one| one.is_alphanumeric()).peekable();
            is_gap = added.peek().is_none() && !is_accent(*one);
            for (at, letter) in added.enumerate() {
                letters.push(letter);
                begins.push(at == 0 && is_word);
            }
        }
        begins.push(true);
        Self { letters, begins }
    }

    /// Whether `known` is in it. As a whole word also when an `i` is taken for an `l`: they are one to the eye in
    /// `CIaude`, but `OpenAlex` is a name of its own.
    fn is_like(&self, known: &str) -> bool {
        let known: Vec<char> = known
            .chars()
            .flat_map(|one| look_first(one).chars().collect::<Vec<_>>())
            .collect();
        self.letters.windows(known.len()).enumerate().any(|(at, here)| {
            let is_whole = self.begins[at] && self.begins[at + known.len()];
            // `Open Airlines` isn't OpenAI and more.
            let is_one = !self.begins[at + 1..at + known.len()].contains(&true);
            (here == known && (is_one || is_whole))
                || (is_whole && here.iter().map(stroke).eq(known.iter().map(stroke)))
        })
    }
}

/// What Unicode's list of characters that can be taken for another (UTS 39) makes of one.
fn skeleton_of(text: &str) -> String {
    unicode_security::confusable_detection::skeleton(text).collect()
}

/// A small Cyrillic letter can look like a Latin one when the capital doesn't.
fn lowercase_first(one: char) -> String {
    skeleton_of(&one.to_lowercase().collect::<String>()).to_lowercase()
}

/// And a Greek capital can when the small one doesn't.
fn look_first(one: char) -> String {
    // The list has a capital I as an l.
    if one == 'I' {
        return "i".into();
    }
    let small = skeleton_of(one.encode_utf8(&mut [0; 4])).to_lowercase();
    // An m is in the list as an r and an n, but not a capital M.
    skeleton_of(&small)
}

/// Whether it's an accent on the letter before.
const fn is_accent(one: char) -> bool {
    matches!(one, '\u{300}'..='\u{36f}' | '\u{483}'..='\u{489}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}'
        | '\u{20d0}'..='\u{20ff}' | '\u{fe20}'..='\u{fe2f}')
}

#[cfg(test)]
mod tests {
    use super::{are_alike, clean, pretends};

    #[test]
    fn names_that_can_be_mixed_up_are_alike() {
        for (one, other) in [
            ("Email", "email"),
            ("Email", "Emai1"),
            ("Email", "EmaiI"),
            ("Email", "E-mail"),
            // Cyrillic.
            ("Email", "\u{415}m\u{430}il"),
            ("Email", "Emial"),
            ("Email", "Emails"),
            ("Forms", "Form"),
            ("modern", "modem"),
            ("shop-2", "shop 2"),
        ] {
            assert!(are_alike(one, other) && are_alike(other, one), "{one} {other}");
        }
        for (one, other) in [
            ("Email", "Emails sent"),
            ("Shop", "Stop"),
            ("Forms", "Fonts too"),
            ("Butikk", "Bookings"),
            ("", ""),
            ("\u{674e}", "\u{738b}"),
        ] {
            assert!(!are_alike(one, other), "{one} {other}");
        }
    }

    #[test]
    fn a_name_shows_only_what_can_be_seen() {
        assert_eq!(clean("  My\u{202e}  tool\u{200b}\n2 "), "My tool 2");
        assert_eq!(clean("\u{200b}\u{7}\u{3164}"), "");
        assert_eq!(clean(&"a".repeat(80)).len(), 64);
        assert_eq!(clean("Åses verktøy 李"), "Åses verktøy 李");
    }

    #[test]
    fn ordinary_names_are_no_one_else() {
        for name in [
            "Notes",
            "OpenAlex",
            "Open Alarm",
            "OPENALEX",
            "Open Airlines",
            "OpenAir",
            "Clau",
            "Audience",
            "Cloud",
            "Claw",
            "Clause Checker",
            "Goggle",
            "Goo",
            "Gem",
            "Geminate",
            "Chat",
            "Chat GP",
            "Cursor",
            "Le Chat",
            "Mistral",
            "Skriveverkt\u{f8}yet",
            "\u{c5}ses verkt\u{f8}y",
            "\u{41a}\u{43b}\u{430}\u{432}\u{438}\u{448}\u{430}",
            "\u{41e}\u{43f}\u{435}\u{440}\u{430}",
            "\u{395}\u{3bb}\u{3bb}\u{3b7}\u{3bd}\u{3b9}\u{3ba}\u{3ac}",
            "\u{674e}",
            "1",
            "",
        ] {
            assert!(!pretends(name, "tools.example"), "{name}");
        }
    }

    #[test]
    fn a_known_name_belongs_to_its_own_site() {
        for (name, host) in [
            ("Claude", "claude.ai"),
            ("Claude Code", "claude.ai"),
            ("claude", "www.anthropic.com"),
            ("ChatGPT", "chatgpt.com"),
            ("Google Gemini", "gemini.google.com"),
            ("Notes", "evil.example"),
        ] {
            assert!(!pretends(name, host), "{name} {host}");
        }
        for (name, host) in [
            ("Claude", "evil.example"),
            ("CLAUDE (official)", "claude.ai.evil.example"),
            ("C l a u d e", "notclaude.ai"),
            ("C1aude", "evil.example"),
            ("Сlаudе", "evil.example"),
            ("ChatGPT", "claude.ai"),
            ("Open-AI", "localhost"),
            ("Gemini", "localhost"),
            // A capital I for an l, and the other way round.
            ("CIaude", "evil.example"),
            ("CIaudeCode", "evil.example"),
            ("GooGIe", "evil.example"),
            ("Geminl", "evil.example"),
            ("OpenAl", "evil.example"),
            ("OpenAlChat", "evil.example"),
            ("C|aude", "evil.example"),
            // Letters from other scripts, small and large.
            ("Gem\u{456}n\u{456}", "evil.example"),
            ("OpenA\u{406}", "evil.example"),
            ("\u{421}\u{406}\u{410}UDE", "evil.example"),
            ("GEMI\u{39d}I", "evil.example"),
            ("\u{ff23}\u{ff4c}aude", "evil.example"),
            ("\u{1d402}laude", "evil.example"),
            ("Cla\u{300}u\u{308}de", "evil.example"),
        ] {
            assert!(pretends(name, host), "{name} {host}");
        }
    }
}
