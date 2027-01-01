//! Sections that are made already, for whoever begins with an empty page (record 0005, step 4).
//!
//! Each is a text, as anybody could have written it in the code view, in `crates/core/sections`. Its first line is what it's
//! called. They are made of the site's own design, so they look as the rest of it, and what they say is what to write there.

use serde_json::{Value as Json, json};

use super::element::closest;
use super::site::Site;
use crate::content::template::Part;

macro_rules! ready {
    ($name:literal) => {
        [
            $name,
            include_str!(concat!("../../sections/", $name, "/en.txt")),
            include_str!(concat!("../../sections/", $name, "/nb.txt")),
        ]
    };
}

const ALL: [[&str; 3]; 9] = [
    ready!("welcome"),
    ready!("reasons"),
    ready!("steps"),
    ready!("prices"),
    ready!("quote"),
    ready!("questions"),
    ready!("questions-folded"),
    ready!("contact"),
    ready!("last-word"),
];

/// What each part of a page can begin as. The first is the one that is proposed.
const PARTS: [(Part, &[[&str; 3]]); 5] = [
    (
        Part::Header,
        &[
            ready!("header-line"),
            ready!("header-button"),
            ready!("header-middle"),
            ready!("header-dark"),
        ],
    ),
    (
        Part::Footer,
        &[ready!("footer-columns"), ready!("footer-line"), ready!("footer-dark")],
    ),
    (
        Part::Single,
        &[
            ready!("single-post"),
            ready!("single-more"),
            ready!("single-page"),
            ready!("single-plain"),
        ],
    ),
    (Part::List, &[ready!("list-lines"), ready!("list-cards")]),
    (Part::NotFound, &[ready!("missing-middle"), ready!("missing-more")]),
];

/// All of them: `name`, `label` in the closest language to `language`, and `text` in the closest to that of the page.
#[must_use]
pub fn ready_sections(language: &str, of_page: &str) -> Json {
    ALL.iter().map(|one| to_json(one, [language, of_page])).collect()
}

/// Those for a part of every page, in the same way. A footer has the menu of the footer when the site has one, and otherwise the
/// one that every site has.
#[must_use]
pub fn ready_parts(part: Part, language: &str, of_page: &str, site: &Site) -> Json {
    let has_menu = site.menus.get("footer").is_some_and(|links| !links.is_empty());
    let of_part = PARTS.iter().filter(|(of, _)| *of == part).flat_map(|(_, all)| *all);
    let mut all: Vec<Json> = of_part.map(|one| to_json(one, [language, of_page])).collect();
    if part.is_main() {
        // What they say is right as it is, on every site.
        for one in &mut all {
            one["is_ready"] = true.into();
        }
    }
    if !has_menu {
        for one in &mut all {
            one["text"] = one["text"]
                .as_str()
                .unwrap_or_default()
                .replace(" menu=\"footer\"", "")
                .into();
        }
    }
    all.into()
}

fn to_json(one: &[&str; 3], languages: [&str; 2]) -> Json {
    let [(label, _), (_, text)] = languages.map(|tag| one[closest(tag) + 1].split_once('\n').unwrap_or_default());
    json!({ "name": one[0], "label": label, "text": text })
}

#[cfg(test)]
mod tests {
    use crate::page::tests::Dice;
    use crate::page::{Elements, Lacks, Page, SiteLink};

    use super::*;

    #[test]
    fn each_is_a_page_that_can_be_saved() {
        for language in ["en", "nb"] {
            let site = Site {
                menus: [("footer".to_owned(), vec![SiteLink::default()])].into(),
                ..Site::default()
            };
            let mut all = vec![ready_sections(language, language)];
            for part in Part::ALL {
                all.push(ready_parts(part, language, language, &site));
                all.push(ready_parts(part, language, language, &Site::default()));
            }
            for one in all.iter().flat_map(|all| all.as_array().unwrap()) {
                let text = one["text"].as_str().unwrap();
                let page = Page::from_new_text(text, &Elements::built_in(), &Dice::new(1));
                let page = page.unwrap_or_else(|error| panic!("{language} {}: {error}", one["name"]));
                assert!(!one["label"].as_str().unwrap().is_empty());
                let is_ready = one["is_ready"] == true;
                assert!(is_ready || (page.is_built() && page.root().len() == 1));
                assert_eq!(page.reminders(), [], "{}", one["name"]);
                // Whoever publishes it as it is hears of each text in it, and of nothing else.
                let examples = page.clone().as_examples();
                let left = examples.reminders();
                assert!(left.iter().all(|one| matches!(one.lacks, Lacks::Words(_))));
                let texts = page
                    .elements()
                    .filter_map(|element| element.props().get("text")?.as_str());
                let texts = texts.filter(|text| !text.is_empty() && text.parse::<u8>().is_err());
                assert_eq!(left.len(), texts.count());
                // Written as the code view writes it, so that nobody learns two ways.
                assert_eq!(page.to_text(false).trim(), text.trim(), "{language} {}", one["name"]);
            }
        }
    }
}
