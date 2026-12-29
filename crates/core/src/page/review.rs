//! What a review of steps 1 to 3 of the website builder found. A test that fails here is a finding.

use std::collections::BTreeSet;
use std::process::Command;
use std::time::Instant;

use serde_json::{Value as Json, json};

use super::tests::{Dice, html, new_page, stored};
use super::{BlockId, Edit, MAX_ELEMENTS, Page, Reminder};

fn edits(list: &[Json]) -> Vec<Edit> {
    let edits = list.iter();
    edits
        .map(|edit| Edit::from_json(edit.as_object().unwrap()).unwrap().unwrap())
        .collect()
}

fn name(letter: char, number: usize) -> String {
    format!("{letter}{number:09}")
}

/// Edits that make an element twice as large each time: copy it, and move the copy into it.
fn doubling(rounds: usize) -> Vec<Json> {
    let edits = |round| {
        let copy = name('b', round);
        [
            json!({ "do": "duplicate", "block": "aaaaaaaaaa", "as": copy }),
            json!({ "do": "move", "block": copy, "at": { "end_of": "aaaaaaaaaa" } }),
        ]
    };
    (0..rounds).flat_map(edits).collect()
}

/// The same, where the copy goes into the last of the chain, so it's twice as deep each time. The ids inside a copy
/// follow from the first, so whoever sends this can work them out.
fn deepening(rounds: usize) -> Vec<Json> {
    let mut list = Vec::new();
    let mut last: BlockId = "aaaaaaaaaa".parse().unwrap();
    for round in 0..rounds {
        let copy = name('b', round);
        list.push(json!({ "do": "duplicate", "block": "aaaaaaaaaa", "as": copy }));
        list.push(json!({ "do": "move", "block": copy, "at": { "end_of": last.as_str() } }));
        let first: BlockId = copy.parse().unwrap();
        last = if round == 0 {
            first
        } else {
            first.for_copy_of(last, &BTreeSet::new())
        };
    }
    list
}

fn one_container() -> Page {
    let root = json!([{ "id": "aaaaaaaaaa", "type": "core/container" }]);
    new_page(&json!({ "root": root }), &Dice::new(1)).unwrap()
}

/// Copying in one request must stop at the limit, not first when all of it is done. Each round takes twice the memory
/// and more time, and 500 edits are allowed: 250 rounds.
#[test]
fn copying_stops_at_the_limit_of_a_page() {
    let page = one_container();
    for rounds in [12, 14, 16] {
        let began = Instant::now();
        let error = page.edited(&edits(&doubling(rounds)), &Dice::new(2)).unwrap_err();
        eprintln!("{rounds} rounds, {} edits: {:?}, {error}", rounds * 2, began.elapsed());
    }
    let error = page
        .edited(&edits(&doubling(14)), &Dice::new(2))
        .unwrap_err()
        .to_string();
    // It's refused where the page gets too large, so the error has the number of an edit before the last.
    assert!(error.contains("edit ") && !error.contains("edit 28 of"), "{error}");
}

/// Elements inside each other, 32,768 deep and made by 30 edits, are refused, and don't take the program down. A stack that is full ends the
/// whole server, so this does it in a process of its own, on a thread as large as those of the server (2 MiB).
#[test]
fn deep_pages_are_refused_and_do_not_end_the_program() {
    const CHILD: &str = "COMPONENTOR_REVIEW_DEEP";
    if std::env::var_os(CHILD).is_some() {
        let page = one_container();
        let list = edits(&deepening(15));
        let thread = std::thread::Builder::new().stack_size(2 * 1024 * 1024);
        let doing = thread.spawn(move || page.edited(&list, &Dice::new(2)).map(|_| ()).unwrap_err());
        eprintln!("refused: {}", doing.unwrap().join().unwrap());
        return;
    }
    let size: usize = deepening(15).iter().map(|edit| edit.to_string().len()).sum();
    eprintln!("{size} bytes of edits");
    let test = "page::review::deep_pages_are_refused_and_do_not_end_the_program";
    let child = Command::new(std::env::current_exe().unwrap())
        .args([test, "--exact", "--nocapture"])
        .env(CHILD, "1")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&child.stderr);
    assert!(child.status.success(), "{}: {said}", child.status);
}

