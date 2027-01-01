//! What always holds about motion, whatever somebody chooses.

use serde_json::{Value as Json, json};

use super::*;
use crate::design::{Design, MOST_DELAY, MOST_SPEED};
use crate::page::tests::{Dice, PICTURES, pictures};
use crate::page::value::{ENTRY_ID, ENTRY_TYPE};
use crate::page::{Elements, Given, Look, Page, Pictures, Rendered, Value, Values};

fn page(text: &str) -> Page {
    Page::from_new_text(text, &Elements::built_in(), &Dice::new(1)).unwrap_or_else(|error| panic!("{text}: {error}"))
}

fn shown(text: &str) -> Rendered {
    page(text).render(&Look::plain(&Pictures::default()))
}

/// What is in each `@media` and `@supports` of a style sheet, with what is around it.
fn rules(css: &str) -> Vec<(String, String)> {
    let (mut found, mut around, mut start) = (Vec::new(), Vec::new(), 0);
    for (at, letter) in css.char_indices() {
        match letter {
            '{' => {
                around.push(css[start..at].trim().to_owned());
                start = at + 1;
            }
            '}' => {
                if !css[start..at].trim().is_empty() {
                    found.push((around.join(" "), css[start..at].to_owned()));
                }
                around.pop();
                start = at + 1;
            }
            _ => {}
        }
    }
    found
}

#[test]
fn a_page_has_only_what_it_uses() {
    let still = shown("<section><heading level=\"2\">Rye</heading></section>");
    assert!(!still.css.contains("m-") && still.script.is_empty(), "{}", still.css);
    let seen =
        shown("<section motion=\"seen: from-below; speed: speed.slow\"><heading level=\"2\">Rye</heading></section>");
    assert!(seen.html.contains("m-seen") && seen.css.contains("@keyframes m-in") && !seen.css.contains(".m-lift"));
    assert!(
        seen.css
            .contains("--m-speed:var(--speed-slow);--m-delay:var(--delay-none);"),
        "{}",
        seen.css
    );
    assert!(seen.script.contains("IntersectionObserver"));
    // Only what waits to be seen takes a script.
    let hover = shown("<button link=\"/a\" motion=\"hover: both\">Order</button>");
    assert!(hover.html.contains("m-lift m-tint") && hover.css.contains(".m-lift") && hover.script.is_empty());
    let line = shown("<progress/>");
    assert!(line.css.contains("animation-timeline:scroll(root)") && line.script.is_empty());
}

#[test]
fn what_is_in_a_list_comes_one_after_another() {
    assert!(
        shown("<grid motion=\"seen: fade; each: true\"/>")
            .html
            .contains("m-seen m-each")
    );
    assert!(
        shown("<list motion=\"seen: fade; each: true\"/>")
            .html
            .contains("m-seen m-each")
    );
    let entries = shown("<entries empty=\"None yet\" motion=\"seen: fade; each: true\"/>").html;
    assert!(entries.contains("m-seen m-rows"), "{entries}");
    // Without a way to come, there is nothing for each to do.
    assert!(!shown("<grid motion=\"each: true\"/>").html.contains("m-"));
}

/// Nothing gets less than what it asked for: less motion is none, in every rule that moves something, and there's no other
/// choice that could say no.
#[test]
fn nothing_moves_for_whoever_has_asked_for_less() {
    let progress = Elements::built_in().newest("core/progress").unwrap().css.clone();
    for css in CSS.iter().chain([&progress]) {
        for (around, says) in rules(css) {
            let moves = [
                "animation:",
                "animation-timeline:",
                "translate:",
                "scale:",
                "transition:translate",
            ]
            .iter()
            .any(|one| says.starts_with(one) || says.contains(&format!(";{one}")));
            if moves && !around.contains("@keyframes") {
                assert!(
                    around.contains("(prefers-reduced-motion:no-preference)"),
                    "{around}: {says}"
                );
            }
            // What waits is only hidden where it will be shown again.
            if around.ends_with(".m-waits") {
                assert!(around.contains("(prefers-reduced-motion:no-preference)") && around.contains("@media screen"));
            }
        }
    }
    assert!(SCRIPT.starts_with("if (matchMedia(\"(prefers-reduced-motion: no-preference)\").matches) {"));
    let grow = Design::from_json(&json!({ "pages": { "change": "grow" } })).unwrap();
    assert!(between_pages(&grow).starts_with("@media (prefers-reduced-motion:no-preference){@view-transition"));
    assert_eq!(between_pages(&Design::default()), "");
}

