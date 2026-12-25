//! The lists of words, and what counts as one of them.
//!
//! A word is found as a whole, never inside another one: ordinary names contain all sorts of words. It's found also
//! when digits stand for the letters that they look like. Our own name and brands are found however they're divided by
//! hyphens. An offensive word in a longer name isn't, or `the-pen-is-mightier` would be one. Digits before or after a
//! brand or an offensive word don't hide it.

use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    Official,
    ForAPerson,
}

/// Ours is refused wherever it stands: no other word has it in it.
const OURS: &str = "componentor";

/// Two ordinary words that only look like ours without the hyphen.
const NOT_OURS: &str = "component-or-";

struct Words {
    official: Vec<&'static str>,
    /// Refused as one word of a name too, and so are most brands.
    offensive: Vec<&'static str>,
    brands: Vec<&'static str>,
    /// Ordinary words that are also brands.
    alone: Vec<&'static str>,
}

static WORDS: LazyLock<Words> = LazyLock::new(|| {
    let mut words = Words {
        official: lines(include_str!("official.txt")).collect(),
        offensive: lines(include_str!("offensive.txt")).collect(),
        brands: Vec::new(),
        alone: Vec::new(),
    };
    for line in lines(include_str!("brands.txt")) {
        match line.strip_suffix(" alone") {
            Some(brand) => words.alone.push(brand),
            None => words.brands.push(line),
        }
    }
    words
});

