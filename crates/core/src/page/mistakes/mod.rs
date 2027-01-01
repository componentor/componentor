//! What is wrong in a page, in the language of whoever writes it.
//!
//! The core says everything in English, because AI tools and programs read it. Somebody who writes a page as text reads it
//! too, and gets it in their own language: `nb.txt` has every message that a text can lead to, first in
//! English and then in Norwegian, as other programs do with their texts. So the messages are written where something is
//! wrong, and a test with thousands of broken texts finds one that is missing here.

use std::sync::LazyLock;

use super::element::closest;

/// A part of a message.
#[derive(Debug, PartialEq)]
enum Part {
    Text(String),
    /// Something from the page, or the names in the program.
    Same(char),
    /// Another message.
    Message(char),
}

type Message = Vec<Part>;

/// Each message in English, and in the other language. There's one other language so far.
static ALL: LazyLock<Vec<(Message, Message)>> = LazyLock::new(|| read(include_str!("nb.txt")));

fn read(file: &str) -> Vec<(Message, Message)> {
    let mut lines = file.lines().filter(|line| !line.is_empty() && !line.starts_with('#'));
    let mut all = Vec::new();
    while let (Some(english), Some(other)) = (lines.next(), lines.next()) {
        all.push((parts(english), parts(other)));
    }
    all
}

/// `{a}` and `{A}` are to be filled in. Any other brace is itself.
fn parts(line: &str) -> Message {
    let mut found = Vec::new();
    let mut text = String::new();
    let mut rest = line;
    while let Some(letter) = rest.chars().next() {
        let gap = rest.strip_prefix('{').and_then(|rest| rest.split_once('}'));
        let gap = gap.and_then(|(name, after)| {
            let name = name.parse::<char>().ok().filter(char::is_ascii_alphabetic)?;
            Some((name, after))
        });
        if let Some((name, after)) = gap {
            if !text.is_empty() {
                found.push(Part::Text(std::mem::take(&mut text)));
            }
            found.push(if name.is_ascii_uppercase() {
                Part::Message(name)
            } else {
                Part::Same(name)
            });
            rest = after;
        } else {
            text.push(letter);
            rest = &rest[letter.len_utf8()..];
        }
    }
    if !text.is_empty() {
        found.push(Part::Text(text));
    }
    found
}

/// What is in the gaps of `message` when it's `says`, or `None` when it's another one.
fn gaps(message: &[Part], says: &str) -> Option<Vec<(char, String)>> {
    let Some((first, rest)) = message.split_first() else {
        return says.is_empty().then(Vec::new);
    };
    let fill = |gap: &str| match first {
        Part::Text(_) => None,
        Part::Same(name) => (!gap.is_empty()).then(|| (*name, lists(gap))),
        Part::Message(name) => Some((*name, translated(gap)?)),
    };
    let with = |gap: &str, after: &str| {
        let mut found = gaps(rest, after)?;
        found.push(fill(gap)?);
        Some(found)
    };
    match (first, rest.first()) {
        (Part::Text(text), _) => gaps(rest, says.strip_prefix(text.as_str())?),
        (_, None) => with(says, ""),
        // What is in it can have the same words as what comes after it.
        (_, Some(Part::Text(next))) => says
            .match_indices(next.as_str())
            .find_map(|(at, _)| with(&says[..at], &says[at..])),
        (_, Some(_)) => None,
    }
}

/// The words between names, where several are listed.
fn lists(names: &str) -> String {
    names
        .replace("` or `", "` eller `")
        .replace("` or a `", "` eller en `")
        .replace("` and `", "` og `")
}

fn translated(says: &str) -> Option<String> {
    ALL.iter().find_map(|(english, other)| {
        let gaps = gaps(english, says)?;
        let mut text = String::new();
        for part in other {
            match part {
                Part::Text(words) => text.push_str(words),
                Part::Same(name) | Part::Message(name) => {
                    let gap = gaps.iter().find(|(gap, _)| gap == name);
                    text.push_str(gap.map_or("", |(_, says)| says.as_str()));
                }
            }
        }
        Some(text)
    })
}

