//! What holds for any page, any text and any edit.

use std::collections::BTreeSet;
use std::time::Instant;

use serde_json::json;

use crate::Error;
use crate::page::tests::{Dice, new_page, random_changes, random_edit, random_page, stored};
use crate::page::{Edit, Element, Elements, MAX_DEPTH, MAX_ELEMENTS, Page, style};

fn read(text: &str) -> crate::Result<Page> {
    Page::from_text(text, &Elements::built_in(), &Dice::new(3))
}

fn why_not(text: &str) -> String {
    match Page::from_new_text(text, &Elements::built_in(), &Dice::new(3)) {
        Err(Error::Invalid(message)) => message,
        other => panic!("{other:?} for {text}"),
    }
}

/// What the text says is there, and how often an element of `page` is still itself.
fn apply(page: &Page, text: &str, dice: &Dice) -> Page {
    let edits = page
        .edits_from_text(text, dice)
        .unwrap_or_else(|error| panic!("{error}\n{text}"));
    page.edited(&edits, dice)
        .unwrap_or_else(|error| panic!("{error}\n{edits:?}\n{text}"))
        .page
}

fn ids(page: &Page) -> BTreeSet<String> {
    page.elements()
        .map(|element| element.id().as_str().to_owned())
        .collect()
}

/// The page with every style as it's written when somebody saves it. The random ones have some as they never are.
fn tidy(mut page: Page) -> Page {
    fn all(elements: &mut [Element]) {
        for element in elements {
            if let Some(definition) = element.definition() {
                element.style = style::check(definition, element.style.clone()).unwrap();
            }
            element.slots.values_mut().for_each(|inside| all(inside));
        }
    }
    all(&mut page.root);
    page
}

const BAKERY: &str = "\
<section style=\"background: color.surface; paddingBlock: space.16\" style.phone=\"paddingBlock: space.10\">
  <heading level=\"1\">Bread that takes its time</heading>
  <paragraph>We bake <b>on the corner</b> by the <a href=\"/harbour\">harbour</a>.</paragraph>
  <button link=\"/order\" icon=\"basket\">Order for tomorrow</button>
</section>
<list>
  <list-item>Rye</list-item>
  <list-item>Wheat
    <list ordered>
      <list-item>White</list-item>
    </list>
  </list-item>
</list>
";

#[test]
fn a_page_reads_as_it_is_written() {
    let page = read(BAKERY).unwrap();
    assert_eq!(page.to_text(false), BAKERY);
    assert_eq!(page.elements().count(), 9);
}