/// 500 edits that stay below every limit: copy 990 elements, take the copy away, and so on.
#[test]
fn many_edits_on_a_large_page_are_quick() {
    let inside: Vec<_> = (0..990).map(|_| json!({ "type": "core/container" })).collect();
    let root = json!([{ "id": "aaaaaaaaaa", "type": "core/container", "slots": { "default": inside } }]);
    let page = new_page(&json!({ "root": root }), &Dice::new(1)).unwrap();
    // Each of those inside has something in it too, so that there are many places.
    let list: Vec<Json> = (0..20)
        .flat_map(|round| {
            [
                json!({ "do": "duplicate", "block": "aaaaaaaaaa", "as": name('b', round) }),
                json!({ "do": "remove", "block": name('b', round) }),
            ]
        })
        .collect();
    let began = Instant::now();
    page.edited(&edits(&list), &Dice::new(2)).unwrap();
    let took = began.elapsed();
    eprintln!("40 edits with flat lists: {took:?}, so 500 take {:?}", took * 25 / 2);

    let inside: Vec<_> = (0..495)
        .map(|_| json!({ "type": "core/container", "slots": { "default": [{ "type": "core/divider" }] } }))
        .collect();
    let root = json!([{ "id": "aaaaaaaaaa", "type": "core/container", "slots": { "default": inside } }]);
    let page = new_page(&json!({ "root": root }), &Dice::new(1)).unwrap();
    let began = Instant::now();
    page.edited(&edits(&list), &Dice::new(2)).unwrap();
    let took = began.elapsed();
    eprintln!("40 edits with 500 places: {took:?}, so 500 take {:?}", took * 25 / 2);
    assert!(took.as_secs() < 5, "{took:?}");
}

const LETTERS: [&str; 22] = [
    " ", "  ", "\n", "\t", "\r", "\u{a0}", "\u{2028}", "\u{85}", "\u{feff}", "\u{200f}", "a", "\u{628}", "<", ">", "{",
    "}", "&", "&lt;", "\"", "'", "</b>", "\\",
];

fn letters(dice: &Dice, most: usize) -> String {
    (0..dice.below(most)).map(|_| *dice.one(&LETTERS)).collect()
}

/// Nothing is lost on the way to text and back, whatever is in a text, a setting, or an element nobody knows.
#[test]
fn hard_letters_come_back_from_the_text() {
    let mut read = 0;
    for seed in 0..60_000 {
        let dice = Dice::new(seed);
        let text = letters(&dice, 8);
        let count = text.chars().count();
        let mut marks = Vec::new();
        for kind in ["bold", "italic", "link"] {
            if count > 0 && dice.below(2) == 0 {
                let from = dice.below(count);
                let to = from + 1 + dice.below(count - from);
                let mut mark = json!({ "type": kind, "from": from, "to": to });
                if kind == "link" {
                    mark["href"] = json!("/a?b=\"c\"&d='<e>'");
                }
                marks.push(mark);
            }
        }
        let props = json!({ letters(&dice, 3): letters(&dice, 5), "a": [null, 1.5, -0.0, 1e300, letters(&dice, 5)], "text": 1 });
        let root = json!([
            { "id": "aaaaaaaaaa", "type": "core/paragraph", "version": 1, "props": { "text": text, "marks": marks } },
            { "id": "bbbbbbbbbb", "type": "core/video", "version": 1, "props": {
                "video": "https://vimeo.com/76979871", "title": letters(&dice, 5).replace('\n', " ") } },
            { "id": "cccccccccc", "type": "acme/card", "version": 3, "props": props,
              "style": { letters(&dice, 3): { "a": letters(&dice, 4) } },
              "slots": { "x y\"<": [{ "id": "dddddddddd", "type": "core/divider", "version": 1, "props": {},
                "style": { "base": { "newer": letters(&dice, 4), "margin": 3 } } }] } },
        ]);
        // What can't be on a page needn't come back.
        let Ok(page) = stored(&json!({ "format": 1, "root": root })) else {
            continue;
        };
        read += 1;
        let text = page.to_text(true);
        let back = Page::from_text(&text, page.set(), &dice);
        let back = back.unwrap_or_else(|error| panic!("seed {seed}: {error}\n{text}"));
        assert_eq!(back.to_json(), page.to_json(), "seed {seed}\n{text}");
    }
    assert!(read > 5_000, "{read}");
}

/// Copying must stop at 2 MB too. One paragraph can hold 200 KB, so copies of it are hundreds of megabytes before anyone
/// counts, also with a limit on the number of elements.
#[test]
fn copying_stops_at_the_size_of_a_page() {
    let root = json!([{ "id": "aaaaaaaaaa", "type": "core/container", "slots": { "default": [
        { "type": "core/paragraph", "props": { "text": "\u{1f35e}".repeat(50_000) } },
    ] } }]);
    let page = new_page(&json!({ "root": root }), &Dice::new(1)).unwrap();
    let error = page
        .edited(&edits(&doubling(8)), &Dice::new(2))
        .unwrap_err()
        .to_string();
    assert!(error.contains("edit ") && !error.contains("edit 16 of"), "{error}");
}

/// A link that is partly bold is one link, not three with the same address for someone who listens to the page.
#[test]
fn a_link_that_is_partly_bold_is_one_link() {
    let marks =
        json!([{ "type": "link", "from": 0, "to": 14, "href": "/order" }, { "type": "bold", "from": 6, "to": 9 }]);
    let root = json!([{ "type": "core/paragraph", "props": { "text": "Order rye here", "marks": marks } }]);
    let page = new_page(&json!({ "root": root }), &Dice::new(1)).unwrap();
    let html = html(&page);
    assert_eq!(html.matches("<a ").count(), 1, "{html}");
}

