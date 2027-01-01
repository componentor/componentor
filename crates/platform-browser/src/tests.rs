use std::cell::Cell;

use componentor_core::page::{Elements, Page};
use componentor_core::ports::Rng;
use serde_json::{Value as Json, json};

use super::Builder;

/// Numbers that follow each other, so that every new id is another one.
#[derive(Default)]
struct Counting(Cell<u64>);

impl Rng for Counting {
    fn fill_bytes(&self, buffer: &mut [u8]) -> componentor_core::Result<()> {
        for byte in buffer {
            let mixed = self.0.get().wrapping_mul(0x9e37_79b9_7f4a_7c15);
            *byte = mixed.to_be_bytes()[1];
            self.0.set(self.0.get() + 1);
        }
        Ok(())
    }
}

/// Somebody who builds a page.
struct Desk(Builder, Counting);

impl Desk {
    fn new(root: &Json) -> Self {
        let mut desk = Self(Builder::default(), Counting::default());
        desk.ask(json!({ "do": "open", "page": { "format": 1, "root": root } }));
        desk
    }

    fn try_to(&mut self, question: &Json) -> Json {
        self.0
            .act(question, &self.1)
            .unwrap_or_else(|error| super::explained(&error, "en"))
    }

    fn ask(&mut self, question: Json) -> Json {
        let answer = self.try_to(&question);
        assert!(answer.get("error").is_none(), "{question}: {answer}");
        answer
    }

    fn edit(&mut self, edit: Json, key: &str) -> Json {
        self.ask(json!({ "do": "edit", "edits": [edit], "key": key, "about": [edit["block"]] }))
    }

    fn write(&mut self, block: &str, text: &str, key: &str) -> Json {
        self.edit(json!({ "do": "replace_text", "block": block, "text": text }), key)
    }

    /// The page as text, as it is on the screen.
    fn page(&self) -> String {
        self.0.page.to_text(false)
    }

    /// Somebody else has saved `page`.
    fn others(&mut self, text: &str) {
        let edits = self.0.page.edits_from_text(text, &self.1).unwrap();
        let page = self.0.page.edited(&edits, &self.1).unwrap().page;
        self.ask(json!({ "do": "take", "page": page.to_json() }));
    }
}

fn text(id: &str, text: &str) -> Json {
    json!({ "id": id, "type": "core/paragraph", "version": 1, "props": { "text": text } })
}

const A: &str = "aaaaaaaaaa";
const B: &str = "bbbbbbbbbb";

#[test]
fn a_page_is_opened_edited_and_shown() {
    let mut desk = Desk::new(&json!([text(A, "Rye")]));
    let shown = desk.ask(json!({ "do": "show" }));
    assert_eq!(shown["html"], format!("<p data-block=\"{A}\">Rye</p>"));
    assert_eq!(shown["types"], json!({ A: "core/paragraph" }));
    let done = desk.edit(json!({ "do": "duplicate", "block": A, "as": B }), "");
    assert_eq!(
        (&done["inserted"], &done["undo"], &done["redo"]),
        (&json!([B]), &json!(true), &json!(false))
    );
    let shown = desk.ask(json!({ "do": "show" }));
    assert_eq!(shown["order"], json!([A, B]));
    assert_eq!(shown["changed"], json!([[B, format!("<p data-block=\"{B}\">Rye</p>")]]));
    assert_eq!(shown.get("css"), None, "it's the same");
}

#[test]
fn undo_is_by_step_and_leaves_what_others_did() {
    let mut desk = Desk::new(&json!([text(A, ""), text(B, "Below")]));
    for (word, key) in [
        ("R", "1"),
        ("Ry", "1"),
        ("Rye ", "1"),
        ("Rye b", "2"),
        ("Rye bread", "2"),
    ] {
        desk.write(A, word, key);
    }
    desk.others("<paragraph>Rye bread</paragraph><paragraph>Below, by Ola</paragraph>");
    let undone = desk.ask(json!({ "do": "undo" }));
    assert_eq!((&undone["about"], &undone["redo"]), (&json!([A]), &json!(true)));
    assert_eq!(
        desk.page(),
        "<paragraph>Rye </paragraph>\n<paragraph>Below, by Ola</paragraph>\n"
    );
    desk.ask(json!({ "do": "undo" }));
    assert!(desk.page().starts_with("<paragraph/>"));
    let nothing = desk.ask(json!({ "do": "undo" }));
    assert_eq!((&nothing["clashed"], &nothing["undo"]), (&json!(false), &json!(false)));
    desk.ask(json!({ "do": "redo" }));
    desk.ask(json!({ "do": "redo" }));
    assert!(desk.page().contains("Rye bread") && desk.page().contains("by Ola"));
    // Something new, and what was undone is gone.
    desk.ask(json!({ "do": "undo" }));
    assert_eq!(desk.write(A, "Oats", "3")["redo"], false);
    // Somebody else has built on it.
    desk.others("<paragraph>Oats and wheat</paragraph><paragraph>Below</paragraph>");
    assert_eq!(desk.ask(json!({ "do": "undo" }))["clashed"], true);
    assert!(desk.page().contains("Oats and wheat"));
}