/// A message about a mistake in a page, in the closest language to `language`, with the language that it's in. One that
/// nobody has written there is in English.
#[must_use]
pub fn mistake_in(language: &str, says: &str) -> (String, &'static str) {
    let place = closest(language);
    let other = (place > 0).then(|| translated(says)).flatten();
    let place = if other.is_some() { place } else { 0 };
    (other.unwrap_or_else(|| says.to_owned()), super::LANGUAGES[place])
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::Error;
    use crate::page::tests::{Dice, random_page};
    use crate::page::{Elements, Page};

    #[test]
    fn a_message_is_the_same_in_the_other_language() {
        for (says, other) in [
            (
                "`<section>` has no end before `</grid>`",
                "`<section>` mangler slutt før `</grid>`",
            ),
            (
                "the element abcdefghij: `level` of a `core/heading` must be a whole number from 1 to 6, not `9`",
                "elementet abcdefghij: `level` i en `core/heading` må være et helt tall fra 1 til 6, ikke `9`",
            ),
            (
                "a `core/button` has no setting `to`. It has `link`, `look`",
                "en `core/button` har ingen innstilling som heter `to`. Den har `link`, `look`",
            ),
            (
                "`textAlign` in a style must be `start` or `center` or `end`, not \"left\"",
                "`textAlign` i en stil må være `start` eller `center` eller `end`, ikke \"left\"",
            ),
        ] {
            assert_eq!(mistake_in("nb", says), (other.to_owned(), "nb"));
            assert_eq!(mistake_in("en", says), (says.to_owned(), "en"));
        }
        assert_eq!(
            mistake_in("nn-NO", "nobody wrote this"),
            ("nobody wrote this".to_owned(), "en")
        );
    }

    #[test]
    fn every_gap_is_filled() {
        let file = include_str!("nb.txt");
        let lines = file.lines().filter(|line| !line.is_empty() && !line.starts_with('#'));
        assert_eq!(lines.count() % 2, 0);
        for (english, other) in &*ALL {
            let names = |message: &Message| -> Vec<char> {
                let name = |part: &Part| match part {
                    Part::Text(_) => None,
                    Part::Same(name) | Part::Message(name) => Some(*name),
                };
                message.iter().filter_map(name).collect()
            };
            assert!(
                names(other).iter().all(|name| names(english).contains(name)),
                "{other:?}"
            );
        }
    }

    fn said(result: &crate::Result<Page>) -> Option<String> {
        match result {
            Err(Error::Invalid(says)) => Some(says.clone()),
            _ => None,
        }
    }

    /// Whatever somebody writes, what is wrong is said in their language.
    #[test]
    fn everything_that_can_be_wrong_in_a_text_has_been_translated() {
        let elements = Elements::built_in();
        let mut seen = std::collections::BTreeSet::new();
        let mut check = |text: &str| {
            let result = Page::from_new_text(text, &elements, &Dice::new(3));
            let Some(says) = said(&result) else { return };
            seen.insert(
                says.chars()
                    .filter(char::is_ascii_lowercase)
                    .take(24)
                    .collect::<String>(),
            );
            assert!(
                translated(&says).is_some(),
                "nobody has translated {says:?}, about {text:?}"
            );
        };
        for text in [
            "<section>",
            "<section",
            "</section>",
            "<section></grid>",
            "<b>",
            "words",
            "<section>words</section>",
            "<heading level=\"9\">A</heading>",
            "<heading level>A</heading>",
            "<heading>A &wrong; b</heading>",
            "<heading>A <!-- note --></heading>",
            "<paragraph>a < b</paragraph>",
            "<paragraph><br class=\"a\"></paragraph>",
            "<paragraph><b><b>a</b></b></paragraph>",
            "<paragraph><b class=\"x\">a</b></paragraph>",
            "<paragraph><a>a</a></paragraph>",
            "<paragraph><a href=\"javascript:x\">a</a></paragraph>",
            "<paragraph><a href=\"mailto:\">a</a></paragraph>",
            "<paragraph><a href=\"//x\">a</a></paragraph>",
            "<paragraph><a href=\"x\">a</a></paragraph>",
            "<paragraph><a href=\"https:x\">a</a></paragraph>",
            "<paragraph><a href=\"https://\">a</a></paragraph>",
            "<paragraph><a href=\"https://a@b\">a</a></paragraph>",
            "<paragraph><a href=\"a b\">a</a></paragraph>",
            "<paragraph>a <paragraph/></paragraph>",
            "<list-item/>",
            "<list><paragraph>a</paragraph></list>",
            "<nothing/>",
            "<spacer from.text=\"{entry.title}\"/>",
            "<heading from.level=\"{entry.title}\">A</heading>",
            "<heading from.text={3}>A</heading>",
            "<heading from.text=\"Title\">A</heading>",
            "<heading from.text=\"{entry.password}\">A</heading>",
            "<picture from.picture=\"a {entry.picture}\"/>",
            "<heading style={{\"from\": 3}}>A</heading>",
            "<heading style={{\"from\": {\"text\": 3}}}>A</heading>",
            "<acme:slider/>",
            "<acme:slider version=\"2\"/>",
            "<section version=\"0\"/>",
            "<section id=\"x\"/>",
            "<section id={5}/>",
            "<section version=\"9\"/>",
            "<section id=\"aaaaaaaaaa\"/><section id=\"aaaaaaaaaa\"/>",
            "<section width=\"no\"/>",
            "<section width=wide/>",
            "<section wide=\"no\"/>",
            "<section width=\"wide\" width=\"wide\"/>",
            "<section width=\"wide/>",
            "<section width={wide}/>",
            "<section style=\"gap\"/>",
            "<section style=\"gap: 1 px\"/>",
            "<section style=\"gap:\"/>",
            "<section style={5}/>",
            "<section style=\"color: red\"/>",
            "<section style=\"scheme: no\"/>",
            "<section style=\"columns: 3\"/>",
            "<section style=\"lineHeight: 9\"/>",
            "<section style=\"hidden: 1\"/>",
            "<grid style=\"columns: 99\"/>",
            "<section style={{\"wide\": {}}}/>",
            "<section style={{\"base\": 5}}/>",
            "<section style.wide=\"gap: 0\"/>",
            "<section called={5}/>",
            "<section named=\"No Such\"/>",
            "<section more.settings=\"a\"/>",
            "<button text=\"a\"/>",
            "<button><b>a</b></button>",
            "<button link=\"a b\"/>",
            "<icon icon=\"none\"/>",
            "<icon/>",
            "<video/>",
            "<video video=\"https://example.com\"/>",
            "<picture/>",
            "<picture picture=\"x\"/>",
            "<section><slot name=\"a\"><divider/></slot></section>",
            "<section><slot/></section>",
            "<divider><divider/></divider>",
            "<spacer>a</spacer>",
            "<list ordered=\"perhaps\"/>",
            "<quote label=5/>",
            "<section style=\"font: comic\"/>",
            "<section style=\"letterSpacing: wide\"/>",
            "<section style=\"marginBlock: wide\"/>",
            "<paragraph style=\"marginBlock: wide\"/>",
            "<section motion=\"seen\"/>",
            "<section motion=\"seen: spin\"/>",
            "<section motion=\"speed: 3s\"/>",
            "<section motion=\"each: no\"/>",
            "<section motion=\"hover: lift\"/>",
            "<section motion=\"color: color.text\"/>",
            "<section motion={5}/>",
            "<section style={{\"motion\": 5}}/>",
            "<spacer motion=\"seen: fade\"/>",
            "<section><progress/></section>",
            "<section><css>a { top: 0 }</css></section>",
            "<css>",
            "<css css=\"a { top: 0 }\">a { top: 0 }</css>",
            "<section css={5}/>",
            "<section style={{\"css\": 5}}/>",
            "<section class={5}/>",
            "<section class=\"c-menu\"/>",
            "<section css=\"@import 'a'\"/>",
        ] {
            check(text);
        }
        // Everything that can be wrong in CSS, in both places.
        for css in crate::css::tests::wrong() {
            check(&format!("<css>{css}</css>"));
            let css = css.replace('&', "&amp;").replace('"', "&quot;");
            check(&format!("<section css=\"{css}\"/>"));
        }
        check(&format!("<css>{}</css>", "a{top:0}".repeat(20_000)));
        check(&format!("<section called=\"{}\"/>", "x".repeat(200)));
        check(&format!("<paragraph>{}</paragraph>", "x".repeat(50_001)));
        check(&format!("<button>{}</button>", "x".repeat(3_000)));
        check(&"<section>".repeat(30));
        check(&"<divider/>".repeat(2_001));
        let bold = "<b>a</b> ".repeat(crate::page::MAX_MARKS + 1);
        check(&format!("<paragraph>{bold}</paragraph>"));
        // And what nobody thought of.
        for seed in 0..6_000 {
            let dice = Dice::new(seed);
            let mut text = random_page(&dice).to_text(dice.below(2) == 0);
            for _ in 0..=dice.below(3) {
                let places: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
                if places.is_empty() {
                    break;
                }
                let (one, other) = (*dice.one(&places), *dice.one(&places));
                match dice.below(4) {
                    0 => text.replace_range(one.min(other)..one.max(other), ""),
                    1 => text.insert_str(
                        one,
                        dice.one(&["<", ">", "\"", "</b>", "<b>", "{", "&x;", "=", "<section>", " x=1 "]),
                    ),
                    2 => text.insert_str(one, &json!(dice.next()).to_string()),
                    _ => text.truncate(one),
                }
            }
            check(&text);
        }
        assert!(seen.len() > 55, "only {} kinds of mistakes were tried", seen.len());
    }
}
