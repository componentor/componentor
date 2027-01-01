//! Tests of CSS that somebody wrote: in the elements, on the page, and in the text of a page.

use serde_json::{Value as Json, json};

use super::tests::Dice;
use super::*;
use crate::Id;

const PICTURE: &str = "0198b7c4-6f8e-7a51-9b1e-2f6d3c4b5a69";

fn page(text: &str) -> Page {
    Page::from_new_text(text, &Elements::built_in(), &Dice::new(1)).unwrap_or_else(|error| panic!("{text}: {error}"))
}

fn refused(text: &str) -> String {
    Page::from_new_text(text, &Elements::built_in(), &Dice::new(1))
        .unwrap_err()
        .to_string()
}

fn rendered(page: &Page) -> Rendered {
    page.render(&Look::plain(&Pictures::default()))
}

#[test]
fn css_is_for_the_page_and_for_one_element() {
    let page = page(
        "<css>\n.card { color: red }\n@keyframes up { to { top: 0 } }\n</css>\n\
         <section class=\"card is-wide\" css=\"&:hover { top: 0 } font-family: 'Own One'\"><paragraph>a</paragraph></section>",
    );
    let shown = rendered(&page);
    assert!(
        shown
            .css
            .contains("@layer custom.page{.card{color:red}@keyframes up{to{top:0}}}@layer custom.element{.k-"),
        "{}",
        shown.css
    );
    let class = shown.css.split("@layer custom.element{.").nth(1).unwrap();
    let class = class.split('{').next().unwrap();
    assert!(
        shown.html.contains(&format!("card is-wide {class}\"")),
        "{}",
        shown.html
    );
    assert!(
        !shown.html.contains("top:"),
        "the CSS itself is in the style alone: {}",
        shown.html
    );
    assert!(shown.families.contains("own one"));
}

#[test]
fn css_that_can_not_be_read_any_longer_is_kept_and_not_shown() {
    let json = json!({ "format": 1, "root": [
        { "id": "aaaaaaaaaa", "type": "core/css", "version": 1, "props": {}, "style": { "css": "a { color: </style> }" } },
        { "id": "bbbbbbbbbb", "type": "core/spacer", "version": 1, "props": {},
          "style": { "css": "position: fixed", "class": "c-menu mine s-abc" } },
    ]});
    let page = Page::from_json(&json, &Elements::built_in()).unwrap();
    let shown = rendered(&page);
    assert!(!shown.css.contains("custom"), "{}", shown.css);
    assert!(
        shown.html.contains(" mine\"") && !shown.html.contains("s-abc"),
        "{}",
        shown.html
    );
    assert_eq!(page.to_json()["root"], json["root"]);
    // It's also the same after it was written as text.
    let text = page.to_text(true);
    assert_eq!(page.edits_from_text(&text, &Dice::new(1)).unwrap(), [], "{text}");
}

#[test]
fn the_text_of_a_page_has_css_as_it_is_written_in_a_file() {
    let page = page(
        "<css>\nheader {\n  position: sticky; /* stays */\n}\na > b::after { content: \"<b>&amp;\"; }\n</css>\n\
         <section css=\"&:hover { top: 0 }\"/>\n\
         <section css='a::before { content: \"x\"; }\n\n\ttop: 0;'/>",
    );
    let text = page.to_text(false);
    assert_eq!(
        text,
        "<css>\nheader {\n  position: sticky; /* stays */\n}\na > b::after { content: \"<b>&amp;\"; }\n</css>\n\
         <section css=\"&:hover { top: 0 }\"/>\n\
         <section css='\na::before { content: \"x\"; }\n\n\ttop: 0;\n'/>\n"
    );
    assert_eq!(page.edits_from_text(&text, &Dice::new(1)).unwrap(), []);
    let lines: Vec<_> = page
        .to_text_and_lines()
        .1
        .iter()
        .map(|one| (one.first, one.last))
        .collect();
    assert_eq!(lines, [(1, 6), (7, 7), (8, 12)]);
}

#[test]
fn a_mistake_in_css_has_the_line_and_the_character_in_the_whole_text() {
    for (text, says) in [
        (
            "<divider/>\n<css>\n\na {\n  color red;\n}\n</css>",
            "line 5, character 3: ",
        ),
        ("<divider/>\n<css>a { color red; }</css>", "line 2, character 10: "),
        ("<divider/>\n<spacer css=\"color red\"/>", "line 2, character 14: "),
        (
            "<divider/>\n<spacer css='\n\n  top: 0;\n  color red'/>",
            "line 5, character 3: ",
        ),
        // The line of the element, for what isn't about CSS.
        ("<divider/>\n<spacer css='\n  top: 0;' class='s-x'/>", "line 2: `class`"),
    ] {
        let found = refused(text);
        assert!(found.contains(says), "{text}: {found}");
    }
    let page = page("<divider/>");
    let error = page.edits_from_text("<divider css=\"position: fixed\"/>", &Dice::new(1));
    let error = error
        .and_then(|edits| page.edited(&edits, &Dice::new(1)).map(|_| edits))
        .unwrap_err();
    assert!(error.to_string().contains("`position` of one element"), "{error}");
}

#[test]
fn a_picture_in_css_is_one_that_the_page_uses() {
    let page = page(&format!(
        "<css>header {{ background: url(\"picture:{PICTURE}\") }}</css><spacer css=\"color: red\"/>"
    ));
    let id: Id = PICTURE.parse().unwrap();
    assert_eq!(page.picture_ids().collect::<Vec<_>>(), [id]);
    assert_eq!(ids_in(&page.to_json())[0], [id]);
    assert!(rendered(&page).css.contains("background:url(\"\")"));
    let without = page.without_in_css(&BTreeSet::from([id]));
    assert_eq!(without.root()[0].css(), Some("header { background: url(\"#gone\") }"));
    assert!(without.checked().is_ok());
}

#[test]
fn css_is_not_a_part_of_the_look_that_is_copied() {
    let page = page("<spacer css=\"color: red\" class=\"mine\" style=\"height: 3rem\"/><spacer/>");
    let [one, other] = page.root() else { panic!() };
    assert_eq!(
        Json::Object(other.style_like(one)),
        json!({ "base": { "height": "3rem" } })
    );
    assert_eq!(
        Json::Object(one.style_like(other)),
        json!({ "base": { "height": null } })
    );
}

#[test]
fn css_can_be_changed_and_taken_away() {
    let page = page("<spacer/>");
    let block = page.root()[0].id();
    let set = |page: &Page, css: Json| {
        let style = json!({ "css": css }).as_object().unwrap().clone();
        page.edited(&[Edit::SetStyle { block, style }], &Dice::new(1))
    };
    let with = set(&page, json!("\r\n\ntop: 0;\r\n")).unwrap().page;
    assert_eq!(with.root()[0].css(), Some("top: 0;"));
    assert!(set(&with, json!("top 0")).is_err());
    assert_eq!(set(&with, Json::Null).unwrap().page, page);
    assert_eq!(set(&with, json!(" ")).unwrap().page, page);
}