#[test]
fn text_and_page_follow_each_other() {
    let mut desk = Desk::new(&json!([text(A, "Rye")]));
    let written = desk.ask(json!({ "do": "text", "is_held": true }));
    assert_eq!(
        written,
        json!({ "text": "<paragraph>Rye</paragraph>\n", "lines": [[A, 1, 1]] })
    );

    let wrong = desk.try_to(&json!({ "do": "write", "text": "<paragraph>Rye</paragraph>\n<sect" }));
    assert_eq!(wrong["line"], 2);
    assert!(!wrong["error"].as_str().unwrap().contains("line 2"), "{wrong}");
    assert_eq!(
        desk.page(),
        "<paragraph>Rye</paragraph>\n",
        "what is half written changes nothing"
    );

    let done =
        desk.ask(json!({ "do": "write", "text": "<divider/>\n\n<paragraph>Rye\nbread</paragraph>", "key": "code" }));
    assert_eq!(done["is_text_old"], false);
    assert_eq!(done["page"]["root"][1]["id"], A, "it's still the same element");
    assert_eq!(done["lines"][1], json!([A, 3, 4]));

    // Dragged on the page meanwhile, and then more is written in the old text.
    assert_eq!(
        desk.edit(json!({ "do": "duplicate", "block": A, "as": B }), "")["is_text_old"],
        true
    );
    let done = desk.ask(json!({ "do": "write", "text": "<divider/>\n<paragraph>Oats</paragraph>" }));
    assert_eq!(done["is_text_old"], true);
    assert_eq!(
        desk.page(),
        "<divider/>\n<paragraph>Oats</paragraph>\n<paragraph>Rye bread</paragraph>\n"
    );
}

#[test]
fn what_two_did_is_both_done() {
    let page = |text: &str| Page::from_new_text(text, &Elements::built_in(), &Counting::default()).unwrap();
    let base = page("<section><heading level=\"2\">Bread</heading></section><paragraph>End</paragraph>");
    let changed = |text: &str| {
        let edits = base.edits_from_text(text, &Counting(Cell::new(5_000))).unwrap();
        base.edited(&edits, &Counting::default()).unwrap().page.to_json()
    };
    let mine = changed("<section><heading level=\"2\">Our bread</heading></section><paragraph>The end</paragraph>");
    let theirs = changed("<section style=\"gap: space.2\"><heading level=\"3\">Bread</heading></section>");
    let mut desk = Desk::new(&json!([]));
    let answer = desk.ask(json!({ "do": "merge", "base": base.to_json(), "mine": mine, "theirs": theirs }));
    let both = Page::from_json(&answer["page"], &Elements::built_in()).unwrap();
    assert_eq!(
        both.to_text(false),
        "<section style=\"gap: space.2\">\n  <heading level=\"3\">Our bread</heading>\n</section>\n"
    );

    let steps = desk.ask(json!({ "do": "steps", "from": base.to_json(), "to": mine }));
    assert_eq!(steps["edits"].as_array().unwrap().len(), 2);
    assert_eq!(steps["page"], mine);
    let first = desk.ask(json!({ "do": "steps", "from": base.to_json(), "to": mine, "most": 1 }));
    assert_eq!(first["edits"].as_array().unwrap().len(), 1);
    assert_ne!(first["page"], mine);
}

#[test]
fn what_can_not_be_done_changes_nothing_and_says_why() {
    let mut desk = Desk::new(&json!([]));
    for (question, says) in [
        (json!({ "do": "dance" }), "nobody knows"),
        (json!({ "do": "open", "page": 1 }), "page"),
        (json!({ "do": "edit", "edits": [1] }), "an edit is an object"),
        (
            json!({ "do": "edit", "edits": [{ "do": "set_title", "title": "x" }] }),
            "isn't an edit of a page",
        ),
        (json!({ "do": "edit", "edits": [{ "do": "remove", "block": A }] }), A),
        (json!({ "do": "read", "text": "<b>" }), "text"),
    ] {
        let error = desk.try_to(&question)["error"].as_str().unwrap_or_default().to_owned();
        assert!(error.contains(says), "{question}: {error}");
    }
    assert_eq!(desk.0.answer(b"{")["error"], "this isn't JSON");
    assert_eq!(desk.page(), "");
}

