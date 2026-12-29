//! Sections that are made already, for whoever begins with an empty page (record 0005, step 4).
//!
//! Each is a text, as anybody could have written it in the code view, in `crates/core/sections`. Its first line is what it's
//! called. They are made of the site's own design, so they look as the rest of it, and what they say is what to write there.

use serde_json::{Value as Json, json};

use super::element::closest;

const ALL: [[&str; 3]; 8] = [
    [
        "welcome",
        include_str!("../../sections/welcome/en.txt"),
        include_str!("../../sections/welcome/nb.txt"),
    ],
    [
        "reasons",
        include_str!("../../sections/reasons/en.txt"),
        include_str!("../../sections/reasons/nb.txt"),
    ],
    [
        "steps",
        include_str!("../../sections/steps/en.txt"),
        include_str!("../../sections/steps/nb.txt"),
    ],
    [
        "prices",
        include_str!("../../sections/prices/en.txt"),
        include_str!("../../sections/prices/nb.txt"),
    ],
    [
        "quote",
        include_str!("../../sections/quote/en.txt"),
        include_str!("../../sections/quote/nb.txt"),
    ],
    [
        "questions",
        include_str!("../../sections/questions/en.txt"),
        include_str!("../../sections/questions/nb.txt"),
    ],
    [
        "contact",
        include_str!("../../sections/contact/en.txt"),
        include_str!("../../sections/contact/nb.txt"),
    ],
    [
        "last-word",
        include_str!("../../sections/last-word/en.txt"),
        include_str!("../../sections/last-word/nb.txt"),
    ],
];

/// All of them, in the closest language to `language`: `name`, `label` and `text`.
#[must_use]
pub fn ready_sections(language: &str) -> Json {
    let place = closest(language) + 1;
    ALL.iter()
        .map(|one| {
            let (label, text) = one[place].split_once('\n').unwrap_or_default();
            json!({ "name": one[0], "label": label, "text": text })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::page::tests::Dice;
    use crate::page::{Elements, Page};

    use super::*;

    #[test]
    fn each_is_a_page_that_can_be_saved() {
        for language in ["en", "nb"] {
            for one in ready_sections(language).as_array().unwrap() {
                let text = one["text"].as_str().unwrap();
                let page = Page::from_new_text(text, &Elements::built_in(), &Dice::new(1));
                let page = page.unwrap_or_else(|error| panic!("{language} {}: {error}", one["name"]));
                assert_eq!(page.root().len(), 1);
                assert!(page.is_built() && !one["label"].as_str().unwrap().is_empty());
                assert_eq!(page.reminders(), [], "{}", one["name"]);
                // Written as the code view writes it, so that nobody learns two ways.
                assert_eq!(page.to_text(false).trim(), text.trim(), "{language} {}", one["name"]);
            }
        }
    }
}