#[test]
fn the_page_as_it_is_sent_hides_nothing() {
    for seen in ["fade", "from-below", "from-start", "from-end", "grow"] {
        let of = shown(&format!(
            "<grid motion=\"seen: {seen}; each: true\"><paragraph>Rye</paragraph></grid>"
        ));
        assert!(!of.html.contains("m-waits") && !of.html.contains("m-plays") && !of.html.contains("hidden"));
    }
    // The script looks for what is below the window before it hides anything, and listens before it hides.
    let at = |part: &str| SCRIPT.find(part).unwrap_or_else(|| panic!("{part}"));
    assert!(at("getBoundingClientRect().top >= innerHeight") < at("classList.add(\"m-waits\")"));
    assert!(at("seen.observe(one)") < at("classList.add(\"m-waits\")"));
}

#[test]
fn only_place_size_and_transparency_change() {
    for css in &*CSS {
        for (around, says) in rules(css).iter().filter(|(around, _)| around.contains("@keyframes")) {
            for one in says.split(';').filter_map(|one| one.split_once(':')) {
                assert!(
                    ["opacity", "translate", "scale"].contains(&one.0.trim()),
                    "{around}: {says}"
                );
            }
        }
        for change in css.split("transition:").skip(1) {
            let what = change.split([';', '}']).next().unwrap();
            for one in what.split(',') {
                let name = one.trim().split(' ').next().unwrap();
                assert!(["opacity", "translate", "scale"].contains(&name), "{what}");
            }
        }
    }
}

/// So nothing needs a button that stops it (WCAG 2.2, 2.2.2). The last one in a row waits for seven others, a fifth of the time
/// that each takes.
#[test]
fn nothing_moves_by_itself_for_long() {
    assert!(
        CSS[0].contains("calc(var(--m-delay) + var(--n,0) * var(--m-speed) / 5)")
            || CSS[0].contains("var(--n, 0) * var(--m-speed) / 5")
    );
    assert!(SCRIPT.contains("Math.min(turn, 7)"));
    const { assert!(MOST_DELAY + 7 * MOST_SPEED / 5 + MOST_SPEED < LONGEST) };
    assert!(!CSS.iter().any(|css| css.contains("infinite")));
}

#[test]
fn a_picture_has_a_frame_only_when_it_moves_in_it() {
    let pictures = pictures();
    let html = |motion: &str| {
        let text = format!("<picture picture=\"{}\" decorative {motion}/>", PICTURES[0]);
        page(&text).to_html(&Look::plain(&pictures))
    };
    let slow = html("motion=\"scroll: slow\"");
    assert!(
        slow.contains("m-slow") && slow.contains("<div class=\"m-frame\"><img"),
        "{slow}"
    );
    assert!(!html("").contains("<div"));
}

fn entry(id: &str) -> Values {
    let text = |text: &str| Value::Text(text.to_owned());
    Values(
        [
            (ENTRY_ID.to_owned(), text(id)),
            (ENTRY_TYPE.to_owned(), text("post")),
            (
                "entry.picture".to_owned(),
                Value::Picture(PICTURES[1].parse().unwrap(), "Loaves".into()),
            ),
        ]
        .into(),
    )
}