#[test]
fn every_answer_says_what_lacks_a_name_or_a_description() {
    let button =
        json!({ "id": A, "type": "core/button", "version": 1, "props": { "icon": "heart", "link": "/order" } });
    let mut desk = Desk::new(&json!([button, text(B, "Rye")]));
    let done = desk.write(B, "Rye bread", "");
    assert_eq!(done["reminders"][0]["element"], A);
    assert_eq!(done["reminders"][0]["lacks"], "name");
    let done = desk.write(A, "Order", "");
    assert_eq!(done["reminders"], json!([]));
    assert_eq!(desk.ask(json!({ "do": "undo" }))["reminders"][0]["element"], A);
}

#[test]
fn how_something_would_look_changes_nothing_on_the_page() {
    let mut desk = Desk::new(&json!([text(A, "Rye")]));
    let blocks = json!([{ "type": "core/heading", "props": { "level": 2, "text": "Bread" } }]);
    let shown = desk.ask(json!({ "do": "sample", "blocks": blocks }));
    assert!(shown["html"].as_str().unwrap().contains("Bread</h2>"), "{shown}");
    let shown = desk.ask(json!({ "do": "sample", "text": "<section style=\"paddingBlock: space.8\"/>" }));
    assert_eq!(shown["blocks"][0]["type"], "core/section");
    assert!(shown["css"].as_str().unwrap().contains("padding"), "{shown}");
    let refused = desk.try_to(&json!({ "do": "sample", "text": "<script/>" }));
    assert!(refused["error"].is_string());
    assert_eq!(desk.page(), "<paragraph>Rye</paragraph>\n");
    assert_eq!(desk.ask(json!({ "do": "show" }))["undo"], Json::Null);
}

#[test]
fn every_section_that_is_made_already_can_be_put_on_a_page() {
    let mut desk = Desk::new(&json!([]));
    for language in ["en", "nb"] {
        let all = desk.ask(json!({ "do": "elements", "language": language }));
        for section in all["sections"].as_array().unwrap() {
            let shown = desk.ask(json!({ "do": "sample", "text": section["text"] }));
            let edit = json!({ "do": "insert", "block": shown["blocks"][0], "at": { "end_of": null } });
            desk.ask(json!({ "do": "edit", "edits": [edit] }));
        }
    }
    let page = desk.ask(json!({ "do": "text" }));
    assert!(page["text"].as_str().unwrap().matches("<section").count() >= 16);
}

/// What becomes of `mine` and `theirs`, which both began as `base`, as text, and what is said about it.
fn both(base: &str, mine: &str, theirs: &str) -> (String, usize, usize) {
    let base = Page::from_new_text(base, &Elements::built_in(), &Counting::default()).unwrap();
    let changed = |text: &str, from| {
        let edits = base.edits_from_text(text, &Counting(Cell::new(from))).unwrap();
        base.edited(&edits, &Counting::default()).unwrap().page.to_json()
    };
    let (mine, theirs) = (changed(mine, 5_000), changed(theirs, 9_000));
    // New ids are other ones than those of the pages.
    let mut desk = Desk::new(&json!([]));
    desk.1 = Counting(Cell::new(50_000));
    let answer = desk.ask(json!({ "do": "merge", "base": base.to_json(), "mine": mine, "theirs": theirs }));
    let page = Page::from_json(&answer["page"], &Elements::built_in()).unwrap();
    let count = |name: &str| answer[name].as_array().unwrap().len();
    (
        page.to_text(false).replace("\n", "").replace("  ", ""),
        count("left_out"),
        count("elsewhere"),
    )
}

#[test]
fn what_is_new_stays_when_somebody_takes_away_what_it_was_beside() {
    let p = |words: &str| format!("<paragraph>{words}</paragraph>");
    let in_section = |all: &[&str]| {
        format!(
            "<section>{}</section>",
            all.iter().map(|words| p(words)).collect::<String>()
        )
    };
    // Each new one is after the one before it, and the first is after one that is gone.
    let merged = both(
        &in_section(&["A", "B"]),
        &in_section(&["A", "B", "one", "two"]),
        &in_section(&["A"]),
    );
    assert_eq!(merged, (in_section(&["A", "one", "two"]), 0, 0));
    let merged = both(
        &in_section(&["A", "B"]),
        &in_section(&["one", "A", "B"]),
        &in_section(&["B"]),
    );
    assert_eq!(merged, (in_section(&["one", "B"]), 0, 0));
    let merged = both(&in_section(&["A"]), &in_section(&["A", "one"]), "<section/>");
    assert_eq!(merged, (in_section(&["one"]), 0, 0));
    // The section is gone too, and a text on the page itself would look like none of the others.
    let base = in_section(&["A"]) + &in_section(&["B"]);
    let merged = both(
        &base,
        &(in_section(&["A", "one", "two"]) + &in_section(&["B"])),
        &in_section(&["B"]),
    );
    assert_eq!(merged.0, in_section(&["one", "two"]) + &in_section(&["B"]));
    assert_eq!(merged.1, 0);
    assert!(merged.2 > 0);
    // A point can't be anywhere but in a list.
    let list = |all: &[&str]| {
        format!(
            "<section><list>{}</list></section>",
            all.iter()
                .map(|one| format!("<list-item>{one}</list-item>"))
                .collect::<String>()
        )
    };
    let merged = both(&list(&["A"]), &list(&["A", "one"]), "<section/>");
    assert_eq!(merged, (list(&["one"]), 0, 1));
    // Something inside a box goes to what the box was in.
    let boxed = "<section><container><paragraph>A</paragraph></container></section>";
    let merged = both(
        boxed,
        &boxed.replace("</container>", "<paragraph>one</paragraph></container>"),
        "<section/>",
    );
    assert_eq!(merged, (in_section(&["one"]), 0, 1));
}

