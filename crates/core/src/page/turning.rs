//! The numbers that count up and the slides that turn (record 0005, step 7), as HTML.
//!
//! What is on the page is what is right without any script: the whole number, as the language writes it, and the slides in a row
//! that can be scrolled. The scripts are in `crates/core/looks`.

use std::fmt::Write as _;

use serde_json::{Map, Value as Json};

use super::render::escape_all;

/// How long a number counts when nobody has said it, in seconds.
const USUAL_COUNT: u64 = 2;
/// How long a slide takes when nobody has said it, in milliseconds.
const USUAL_SPEED: u64 = 500;

/// What a language writes between the thousands and before the decimals, and whether four digits stand together.
fn marks(language: &str) -> (&'static str, &'static str, bool) {
    const SPACE: &str = "\u{a0}";
    let mut parts = language.split('-');
    let main = parts.next().unwrap_or_default();
    let place = parts.next_back().unwrap_or_default();
    match (main, place) {
        ("de" | "it", "CH" | "LI") => ("\u{2019}", ".", false),
        ("es", "MX" | "US" | "PR" | "GT" | "HN" | "NI" | "PA" | "SV" | "DO") => (",", ".", false),
        ("es", _) | ("pt", "PT") => (".", ",", true),
        ("pl", _) => (SPACE, ",", true),
        (
            "da" | "de" | "nl" | "it" | "pt" | "tr" | "id" | "el" | "ro" | "hr" | "sl" | "bs" | "sr" | "is" | "vi"
            | "ca" | "gl",
            _,
        ) => (".", ",", false),
        (
            "nb" | "nn" | "no" | "sv" | "fi" | "fr" | "cs" | "sk" | "uk" | "ru" | "be" | "bg" | "hu" | "lt" | "lv"
            | "et" | "se" | "hy" | "ka" | "kk",
            _,
        ) => (SPACE, ",", false),
        _ => (",", ".", false),
    }
}

/// The marks that somebody has chosen, or those of the language. What is between the thousands is never before the decimals too.
fn marks_with(separator: &str, language: &str) -> (&'static str, &'static str, bool) {
    let (group, point, keeps_four) = marks(language);
    match separator {
        "space" => ("\u{a0}", point, false),
        "point" => (".", ",", false),
        "comma" => (",", ".", false),
        "apostrophe" => ("\u{2019}", point, false),
        "none" => ("", point, false),
        _ => (group, point, keeps_four),
    }
}

/// `number` with these marks.
fn written(number: f64, (group, point, keeps_four): (&str, &str, bool)) -> String {
    let text = number.abs().to_string();
    let (whole, rest) = text.split_once('.').unwrap_or((&text, ""));
    let mut found = String::from(if number < 0.0 { "-" } else { "" });
    let is_apart = whole.len() > if keeps_four { 4 } else { 3 };
    for (index, digit) in whole.char_indices() {
        if is_apart && index > 0 && (whole.len() - index).is_multiple_of(3) {
            found.push_str(group);
        }
        found.push(digit);
    }
    if !rest.is_empty() {
        found.push_str(point);
        found.push_str(rest);
    }
    found
}

/// A number with what is before and after it. Gives whether it counts, which takes a script.
pub(super) fn write_number(props: &Map<String, Json>, language: &str, html: &mut String) -> bool {
    // The room at the ends counts here: `3 000+` and `100 kg`.
    let words = |name: &str| props.get(name).and_then(Json::as_str).unwrap_or_default();
    let number = props.get("number").and_then(Json::as_f64).unwrap_or_default();
    let seconds = props.get("seconds").and_then(Json::as_u64).unwrap_or(USUAL_COUNT);
    let from = props.get("from").and_then(Json::as_f64).unwrap_or_default();
    let counts = seconds > 0 && number != from;
    let marks = marks_with(words("separator"), language);
    escape_all(words("before"), html);
    html.push_str("<span class=\"number\"");
    if counts {
        let _ = write!(html, " data-count=\"{number}\" data-for=\"{seconds}\"");
        if from != 0.0 {
            // What is between the digits can't be seen in a shorter number.
            let (group, point, _) = marks;
            let _ = write!(
                html,
                " data-from=\"{from}\" data-group=\"{group}\" data-point=\"{point}\""
            );
        }
        if let pace @ ("gentle" | "even") = words("pace") {
            let _ = write!(html, " data-pace=\"{pace}\"");
        }
    }
    let _ = write!(html, ">{}</span>", written(number, marks));
    escape_all(words("after"), html);
    counts
}