#[test]
fn a_page_reads_the_same_whichever_order_its_json_has() {
    let page = |style: &str| {
        let json = format!(
            r#"{{"format":1,"root":[{{"id":"p000000001","type":"core/paragraph","version":1,"props":{{"text":"Rye"}},"style":{{"base":{{{style}}}}}}}]}}"#
        );
        Page::from_json(&serde_json::from_str(&json).unwrap(), &Elements::built_in())
            .unwrap()
            .to_text(false)
    };
    let (one, other) = (r#""color":"color.accent""#, r#""textAlign":"end""#);
    assert_eq!(page(&format!("{one},{other}")), page(&format!("{other},{one}")));
}

#[test]
fn there_and_back_is_the_same_page() {
    for seed in 0..4_000 {
        let dice = Dice::new(seed);
        let start = random_page(&dice);
        let page = random_changes(&dice, &start, 3);
        let text = page.to_text(true);
        let again = read(&text).unwrap_or_else(|error| panic!("seed {seed}: {error}\n{text}"));
        assert_eq!(again.to_json(), page.to_json(), "seed {seed}\n{text}");
        assert_eq!(again, page, "seed {seed}");
        assert_eq!(again.to_text(true), text, "seed {seed}");
        // Nothing is done to a page by saving it as it was, with the ids or without.
        for with_ids in [true, false] {
            let edits = page.edits_from_text(&page.to_text(with_ids), &dice).unwrap();
            assert!(edits.is_empty(), "seed {seed}: {edits:?}\n{text}");
        }
    }
}

/// Whatever somebody changes, saying it as text ends with the same page.
#[test]
fn an_edit_as_text_ends_as_the_edit() {
    let (mut changed, mut refused) = (0, 0);
    for seed in 0..4_000 {
        let dice = Dice::new(seed);
        let page = tidy(random_page(&dice));
        let after = random_changes(&dice, &page, 1 + dice.below(4));
        let copies = super::matching::copies(&page, &after);
        changed += u32::from(after != page);
        for with_ids in [true, false] {
            let text = after.to_text(with_ids);
            if let Err(error) = page.edits_from_text(&text, &dice) {
                // About an element that the site doesn't know: it looks like a new one when it has changed inside, or
                // one of its slots can't be filled again.
                let error = error.to_string();
                let is_one = error.contains("Keep its `id`") || error.contains("Save the new first");
                assert!(is_one, "seed {seed}: {error}");
                refused += 1;
                continue;
            }
            // Without the ids the page says the same, whichever elements are taken to be the old ones.
            let end = apply(&page, &text, &dice);
            assert_eq!(end.to_text(false), after.to_text(false), "seed {seed}");
            // What is inside a copy of an element that the site doesn't know gets ids of its own.
            assert!(!with_ids || end == after || !copies.is_empty(), "seed {seed}");
        }
    }
    assert!(changed > 1_500 && refused < 100, "{changed} and {refused}");
}

/// What a browser did can be sent as edits, whatever it was.
#[test]
fn from_one_page_to_another_there_are_edits() {
    for seed in 0..4_000 {
        let dice = Dice::new(seed);
        let page = tidy(random_page(&dice));
        let after = random_changes(&dice, &page, 1 + dice.below(4));
        let Ok(edits) = page.edits_to(&after) else { continue };
        let read = |edit: &Edit| Edit::from_json(edit.to_json().as_object().unwrap()).unwrap().unwrap();
        let sent: Vec<_> = edits.iter().map(read).collect();
        assert_eq!(sent, edits, "seed {seed}");
        let copies = super::matching::copies(&page, &after);
        let end = page.edited(&sent, &dice).unwrap().page;
        assert!(end == after || !copies.is_empty(), "seed {seed}");
    }
}

/// Where each element stands, in what we write and in what people write.
#[test]
fn every_element_has_its_lines() {
    let page = read(BAKERY).unwrap();
    let (text, lines) = page.to_text_and_lines();
    assert_eq!(text, BAKERY);
    let ids: Vec<_> = page.elements().map(|element| element.id).collect();
    assert_eq!(lines.iter().map(|lines| lines.id).collect::<Vec<_>>(), ids);
    let all: Vec<_> = text.lines().collect();
    for (lines, element) in lines.iter().zip(page.elements()) {
        let tag = super::write::tag(&element.ty);
        assert!(
            all[lines.first - 1].trim_start().starts_with(&format!("<{tag}")),
            "{lines:?}"
        );
        assert!(
            all[lines.last - 1].ends_with(&format!("</{tag}>")) || all[lines.last - 1].ends_with("/>"),
            "{lines:?}"
        );
    }
    assert_eq!(page.read_beside(&text, &Dice::new(1)).unwrap(), (Vec::new(), lines));
    let (edits, lines) = page
        .read_beside("\n<divider/> <paragraph>One\n two</paragraph>", &Dice::new(1))
        .unwrap();
    assert!(!edits.is_empty());
    assert_eq!(
        lines.iter().map(|lines| (lines.first, lines.last)).collect::<Vec<_>>(),
        [(2, 2), (2, 3)]
    );
}

/// Somebody else saved something while the text was being written. The text says what its writer did, and not that the
/// other's work should go.
#[test]
fn what_others_did_meanwhile_stays() {
    let (mut both, mut refused) = (0, 0);
    for seed in 0..6_000 {
        let dice = Dice::new(seed);
        let page = random_page(&dice);
        let (hers, his) = (random_edit(&dice, &page), random_edit(&dice, &page));
        let is_simple = |edit: &Edit| {
            matches!(
                edit,
                Edit::ReplaceText { .. } | Edit::Set { .. } | Edit::SetStyle { .. } | Edit::Remove { .. }
            )
        };
        if !is_simple(&hers) {
            continue;
        }
        let one = |page: &Page, edit: &Edit| page.edited(std::slice::from_ref(edit), &Dice::new(seed));
        let (Ok(mine), Ok(other)) = (one(&page, &hers), one(&page, &his)) else {
            continue;
        };
        let edits = page.edits_from_text(&mine.page.to_text(true), &dice).unwrap();
        // As text and as an edit: both can be done, with the same end, or neither. Only what both have removed is no
        // mistake in a text.
        let is_gone = matches!(hers, Edit::Remove { block } if other.page.get(block).is_none());
        let text = mine.page.to_text(true);
        match (other.page.edited_as_text(&page, &text, &dice), one(&other.page, &hers)) {
            (Ok(text), Ok(edit)) => {
                // Saying what is there already is an edit, but in a text nobody can see that it was said.
                if mine.page != page && other.touched.is_disjoint(&mine.touched) {
                    both += 1;
                    assert_eq!(
                        text.page.to_json(),
                        edit.page.to_json(),
                        "seed {seed}: {hers:?} {his:?}"
                    );
                }
            }
            (Err(_), _) => refused += 1,
            (Ok(_), Err(error)) => assert!(edits.is_empty() || is_gone, "seed {seed}: {error} {hers:?} {his:?}"),
        }
    }
    assert!(both > 300, "{both} and {refused}");
}

#[test]
fn an_element_without_its_id_is_still_the_same() {
    let page = read(BAKERY).unwrap();
    let start = ids(&page);
    let dice = Dice::new(5);
    let keeps = |text: &str, gone: usize, new: usize| {
        let after = apply(&page, text, &dice);
        assert_eq!(after.to_text(false), read(text).unwrap().to_text(false));
        let now = ids(&after);
        assert_eq!(
            (start.difference(&now).count(), now.difference(&start).count()),
            (gone, new),
            "{text}"
        );
        page.edits_from_text(text, &dice).unwrap()
    };
    // Another text, another level, another place, one more and one less.
    let edits = keeps(&BAKERY.replace("takes its time", "is worth the wait"), 0, 0);
    assert!(matches!(edits[..], [Edit::ReplaceText { .. }]), "{edits:?}");
    let edits = keeps(&BAKERY.replace("level=\"1\"", "level=\"2\""), 0, 0);
    assert!(matches!(edits[..], [Edit::Set { .. }]), "{edits:?}");
    let edits = keeps(&BAKERY.replace("paddingBlock: space.16", "gap: space.4"), 0, 0);
    assert!(matches!(edits[..], [Edit::SetStyle { .. }]), "{edits:?}");
    let button = "  <button link=\"/order\" icon=\"basket\">Order for tomorrow</button>\n";
    let edits = keeps(&format!("{}{button}", BAKERY.replace(button, "")), 0, 0);
    assert!(matches!(edits[..], [Edit::Move { .. }]), "{edits:?}");
    let edits = keeps(&BAKERY.replace(button, ""), 1, 0);
    assert!(matches!(edits[..], [Edit::Remove { .. }]), "{edits:?}");
    let edits = keeps(&BAKERY.replace(button, &format!("{button}<divider/>")), 0, 1);
    assert!(matches!(edits[..], [Edit::Insert { .. }]), "{edits:?}");
    // Something new around everything.
    let edits = keeps(&format!("<container>{BAKERY}</container>"), 0, 1);
    assert!(
        matches!(edits[..], [Edit::Insert { .. }, Edit::Move { .. }, Edit::Move { .. }]),
        "{edits:?}"
    );
}

#[test]
fn people_can_write_it_as_they_like() {
    let page = read(
        "<heading level=2>\n   Salt & pepper,\n   <strong>both</strong>\n   of&nbsp;them<br/>\n  at &quot;once&quot; &#x2019;\n</heading>\
         <section style=\"padding-block: space.4;\"></section>",
    );
    let page = page.unwrap();
    let text = page.elements().next().unwrap().plain().unwrap();
    assert_eq!(text, "Salt & pepper, both of\u{a0}them\nat \"once\" \u{2019}");
    assert_eq!(
        page.to_text(false),
        "<heading level=\"2\">Salt &amp; pepper, <b>both</b> of&nbsp;them<br>at \"once\" \u{2019}</heading>\n\
         <section style=\"paddingBlock: space.4\"/>\n"
    );
}

#[test]
fn what_is_wrong_is_said_with_its_line() {
    let on_line_3 = |inside: &str| why_not(&format!("<section>\n  <divider/>\n  {inside}\n</section>\n"));
    for (inside, says) in [
        ("<heading level=\"9\">Hi</heading>", "a whole number from 1 to 6"),
        ("<heading>Hi</heading>", "missing"),
        ("<heading level=\"1\" size=\"3\">Hi</heading>", "no setting `size`"),
        (
            "<marquee>Hi</marquee>",
            "there's no element `<marquee>`. This site has `<",
        ),
        ("<script>alert(1)</script>", "there's no element `<script>`"),
        ("<paragraph onclick=\"alert(1)\">Hi</paragraph>", "no setting `onclick`"),
        ("<button link=\"javascript:alert(1)\">Hi</button>", "a link can't go to"),
        (
            "<paragraph><a href=\"javascript:alert(1)\">Hi</a></paragraph>",
            "a link can't go to",
        ),
        ("<divider style=\"position: fixed\"/>", "has no `position`"),
        (
            "<divider style=\"width: url(https://example.com)\"/>",
            "in a style must be",
        ),
        ("<divider style=\"width\"/>", "has no `:`"),
        ("<paragraph>Hi", "`<paragraph>` has no end before `</section>`"),
        ("<divi\n<divider/>", "this tag has no end"),
        ("<paragraph><b>Hi</paragraph>", "`<b>` has no end before `</paragraph>`"),
        (
            "<paragraph><b><i>Hi</b></i></paragraph>",
            "`<i>` has no end before `</b>`",
        ),
        ("Hi", "a `<section>` has no text of its own"),
        ("<!-- note -->", "can't be kept"),
        ("<divider / >", "a tag looks like"),
        ("<divider width=wide/>", "in quotes"),
        ("<divider id=\"no\"/>", "id"),
        ("<divider/></list>", "`</list>` ends something that never began"),
        ("<list-item>Hi</list-item>", "list"),
        ("<paragraph>&nosuch;</paragraph>", "isn't a character"),
        ("<paragraph text=\"Hi\"/>", "between the tags"),
        (
            "<section><slot name=\"aside\"><divider/></slot></section>",
            "has no `<slot>`",
        ),
    ] {
        let message = on_line_3(inside);
        assert!(
            message.starts_with("line 3: ") && message.contains(says),
            "{inside}: {message}"
        );
    }
    assert!(why_not("<section>\n<divider/>").starts_with("line 1: `<section>` has no end"));
    assert!(why_not("\n<divider id=\"aaaaaaaaaa\"/>\n<divider id=\"aaaaaaaaaa\"/>").starts_with("line 3: "));
    let deep = MAX_DEPTH + 1;
    let deep = format!("{}{}", "<section>\n".repeat(deep), "</section>".repeat(deep));
    assert!(why_not(&deep).starts_with(&format!("line {}: ", MAX_DEPTH + 1)));
    let many = why_not(&"<divider/>\n".repeat(MAX_ELEMENTS + 1));
    assert!(many.starts_with(&format!("line {}: ", MAX_ELEMENTS + 1)), "{many}");
}

/// An error that only a new or changed element can have is about its line too, and an unknown one can't be changed.
#[test]
fn what_cannot_be_saved_is_said_with_its_line() {
    let old = json!({ "format": 1, "root": [
        { "id": "aaaaaaaaaa", "type": "acme/slider", "version": 7, "props": { "speed": 3 }, "style": {} },
    ] });
    let page = stored(&old).unwrap();
    let text = page.to_text(true);
    assert_eq!(text, "<acme:slider speed=3 version=\"7\" id=\"aaaaaaaaaa\"/>\n");
    let dice = Dice::new(1);
    let error = |text: &str| page.edits_from_text(text, &dice).unwrap_err().to_string();
    let message = error(&format!("<divider/>\n{}", text.replace('3', "4")));
    assert!(
        message.contains("line 2: ") && message.contains("only be copied as it is, moved or removed"),
        "{message}"
    );
    let message = error(&format!("{text}\n<acme:slider version=\"7\"/>"));
    assert!(message.contains("line 3: "), "{message}");
    let set = Elements::built_in();
    let message = Page::from_new_text(&format!("\n{text}"), &set, &dice)
        .unwrap_err()
        .to_string();
    assert!(message.contains("line 2: "), "{message}");
    assert!(Page::from_new_text(BAKERY, &set, &dice).is_ok());
}

/// Any text gives a page or a line, and what it gives is a page as any other.
#[test]
fn any_text_is_a_page_or_a_mistake_with_a_line() {
    const PARTS: [&str; 40] = [
        "<",
        ">",
        "/>",
        "</",
        "\"",
        "'",
        "=",
        "{",
        "}",
        "&",
        ";",
        "&#",
        "&#0;",
        "&#x110000;",
        "<b>",
        "</b>",
        "<i>",
        "<a href=\"/x\">",
        "</a>",
        "<br>",
        "<section>",
        "</section>",
        "<paragraph>",
        "</paragraph>",
        "<heading level=1>",
        "</heading>",
        "<slot name=\"x\">",
        "</slot>",
        " style=\"gap: space.4\"",
        " style={{}}",
        " more.settings={{\"a\":1}}",
        " id=\"aaaaaaaaaa\"",
        " version=9",
        "\n",
        " ",
        "🫐",
        "\u{0}",
        "text",
        "<acme:x version=2>",
        "</acme:x>",
    ];
    let (mut pages, mut mistakes) = (0, 0);
    for seed in 0..30_000 {
        let dice = Dice::new(seed);
        let text = if dice.below(2) == 0 {
            (0..dice.below(12)).map(|_| *dice.one(&PARTS)).collect()
        } else {
            // A good one, with something put in or taken out anywhere.
            let mut text: Vec<char> = random_page(&dice).to_text(dice.below(2) == 0).chars().collect();
            for _ in 0..=dice.below(2) {
                let at = dice.below(text.len());
                if dice.below(2) == 0 && !text.is_empty() {
                    text.remove(at);
                } else {
                    text.splice(at..at, dice.one(&PARTS).chars());
                }
            }
            text.into_iter().collect::<String>()
        };
        match read(&text) {
            Ok(page) => {
                pages += 1;
                assert_eq!(stored(&page.to_json()).unwrap(), page, "seed {seed}");
                assert_eq!(read(&page.to_text(true)).unwrap(), page, "seed {seed}");
            }
            Err(Error::Invalid(message)) => {
                mistakes += 1;
                let number = message.strip_prefix("line ").and_then(|rest| rest.split_once(": "));
                let number: usize = number
                    .and_then(|(number, _)| number.parse().ok())
                    .unwrap_or_else(|| panic!("{message}"));
                assert!(
                    (1..=text.lines().count().max(1) + 1).contains(&number),
                    "seed {seed}: {message}"
                );
            }
            Err(other) => panic!("seed {seed}: {other}"),
        }
        let page = random_page(&dice);
        if let Ok(edits) = page.edits_from_text(&text, &dice) {
            let _ = page.edited(&edits, &dice);
        }
    }
    assert!(pages > 3_000 && mistakes > 10_000, "{pages} and {mistakes}");
}

/// Texts that are made to take long take about as long as others of their size.
#[test]
fn no_text_is_slow() {
    let much = |part: &str| part.repeat(1_000_000 / part.len());
    let texts = [
        much("<"),
        much("&"),
        much("&#"),
        much("<b>"),
        much("<section>"),
        much("{"),
        format!("<paragraph>{}</paragraph>", much("<b>a</b> ")),
        format!("<paragraph>{}</paragraph>", much("<b></b>")),
        format!("<paragraph>{}</paragraph>", much("\n ")),
        format!("<paragraph>{}</paragraph>", much("<br>\n")),
        format!("<section style=\"{}\"/>", much("gap: space.4;")),
        format!("<section style=\"{}\"/>", much(";")),
        format!("<section style=\"{}\"/>", much("-")),
        format!("<acme:x version=1 a={{{}}}/>", much("[")),
        format!(
            "<acme:x version=1 {}/>",
            (0..100_000).map(|n| format!("a{n} ")).collect::<String>()
        ),
        format!("<acme:x version=1>{}</acme:x>", much("<slot name=\"a\"/>")),
    ];
    for text in texts {
        let began = Instant::now();
        let _ = read(&text);
        let took = began.elapsed().as_secs();
        assert!(
            took < 10,
            "{took} seconds for {:?}",
            text.chars().take(60).collect::<String>()
        );
    }
    // Two pages at the limit that have nothing in common, or everything, in the other order.
    let dice = Dice::new(1);
    let item = |number: usize| json!({ "type": "core/paragraph", "props": { "text": format!("{number}") } });
    let root: Vec<_> = (0..MAX_ELEMENTS).map(item).collect();
    let page = new_page(&json!({ "root": root }), &dice).unwrap();
    let lines = |numbers: &mut dyn Iterator<Item = usize>| -> String {
        numbers
            .map(|number| format!("<paragraph>{number}</paragraph>\n"))
            .collect()
    };
    for text in [
        lines(&mut (0..MAX_ELEMENTS).rev()),
        lines(&mut (MAX_ELEMENTS..2 * MAX_ELEMENTS)),
        "<divider/>".repeat(MAX_ELEMENTS),
    ] {
        let began = Instant::now();
        let edits = page.edits_from_text(&text, &dice).unwrap();
        let after = page.edited(&edits, &dice).unwrap().page;
        assert_eq!(after.to_text(false), read(&text).unwrap().to_text(false));
        let took = began.elapsed().as_secs();
        assert!(took < 20, "{took} seconds");
    }
}