/// A page of sections with texts, lists and boxes, after a few things that anybody could do to it. Everything that is new says
/// who made it.
fn change(page: &Page, by: &str, from: u64) -> (Page, Vec<String>) {
    fn all<'a>(blocks: &'a Json, found: &mut Vec<&'a Json>) {
        for block in blocks.as_array().into_iter().flatten() {
            found.push(block);
            all(&block["slots"]["default"], found);
        }
    }
    let dice = Counting(Cell::new(from));
    let roll = |to: usize| {
        let mut byte = [0; 2];
        dice.fill_bytes(&mut byte).unwrap();
        usize::from(u16::from_be_bytes(byte)) % to
    };
    let mut desk = Desk(Builder::default(), Counting(Cell::new(from + 5_000)));
    desk.ask(json!({ "do": "open", "page": page.to_json() }));
    let mut new = Vec::new();
    for turn in 0..1 + roll(6) {
        let json = desk.0.page.to_json();
        let mut found = Vec::new();
        all(&json["root"], &mut found);
        if found.is_empty() {
            break;
        }
        let id = |at: usize| found[at]["id"].clone();
        let (one, other) = (roll(found.len()), roll(found.len()));
        let place = ["after", "before", "end_of"][roll(3)];
        let words = format!("{by} {turn}");
        let edit = match roll(5) {
            0 => json!({ "do": "remove", "block": id(one) }),
            1 | 2 => json!({ "do": "move", "block": id(one), "at": { place: id(other) } }),
            _ => {
                json!({ "do": "insert", "at": { place: id(one) }, "block": { "type": "core/paragraph", "props": { "text": words } } })
            }
        };
        // Much of it can't be done, such as a text in a list.
        desk.try_to(&json!({ "do": "edit", "edits": [edit], "about": [] }));
        new.push(words);
    }
    let page = desk.0.page.clone();
    let text = page.to_text(false);
    new.retain(|words| text.contains(&format!(">{words}<")));
    (page, new)
}

#[test]
fn nothing_that_two_have_made_goes_away_whatever_they_did() {
    let base = "<section><heading level=\"2\">A</heading><paragraph>B</paragraph><list><list-item>C</list-item><list-item>D</list-item></list></section>\
                <section><container><paragraph>E</paragraph></container><grid><paragraph>F</paragraph><container/></grid></section><paragraph>G</paragraph>";
    let base = Page::from_new_text(base, &Elements::built_in(), &Counting::default()).unwrap();
    for turn in 0..400_u64 {
        let (mine, my_new) = change(&base, "mine", 1_000_000 + turn * 100_000);
        let (theirs, their_new) = change(&base, "theirs", 1_050_000 + turn * 100_000);
        let mut desk = Desk::new(&json!([]));
        desk.1 = Counting(Cell::new(900_000_000 + turn * 10_000));
        let answer = desk
            .ask(json!({ "do": "merge", "base": base.to_json(), "mine": mine.to_json(), "theirs": theirs.to_json() }));
        let merged = Page::from_json(&answer["page"], &Elements::built_in())
            .unwrap()
            .to_text(false);
        for words in my_new.iter().chain(&their_new) {
            let times = merged.matches(&format!(">{words}<")).count();
            assert_eq!(
                times,
                1,
                "{words}, turn {turn}\n{}\n---\n{}\n---\n{merged}\n{answer}",
                mine.to_text(false),
                theirs.to_text(false)
            );
        }
    }
}