/// The words of the buttons.
pub(super) struct SlideWords<'a> {
    pub slide: &'a str,
    pub back: &'a str,
    pub on: &'a str,
    pub halt: &'a str,
}

/// What a slide show says of itself, before the slides. After them comes [`write_turns`].
pub(super) fn write_track(props: &Map<String, Json>, words: &SlideWords<'_>, html: &mut String) {
    let number = |name: &str, usual: u64| props.get(name).and_then(Json::as_u64).unwrap_or(usual);
    let _ = write!(
        html,
        "<div class=\"track\" tabindex=\"0\" data-moves=\"{}\" data-speed=\"{}\" data-every=\"{}\"",
        number("moves", 1),
        number("speed", USUAL_SPEED),
        every(props),
    );
    for (name, choice, data) in [("around", "ends", "data-ends"), ("pointed", "goes-on", "data-goes")] {
        if props.get(name).is_some_and(|value| value == choice) {
            let _ = write!(html, " {data}=\"\"");
        }
    }
    html.push_str(" data-slide=\"");
    escape_all(words.slide, html);
    html.push_str("\">");
}

fn every(props: &Map<String, Json>) -> f64 {
    props.get("every").and_then(Json::as_f64).unwrap_or_default()
}

fn button(class: &str, says: &str, more: &str, path: &str, html: &mut String) {
    let _ = write!(html, "<button class=\"{class}\" type=\"button\" aria-label=\"");
    escape_all(says, html);
    let _ = write!(
        html,
        "\"{more}><svg class=\"icon\" viewBox=\"0 0 24 24\" aria-hidden=\"true\">{path}</svg></button>"
    );
}

/// The buttons under the slides. Their room is there before the script is. `dots` is how many to show where somebody builds, where
/// no script counts them.
pub(super) fn write_turns(props: &Map<String, Json>, words: &SlideWords<'_>, dots: Option<usize>, html: &mut String) {
    let has = |name: &str| props.get(name).is_none_or(|value| value != "none");
    let halts = has("pause") && every(props) > 0.0;
    if !halts && !has("dots") && !has("arrows") {
        return;
    }
    html.push_str(if dots.is_some() {
        "<div class=\"turns is-on\">"
    } else {
        "<div class=\"turns\">"
    });
    if halts {
        let path = "<path d=\"M8.5 6.500v11l9-5.500Z\"></path><path d=\"M9 6.500v11M15 6.500v11\"></path>";
        button("halt", words.halt, " aria-pressed=\"false\"", path, html);
    }
    if has("arrows") {
        button("back", words.back, "", "<path d=\"m14.500 6-6 6 6 6\"></path>", html);
    }
    if has("dots") {
        html.push_str("<div class=\"dots\">");
        for index in 0..dots.unwrap_or_default() {
            let _ = write!(
                html,
                "<button type=\"button\" tabindex=\"-1\" aria-current=\"{}\"></button>",
                index == 0
            );
        }
        html.push_str("</div>");
    }
    if has("arrows") {
        button("on", words.on, "", "<path d=\"m9.500 6 6 6-6 6\"></path>", html);
    }
    html.push_str("</div>");
}

#[cfg(test)]
mod tests {
    use super::{marks_with, written};

    #[test]
    fn a_number_is_written_as_the_language_writes_it() {
        for (number, language, is) in [
            (3000.0, "en", "3,000"),
            (3000.0, "nb", "3\u{a0}000"),
            (3000.0, "de", "3.000"),
            (3000.0, "de-CH", "3\u{2019}000"),
            (3000.0, "es", "3000"),
            (30_000.0, "es", "30.000"),
            (1_234_567.5, "nb-NO", "1\u{a0}234\u{a0}567,5"),
            (1_234_567.5, "en-GB", "1,234,567.5"),
            (-40.0, "en", "-40"),
            (999.0, "sv", "999"),
            (0.25, "fr", "0,25"),
            (1000.0, "xx", "1,000"),
        ] {
            assert_eq!(written(number, marks_with("", language)), is, "{number} in {language}");
        }
        for (separator, language, is) in [
            ("language", "nb", "1\u{a0}234,5"),
            ("point", "en", "1.234,5"),
            ("comma", "nb", "1,234.5"),
            ("space", "es", "1\u{a0}234,5"),
            ("apostrophe", "nb", "1\u{2019}234,5"),
            ("none", "en", "1234.5"),
        ] {
            assert_eq!(
                written(1234.5, marks_with(separator, language)),
                is,
                "{separator} in {language}"
            );
        }
    }
}