/// A button with an icon and no words says something, or can't be made.
#[test]
fn a_button_always_says_something() {
    for props in [
        json!({ "icon": "basket", "link": "/order" }),
        json!({ "link": "/order" }),
    ] {
        let root = json!([{ "type": "core/button", "props": props }]);
        let Ok(page) = new_page(&json!({ "root": root }), &Dice::new(1)) else {
            continue;
        };
        let html = html(&page);
        assert!(!html.contains("<span></span>") || html.contains("aria-label"), "{html}");
    }
}

/// A page full of marks is written in a moment.
#[test]
fn a_page_full_of_marks_is_written_quickly() {
    let marks: Vec<_> = (0..1_000)
        .flat_map(|at| ["bold", "italic"].map(|kind| json!({ "type": kind, "from": at * 2, "to": at * 2 + 1 })))
        .collect();
    let text = "ab".repeat(1_000);
    let root: Vec<_> = (0..18)
        .map(|_| json!({ "type": "core/paragraph", "props": { "text": text, "marks": marks } }))
        .collect();
    let page = new_page(&json!({ "root": root }), &Dice::new(1)).unwrap();
    let began = Instant::now();
    let length = html(&page).len();
    let took = began.elapsed();
    eprintln!("{length} bytes of HTML in {took:?}");
    assert!(took.as_millis() < 5_000, "{took:?}");
}

/// The text of a page with an element many levels deep, or with one id everywhere, is read or refused in a moment.
#[test]
fn hostile_texts_are_refused_quickly() {
    let page = one_container();
    let id = "aaaaaaaaaa".parse::<BlockId>().unwrap();
    let same = format!("<container id={id}/>\n").repeat(MAX_ELEMENTS);
    let deep = |depth: usize| "<container>".repeat(depth) + &"</container>".repeat(depth);
    let tree = |width: usize| {
        let mut text = String::new();
        for _ in 0..width {
            text += &deep(18);
        }
        text
    };
    for (what, text) in [
        ("one id", same.clone()),
        ("quoted id", same.replace("id=aaaaaaaaaa", "id=\"aaaaaaaaaa\"")),
        ("200,000 deep", deep(200_000)),
        ("19 deep and 100 wide", tree(105)),
        ("many versions", "<acme:x version=4294967296/>".repeat(3)),
        (
            "json 100,000 deep",
            format!(
                "<acme:x version=1 a={{{}1{}}}/>",
                "[".repeat(100_000),
                "]".repeat(100_000)
            ),
        ),
    ] {
        let began = Instant::now();
        let done = page.edits_from_text(&text, &Dice::new(3)).map(|edits| edits.len());
        let took = began.elapsed();
        eprintln!("{what}: {took:?} {done:?}");
        assert!(took.as_secs() < 5, "{what}: {took:?}");
    }
    // The same shapes over and over, moved around.
    let large = Page::from_new_text(&tree(105), page.set(), &Dice::new(4)).unwrap();
    let began = Instant::now();
    let other = tree(100) + &"<divider/>".repeat(50);
    let changes = large.edits_from_text(&other, &Dice::new(5)).unwrap();
    let after = large.edited(&changes, &Dice::new(6)).unwrap().page;
    eprintln!("the same shapes: {:?}, {} edits", began.elapsed(), changes.len());
    assert_eq!(
        after.to_text(false),
        Page::from_new_text(&other, page.set(), &Dice::new(7))
            .unwrap()
            .to_text(false)
    );
}

/// What has no name is named in the list that publishing gives, and has one that is read aloud when it says one.
#[test]
fn a_button_without_a_name_is_in_the_reminders() {
    let root = json!([
        { "id": "aaaaaaaaaa", "type": "core/button", "props": { "icon": "basket", "link": "/order" } },
        { "id": "bbbbbbbbbb", "type": "core/link", "props": { "icon": "basket", "link": "/order", "label": "Order" } },
        { "id": "cccccccccc", "type": "core/button", "props": { "text": "Order", "link": "/order", "label": "x" } },
        { "id": "dddddddddd", "type": "core/picture", "props": { "picture": "018f0000-0000-7000-8000-000000000001" } },
        { "id": "eeeeeeeeee", "type": "core/link", "props": { "text": " ", "link": "/order" } },
    ]);
    let page = new_page(&json!({ "root": root }), &Dice::new(1)).unwrap();
    let reminders: Vec<_> = page.reminders().iter().map(Reminder::to_json).collect();
    let said: Vec<_> = reminders
        .iter()
        .map(|one| (one["element"].as_str().unwrap(), one["lacks"].as_str().unwrap()))
        .collect();
    assert_eq!(
        said,
        [
            ("aaaaaaaaaa", "name"),
            ("dddddddddd", "description"),
            ("eeeeeeeeee", "name")
        ]
    );
    let html = html(&page);
    assert_eq!(html.matches("aria-label=\"Link\"").count(), 2, "{html}");
    assert_eq!(html.matches("aria-label=\"Order\"").count(), 1, "{html}");
}