#[test]
fn what_was_moved_stays_too_and_what_is_gone_is_named() {
    let merged = both(
        "<section><paragraph>A</paragraph></section><section><paragraph>B</paragraph></section>",
        "<section/><section><paragraph>B</paragraph><paragraph>A</paragraph></section>",
        "<section><paragraph>A</paragraph></section>",
    );
    assert!(merged.0.contains("<paragraph>A</paragraph>"), "{merged:?}");
    let merged = both(
        "<paragraph>A</paragraph><paragraph>B</paragraph>",
        "<paragraph>A</paragraph><paragraph>B, by me</paragraph>",
        "<paragraph>A</paragraph>",
    );
    assert_eq!(merged, ("<paragraph>A</paragraph>".into(), 1, 0));
}

#[test]
fn what_somebody_took_away_can_be_put_back_and_that_is_a_step() {
    let mut desk = Desk::new(&json!([text(A, "Rye"), text(B, "Wheat")]));
    let mine = desk.write(B, "Wheat and oats", "")["page"].clone();
    desk.others("<paragraph>Rye</paragraph>");
    let back = desk.ask(json!({ "do": "put_back", "from": mine, "blocks": [B] }));
    assert_eq!(back["left_out"], json!([]));
    assert_eq!(
        desk.page(),
        "<paragraph>Rye</paragraph>\n<paragraph>Wheat and oats</paragraph>\n"
    );
    desk.ask(json!({ "do": "undo" }));
    assert_eq!(desk.page(), "<paragraph>Rye</paragraph>\n");
}

#[test]
fn what_others_did_is_never_undone_by_a_text_that_does_not_show_it() {
    let mut desk = Desk::new(&json!([text(A, "Rye")]));
    desk.ask(json!({ "do": "text", "is_held": true }));
    desk.others("<paragraph>Rye</paragraph><paragraph>By Ola</paragraph>");
    let done = desk.ask(json!({ "do": "write", "text": "<paragraph>Rye bread</paragraph>" }));
    assert_eq!(
        (&done["is_text_old"], &done["held"]),
        (&json!(true), &json!("<paragraph>Rye bread</paragraph>\n"))
    );
    // Somebody asks for the page as text in the middle of it, such as to copy a part.
    desk.ask(json!({ "do": "text" }));
    desk.ask(json!({ "do": "write", "text": "<paragraph>Rye breads</paragraph>" }));
    assert_eq!(
        desk.page(),
        "<paragraph>Rye breads</paragraph>\n<paragraph>By Ola</paragraph>\n"
    );
}

fn button(id: &str, style: &Json) -> Json {
    json!({ "id": id, "type": "core/button", "version": 1, "props": { "text": "Go" }, "style": style })
}

#[test]
fn the_design_can_be_tried_before_anybody_else_sees_it() {
    let mut desk = Desk::new(&json!([button("b000000001", &json!({ "named": "big" }))]));
    let was = desk.ask(json!({ "do": "show" }))["css"].clone();
    let now = json!({ "color": { "brand": { "light": "#112233", "dark": "#ddeeff" } } });
    let big = json!({ "name": "Big", "for": "core/button", "style": { "base": { "background": "color.brand" } } });
    let tried = desk.ask(json!({ "do": "design", "now": now, "changes": { "styles": { "big": big } } }));
    assert!(
        tried["css"]
            .as_str()
            .unwrap()
            .contains("--color-brand:light-dark(#112233,#ddeeff)")
    );
    assert_eq!(tried["styles"]["big"]["name"], "Big");
    let shown = desk.ask(json!({ "do": "show", "all": true }));
    assert!(shown["css"].as_str().unwrap().contains("var(--color-brand)"), "{shown}");
    // And back again, as nothing had been.
    desk.ask(json!({ "do": "design", "now": now }));
    assert_eq!(desk.ask(json!({ "do": "show", "all": true }))["css"], was);
    let wrong = desk.try_to(&json!({ "do": "design", "now": now, "changes": { "color": { "brand": "red" } } }));
    assert!(wrong["error"].is_string());
}

#[test]
fn a_look_is_worn_as_far_as_it_fits_and_a_name_stays() {
    let own = json!({ "called": "Order", "base": { "radius": "radius.s", "grow": 1 }, "phone": { "hidden": true } });
    let mut desk = Desk::new(&json!([button("b000000001", &own), text("p000000002", "Words")]));
    let like = r#"<button called="Other" style="radius: radius.full; color: color.soft" style.phone="fontSize: size.l; hidden: true">Buy</button>"#;
    desk.ask(json!({ "do": "wear", "blocks": ["b000000001", "p000000002"], "text": like, "about": [] }));
    // A text takes no corners.
    assert_eq!(
        desk.page(),
        concat!(
            r#"<button called="Order" style="color: color.soft; radius: radius.full" style.phone="fontSize: size.l; hidden: true">Go</button>"#,
            "\n",
            r#"<paragraph style="color: color.soft" style.phone="fontSize: size.l">Words</paragraph>"#,
            "\n"
        )
    );
    desk.ask(json!({ "do": "undo" }));
    assert!(
        desk.page()
            .starts_with("<button called=\"Order\" style=\"grow: 1; radius: radius.s\""),
        "{}",
        desk.page()
    );
}