#[test]
fn a_picture_that_grows_has_one_name_and_only_once() {
    let pictures = pictures();
    let id = "018f0000-0000-7000-8000-0000000000aa";
    let given = Given {
        entry: Some(entry(id)),
        ..Given::default()
    };
    let twice = page("<picture from.picture=\"{entry.picture}\"/><picture from.picture=\"{entry.picture}\"/>");
    let look = Look {
        given: &given,
        grows: true,
        ..Look::plain(&pictures)
    };
    let mut of = twice.render(&look);
    let rule = format!(".v-{id} img{{view-transition-name:v-{id}}}");
    assert_eq!(
        (
            of.html.matches(&format!("v-{id}")).count(),
            of.css.matches(&rule).count()
        ),
        (1, 1),
        "{of:?}"
    );
    // What is above the page is the same picture, and another one isn't.
    assert_eq!(of.grow(id.parse().unwrap()), None);
    let other = "018f0000-0000-7000-8000-0000000000bb";
    assert_eq!(of.grow(other.parse().unwrap()), Some(format!("v-{other}")));
    let look = Look { grows: false, ..look };
    assert!(!twice.render(&look).html.contains("v-0"));
}

#[test]
fn it_is_checked_changed_and_undone_as_a_style() {
    let was = page("<section id=\"aaaaaaaaaa\"/>");
    let edit = |page: &Page, motion: Json| {
        let edit = json!({ "do": "set_style", "block": "aaaaaaaaaa", "style": { "motion": motion } });
        let edit = crate::page::Edit::from_json(edit.as_object().unwrap())
            .unwrap()
            .unwrap();
        page.edited(&[edit], &Dice::new(2)).map(|edited| edited.page)
    };
    let faded = edit(&was, json!({ "seen": "fade", "speed": "speed.slow" })).unwrap();
    assert!(
        faded
            .to_text(false)
            .contains("motion=\"seen: fade; speed: speed.slow\""),
        "{}",
        faded.to_text(false)
    );
    let quick = edit(&faded, json!({ "speed": null })).unwrap();
    assert!(quick.to_text(false).contains("motion=\"seen: fade\""));
    assert_eq!(edit(&faded, Json::Null).unwrap(), was);
    assert_eq!(edit(&quick, json!({ "seen": null })).unwrap(), was);
    for wrong in [
        json!({ "seen": "spin" }),
        json!({ "speed": "3s" }),
        json!({ "speed": "delay.short" }),
        json!({ "hover": "lift" }),
        json!({ "scroll": "fast" }),
        json!("fade"),
    ] {
        assert!(edit(&was, wrong.clone()).is_err(), "{wrong}");
    }
    // What a newer version put there is kept, and shows nothing.
    let newer = json!({ "format": 1, "root": [{ "id": "aaaaaaaaaa", "type": "core/section", "version": 1,
        "style": { "motion": { "seen": "spin", "path": "M0 0" } } }] });
    let newer = Page::from_json(&newer, &Elements::built_in()).unwrap();
    assert!(!newer.to_html(&Look::plain(&Pictures::default())).contains("m-"));
    assert_eq!(newer.to_json()["root"][0]["style"]["motion"]["path"], "M0 0");
}

#[test]
fn a_color_that_makes_a_text_hard_to_read_is_told() {
    let about = |text: &str, design: &Design| -> Vec<String> {
        page(text).advice(design).into_iter().map(|one| one.says).collect()
    };
    let design = Design::default();
    assert_eq!(
        about("<button link=\"/a\" motion=\"hover: tint\">Order</button>", &design),
        [""; 0]
    );
    let text = "<container style=\"color: color.faint\" motion=\"hover: tint; strength: strength.much\"><paragraph>Rye</paragraph></container>";
    let says = about(text, &design);
    assert!(
        says.len() == 1 && says[0].contains("when somebody points at it"),
        "{says:?}"
    );
    assert_eq!(about(&text.replace("tint", "lift"), &design), [""; 0]);
}