fn lines(file: &'static str) -> impl Iterator<Item = &'static str> {
    file.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
}

/// Why a name in the right shape is refused, if it is.
pub fn refused(name: &str) -> Option<Refused> {
    let words = &*WORDS;
    let apart = name.replace(NOT_OURS, " ").replace('-', "");
    let is_ours = (0..apart.len()).any(|start| begins_with(&apart.as_bytes()[start..], OURS).is_some());
    let joined = name.replace('-', "");
    if is_ours || is_made_of(&joined, &[&words.official]) {
        return Some(Refused::Official);
    }
    let parts: Vec<_> = name.split('-').collect();
    let has_one = |text: &str, list: &[&str]| list.iter().any(|word| looks_like(text, word));
    let is_offensive = parts.iter().any(|part| has_one(part, &words.offensive));
    let has_brand = (0..parts.len())
        .any(|from| (from + 1..=parts.len()).any(|to| has_one(&parts[from..to].concat(), &words.brands)));
    let lists: [&[&str]; 4] = [&words.official, &words.offensive, &words.brands, &words.alone];
    if is_offensive || has_brand || is_made_of(&joined, &lists) {
        return Some(Refused::ForAPerson);
    }
    None
}

/// Whether a name is one or more of these words and nothing else.
fn is_made_of(name: &str, lists: &[&[&str]]) -> bool {
    let name = name.as_bytes();
    // Whether words can end at each place.
    let mut ends = vec![false; name.len() + 1];
    ends[0] = true;
    for start in 0..name.len() {
        if ends[start] {
            for word in lists.iter().copied().flatten() {
                if let Some(length) = begins_with(&name[start..], word) {
                    ends[start + length] = true;
                }
            }
        }
    }
    !name.is_empty() && ends[name.len()]
}

/// Whether this is the word, perhaps with digits before or after it. Digits alone are a number, whatever they look
/// like.
fn looks_like(text: &str, word: &str) -> bool {
    let text = text.as_bytes();
    let digits = text.iter().take_while(|byte| byte.is_ascii_digit()).count();
    (0..=digits).any(|start| {
        let text = &text[start..];
        begins_with(text, word).is_some_and(|length| {
            let (word, rest) = text.split_at(length);
            !word.iter().all(u8::is_ascii_digit) && rest.iter().all(u8::is_ascii_digit)
        })
    })
}

/// How much of `name` reads as `word`, if it begins with that.
fn begins_with(name: &[u8], word: &str) -> Option<usize> {
    let mut read = 0;
    for letter in word.bytes() {
        let rest = &name[read..];
        read += if rest.first() == Some(&letter) {
            1
        } else {
            let lookalikes: &[&[u8]] = match letter {
                b'a' => &[b"4"],
                b'b' => &[b"8", b"6"],
                b'e' => &[b"3"],
                b'g' => &[b"9", b"6"],
                b'i' | b'l' => &[b"1"],
                b'm' => &[b"rn"],
                b'o' => &[b"0"],
                b's' => &[b"5"],
                b't' => &[b"7"],
                b'w' => &[b"vv"],
                b'z' => &[b"2"],
                _ => &[],
            };
            lookalikes.iter().find(|other| rest.starts_with(other))?.len()
        };
    }
    Some(read)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::super::{LONGEST, SHORTEST};
    use super::{Refused, WORDS, refused};

    #[track_caller]
    fn assert_all(names: &[&str], expected: Option<Refused>) {
        for name in names {
            assert_eq!(refused(name), expected, "{name}");
        }
    }

    #[test]
    fn the_lists_have_each_word_once_and_in_the_right_shape() {
        let all: Vec<_> = [&WORDS.official, &WORDS.offensive, &WORDS.brands, &WORDS.alone]
            .into_iter()
            .flatten()
            .collect();
        assert_eq!(all.iter().collect::<BTreeSet<_>>().len(), all.len());
        for word in all {
            assert!((SHORTEST..=LONGEST).contains(&word.len()), "{word}");
            assert!(
                word.bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit()),
                "{word}"
            );
            assert!(refused(word).is_some(), "{word}");
        }
    }

    #[test]
    fn official_words_and_what_looks_like_them_are_refused() {
        // Those that the record names.
        assert_all(
            &[
                "www",
                "api",
                "admin",
                "mail",
                "login",
                "support",
                "billing",
                "status",
                "security",
                "componentor",
            ],
            Some(Refused::Official),
        );
        assert_all(
            &[
                "adm1n",
                "c0mponentor",
                "cornponentor",
                "comp0nent0r",
                "l0gin",
                "log1n",
                "1ogin",
                "b1ll1ng",
                "b1111ng",
                "5upp0r7",
                "vvvvvv",
                "rnail",
                "ad-min",
                "a-d-m-1-n",
                "log-in",
                // Mail programs and servers look at these addresses of a domain for its settings and keys.
                "mta-sts",
                "openpgpkey",
                "autodiscover",
            ],
            Some(Refused::Official),
        );
    }

    #[test]
    fn nobody_can_seem_to_be_us() {
        assert_all(
            &[
                "componentor-help",
                "my-componentor",
                "thecomponentorteam",
                "c0mponentor-login",
                "compo-nentor",
                "login-support",
                "adminlogin",
                "account-security",
            ],
            Some(Refused::Official),
        );
    }

    #[test]
    fn brands_and_offensive_words_are_for_a_person() {
        assert_all(
            &[
                "paypal",
                "paypa1",
                "pay-pal",
                "paypal-oslo",
                "my-paypal-login",
                "paypallogin",
                "g00gle",
                "apple",
                "app1e",
                "apple-support",
                "apple-login-apple",
                "visa-payment",
                "fuck",
                "fuck-you-all",
                "5hit",
                "sh1t-happens",
            ],
            Some(Refused::ForAPerson),
        );
    }

    #[test]
    fn hyphens_and_digits_hide_neither_us_nor_a_brand() {
        assert_all(
            &[
                "compo-nentor-oslo",
                "my-compo-nentor",
                "the-c0mpo-nent0r-shop",
                "my-component-or",
            ],
            Some(Refused::Official),
        );
        assert_all(
            &[
                "pay-pal-oslo",
                "my-pay-pal-shop",
                "my-p-a-y-p-a-l",
                "face-book-oslo",
                "paypal24",
                "paypa124",
                "2paypal",
                "my-paypal2-shop",
                "pay-pal-24-oslo",
                "fuck2",
            ],
            Some(Refused::ForAPerson),
        );
    }

    /// Names that a careless rule would refuse, because they contain a word or look a little like one.
    #[test]
    fn ordinary_names_are_not_refused() {
        assert_all(
            &[
                // An official word is a part of it.
                "support-group",
                "webb",
                "webster",
                "mailand",
                "email-marketing-oslo",
                "helper",
                "testament",
                "apiary",
                "devon",
                "rooted",
                "statusquo",
                "appelsin",
                "hostel",
                "system-bolaget",
                "infographics",
                "usability",
                "components",
                "component-or-not",
                "a-component-or-two",
                "badminton",
                "badminton-club",
                // They differ from one by a letter that doesn't look like the right one.
                "mall",
                "male",
                "halp",
                // An offensive word is a part of it, or it's somebody's name.
                "scunthorpe",
                "penistone",
                "cockburn",
                "dickson",
                "assassin",
                "shiitake",
                "shitake",
                "essex",
                "hancock",
                "nazira",
                "negeri",
                "kikeriki",
                // A brand is a part of it, or it's also an ordinary word.
                "apple-farm",
                "pineapple",
                "applegate",
                "amazon-river",
                "visage",
                "nikea",
                "zoomania",
                "windows-and-doors",
                "nikola-tesla-museum",
                "legolas",
                "repost",
                "la-poste",
                // Digits that stand for themselves.
                "route66",
                "studio54",
                "area51",
                "b52",
                "24seven",
                "4ever",
                "web3",
                "apple24",
                // Those that look like letters too: a number is no word.
                "shop-1390",
                "oslo-1360",
                "area-21390",
                "studio24-oslo",
                // Words on both sides of a hyphen that only together read as another one.
                "the-pen-is-mightier",
                "ash-it-oslo",
            ],
            None,
        );
    }

    /// Prints what the rules refuse in a list of ordinary words, for whoever changes a list or a rule:
    ///
    /// ```text
    /// WORDS=/usr/share/dict/words cargo test -p componentor-control-plane --lib refused_in_a_dictionary -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore = "needs a list of words, and a person who reads the answer"]
    fn refused_in_a_dictionary() {
        let file = std::env::var("WORDS").expect("WORDS is a file with a word on each line");
        let text = std::fs::read_to_string(file).unwrap().to_lowercase();
        let listed: BTreeSet<_> = [&WORDS.official, &WORDS.offensive, &WORDS.brands, &WORDS.alone]
            .into_iter()
            .flatten()
            .copied()
            .collect();
        let all: BTreeSet<_> = text.split_whitespace().collect();
        let (known, other): (Vec<&str>, Vec<&str>) = all
            .iter()
            .copied()
            .filter(|word| refused(word).is_some())
            .partition(|word| listed.contains(word));
        println!("Of {} words, on a list: {known:?}\nNot on one: {other:?}", all.len());
    }
}