#[test]
fn what_comes_from_another_site_leaves_its_design_there() {
    let mut desk = Desk::new(&json!([text("p000000001", "One")]));
    let foreign = r#"<section style="background: color.brand; gap: space.2"><button named="big" style="color: color.brand">Go</button></section>"#;
    let read = desk.ask(json!({ "do": "read", "text": foreign }));
    assert_eq!(read["blocks"][0]["style"], json!({ "base": { "gap": "space.2" } }));
    assert!(
        read["blocks"][0]["slots"]["default"][0].get("style").is_none(),
        "{read}"
    );
    // In the code it's said, with the line, because the site would refuse the page.
    let wrong = desk.try_to(&json!({ "do": "write", "text": format!("<paragraph>One</paragraph>\n{foreign}") }));
    assert!(wrong["error"].as_str().unwrap().contains("`color.brand`"), "{wrong}");
    assert_eq!(wrong["line"], 2);
    let design = json!({ "color": { "brand": { "light": "#112233", "dark": "#ddeeff" } }, "styles": { "big": {
        "name": "Big", "for": "core/button",
    } } });
    desk.ask(json!({ "do": "design", "now": design }));
    desk.ask(json!({ "do": "write", "text": foreign }));
    assert!(desk.page().contains("named=\"big\""));
}

#[test]
fn what_is_done_again_never_asks_for_something_that_the_design_has_lost() {
    let mut desk = Desk::new(&json!([button("b000000001", &json!({}))]));
    let design = json!({ "styles": { "big": { "name": "Big", "for": "core/button" } } });
    desk.ask(json!({ "do": "design", "now": design }));
    desk.edit(
        json!({ "do": "set_style", "block": "b000000001", "style": { "named": "big", "called": "Way in" } }),
        "a",
    );
    desk.ask(json!({ "do": "undo" }));
    desk.ask(json!({ "do": "design", "now": {} }));
    desk.ask(json!({ "do": "redo" }));
    assert_eq!(desk.page(), "<button called=\"Way in\">Go</button>\n");
}

#[test]
fn mistakes_are_said_in_the_language_of_whoever_writes() {
    let mut builder = Builder::default();
    let open = json!({ "do": "open", "page": { "format": 1, "root": [] }, "language": "en", "speaks": "nb" });
    builder.answer(open.to_string().as_bytes());
    let wrong = builder.answer(
        json!({ "do": "write", "text": "<section>\n  <button>Go\n</section>" })
            .to_string()
            .as_bytes(),
    );
    assert_eq!(
        wrong,
        json!({ "error": "`<button>` mangler slutt før `</section>`", "language": "nb", "line": 2 })
    );
}

/// CSS is seen at once, and a mistake in it has a line and a character.
#[test]
fn css_is_shown_and_its_mistakes_have_a_place() {
    let mut desk = Desk::new(&json!([text(A, "Rye")]));
    let css = |css: &str| json!({ "do": "set_style", "block": A, "style": { "css": css } });
    desk.edit(css("color: rgb(1, 2, 3)"), "");
    let shown = desk.ask(json!({ "do": "show" }));
    assert!(shown["css"].as_str().unwrap().contains("rgb(1,2,3)"), "{shown}");
    let was = desk.page();
    let wrong = desk.try_to(&json!({ "do": "edit", "edits": [css("top: 1px;\n& + p { top: 0 }")] }));
    assert_eq!((&wrong["line"], &wrong["character"]), (&json!(2), &json!(3)), "{wrong}");
    assert_eq!(desk.page(), was, "nothing has changed");
}

/// Somebody writes the id of a picture that nobody here has heard of. The site says what it is when it has the page.
#[test]
fn a_picture_that_is_written_is_asked_for_until_the_site_says_what_it_is() {
    let mut desk = Desk::new(&json!([text(A, "Rye")]));
    let id = "0197f000-0000-7000-8000-000000000001";
    let css = format!("background: url(\"picture:{id}\")");
    let edit = json!({ "do": "set_style", "block": A, "style": { "css": css } });
    assert_eq!(desk.edit(edit, "")["unseen"], json!([id]));
    let picture = json!({ "id": id, "state": "there", "width": 600, "height": 400, "copies": [] });
    let now = desk.ask(json!({ "do": "give", "pictures": [picture] }));
    assert_eq!(now["unseen"], json!([]), "{now}");
}

/// The site refuses CSS from somebody who may not write it, so it never gets into what they send.
#[test]
fn who_may_not_write_css_keeps_what_is_there_and_brings_none() {
    let there = json!({ "id": A, "type": "core/paragraph", "version": 1, "props": { "text": "Rye" }, "style": { "css": "top: 1px" } });
    let page = json!({ "format": 1, "root": [there, text(B, "Oat")] });
    for no_css in [true, false] {
        let mut desk = Desk(Builder::default(), Counting::default());
        desk.ask(json!({ "do": "open", "page": page, "no_css": no_css }));
        let old = "<paragraph css=\"top: 1px\">Hi</paragraph>";
        let new = "<css>p { top: 0 }</css><paragraph css=\"top: 2px\" class=\"card\">Hi</paragraph>";
        // What the page has already can be copied.
        let read = desk.ask(json!({ "do": "read", "text": old }));
        assert_eq!(
            (&read["without_css"], &read["blocks"][0]["style"]["css"]),
            (&json!(false), &json!("top: 1px"))
        );
        let read = desk.ask(json!({ "do": "read", "text": new }));
        let blocks = read["blocks"].as_array().unwrap();
        assert_eq!(
            (&read["without_css"], blocks.len()),
            (&json!(no_css), if no_css { 1 } else { 2 })
        );
        let last = &blocks.last().unwrap()["style"];
        assert_eq!((last["css"].is_null(), &last["class"]), (no_css, &json!("card")));
        let worn =
            desk.ask(json!({ "do": "wear", "blocks": [B], "text": "<paragraph css=\"top: 2px\">Hi</paragraph>" }));
        assert_eq!(worn.get("error"), None);
        assert!(
            !desk.page().contains("top: 2px"),
            "CSS is of one element, and not of a look"
        );
        let held = desk.ask(json!({ "do": "text", "is_held": true }))["text"]
            .as_str()
            .unwrap()
            .to_owned();
        let wrote = desk.try_to(&json!({ "do": "write", "text": held.replace("top: 1px", "top: 3px") }));
        let says = no_css.then_some("only administrators can write CSS here");
        assert_eq!(wrote["error"].as_str(), says, "{wrote}");
        assert_eq!(desk.page().contains("top: 1px"), no_css);
    }
}

/// The design with CSS and a font: what the frame needs to show them, and what it lacks for that.
#[test]
fn the_css_of_the_site_can_be_tried() {
    let mut desk = Desk::new(&json!([text(A, "Rye")]));
    let id = "0197f000-0000-7000-8000-000000000001";
    let css = format!(".a {{ background: url(\"picture:{id}\"); top: 1px }}");
    let tried = desk.ask(json!({ "do": "design", "now": {}, "changes": { "css": css } }));
    assert!(tried["own"].as_str().unwrap().contains("top:"), "{tried}");
    assert_eq!((&tried["lacks"], &tried["faces"]), (&json!([id]), &json!("")));
    assert_eq!(tried["changed"]["css"], css);
    let wrong = desk.try_to(&json!({ "do": "design", "now": {}, "changes": { "css": "a {}\n@import 'a.css';" } }));
    assert_eq!((&wrong["line"], &wrong["character"]), (&json!(2), &json!(1)), "{wrong}");
}

#[path = "review_2.rs"]
mod review_2;

/// Whoever builds can speak another language than their page. The names are for them, and the texts for the page.
#[test]
fn what_is_new_begins_in_the_language_of_the_page() {
    let element = json!({
        "type": "shop/hello", "version": 1, "group": "text", "icon": "M4 4h16", "holds": "anything",
        "settings": [{ "name": "title", "type": "text" }],
        "example": {
            "props": { "title": { "en": "Welcome", "nb": "Velkommen" } },
            "slots": { "default": [{ "type": "core/paragraph", "props": { "text": { "en": "Come in", "nb": "Kom inn" } } }] },
        },
    });
    let texts = |name: &str| format!("name = {name}\ndescription = x\nsetting-title = {name}\n");
    let pack = json!({
        "element": element.to_string(), "template": "<div>{{ title }}{{ inside }}</div>", "style": "",
        "languages": [texts("Hello"), texts("Hei")], "from": { "name": ["Shop", "Butikk"], "is_off": false },
    });
    for (speaks, page, [label, title, inside, bread]) in [
        ("en", "nb", ["Hello", "Velkommen", "Kom inn", "Brødene våre"]),
        ("nb", "en", ["Hei", "Welcome", "Come in", "Our bread"]),
        ("en", "de", ["Hello", "Welcome", "Come in", "Our bread"]),
    ] {
        let mut desk = Desk(Builder::default(), Counting::default());
        desk.ask(json!({ "do": "open", "page": { "format": 1, "root": [] }, "packs": [pack], "language": page }));
        let all = desk.ask(json!({ "do": "elements", "language": speaks }));
        let of = |ty: &str| {
            all["elements"]
                .as_array()
                .unwrap()
                .iter()
                .find(|one| one["type"] == ty)
                .unwrap()
        };
        let hello = of("shop/hello");
        assert_eq!(
            (&hello["label"], &hello["example"]["props"]["title"]),
            (&json!(label), &json!(title))
        );
        let text = format!("<shop:hello title=\"{title}\">\n  <paragraph>{inside}</paragraph>\n</shop:hello>");
        assert_eq!(hello["as_text"], json!(text));
        assert_eq!(of("core/heading")["example"]["props"]["text"], bread);
        assert_eq!(of("core/heading")["as_text"], Json::Null);
        // The sections that are made already do the same.
        let ours = componentor_core::page::ready_sections(speaks, speaks);
        let theirs = componentor_core::page::ready_sections(page, page);
        assert_eq!(all["sections"][0]["label"], ours[0]["label"]);
        assert_eq!(all["sections"][0]["text"], theirs[0]["text"]);
    }
}

#[test]
fn elements_of_plugins_show_an_example_until_the_site_gives_them_something() {
    let texts = |name: &str| format!("name = {name}\ndescription = x\nsetting-most = Most\n");
    let element = json!({
        "type": "shop/newest", "version": 1, "group": "text", "icon": "M4 4h16", "given": { "title": "text", "shot": "picture" },
        "settings": [{ "name": "most", "type": "number", "min": 1, "max": 9 }],
        "example": { "given": { "title": "An example" } },
    });
    let pack = json!({
        "element": element.to_string(), "template": "<p>{% if given.shot %}{{ given.shot }}{% end %}{{ given.title }}</p>", "style": "",
        "languages": [texts("Newest"), texts("Nyeste")], "from": { "name": ["Shop", "Butikk"], "is_off": false },
    });
    let root = json!([{ "id": "aaaaaaaaaa", "type": "shop/newest", "version": 1, "props": { "most": 3 } }]);
    let mut desk = Desk(Builder::default(), Counting::default());
    desk.ask(json!({ "do": "open", "page": { "format": 1, "root": root }, "packs": [pack] }));
    let all = desk.ask(json!({ "do": "elements", "language": "nb" }));
    let ours = all["elements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|one| one["type"] == "shop/newest");
    assert_eq!(
        (&ours.unwrap()["label"], &ours.unwrap()["from"]),
        (&json!("Nyeste"), &json!("Butikk"))
    );

    let shown = desk.ask(json!({ "do": "show" }));
    assert!(shown["html"].as_str().unwrap().contains("An example"), "{shown}");
    let wanted = &shown["wanted"][0];
    assert_eq!(wanted["asks"]["props"], json!({ "most": 3 }));
    let key = wanted["key"].as_str().unwrap().to_owned();
    let id = "01010101-0101-0101-0101-010101010101";
    let copy = json!({ "address": format!("/media/{}/320.webp", "1".repeat(43)), "kind": "still", "width": 320, "height": 160, "bytes": 10 });
    let picture = json!({ "id": id, "state": "there", "width": 320, "height": 160, "copies": [copy] });
    desk.ask(json!({ "do": "give_from_plugins", "pictures": [picture], "given": { key: { "title": "Rye <b>", "shot": id } } }));
    let shown = desk.ask(json!({ "do": "show" }));
    assert!(
        shown["html"]
            .as_str()
            .unwrap()
            .contains("alt=\"\" decoding=\"async\">Rye &lt;b&gt;"),
        "{shown}"
    );
    assert_eq!(shown["wanted"], json!([]));

    // With other settings it shows what it had, and asks again. When there's nothing, it doesn't ask for ever.
    let shown =
        desk.ask(json!({ "do": "edit", "edits": [{ "do": "set", "block": "aaaaaaaaaa", "settings": { "most": 4 } }] }));
    assert_eq!(shown["undo"], true);
    let shown = desk.ask(json!({ "do": "show" }));
    assert!(shown.to_string().contains("Rye &lt;b&gt;"), "{shown}");
    let key = shown["wanted"][0]["key"].as_str().unwrap().to_owned();
    desk.ask(json!({ "do": "give_from_plugins", "given": { key: null } }));
    assert_eq!(desk.ask(json!({ "do": "show" }))["wanted"], json!([]));
    // One that the site has no more is kept as it is.
    let mut other = Desk::new(&root);
    assert!(other.ask(json!({ "do": "show" }))["wanted"] == json!([]));
    assert!(other.page().contains("shop:newest"), "{}", other.page());
}
