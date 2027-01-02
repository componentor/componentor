//! What is behind a section, frames, pictures that go out to the edge, icons as points, numbers that count and slides that turn.

use std::collections::BTreeSet;

use serde_json::{Value as Json, json};

use super::tests::{Dice, PICTURES, pictures};
use super::{Elements, Look, Page, Rendered};
use crate::Id;
use crate::design::Design;

fn page(text: &str) -> Page {
    Page::from_new_text(text, &Elements::built_in(), &Dice::new(1)).unwrap_or_else(|error| panic!("{text}: {error}"))
}

fn shown(text: &str) -> Rendered {
    page(text).render(&Look::plain(&pictures()))
}

fn built(text: &str) -> Rendered {
    let pictures = pictures();
    page(text).render(&Look {
        ids: true,
        ..Look::plain(&pictures)
    })
}

fn refused(text: &str) -> String {
    let page = Page::from_new_text(text, &Elements::built_in(), &Dice::new(1));
    page.expect_err(text).to_string()
}

#[track_caller]
fn has(all: &str, parts: &[&str]) {
    for part in parts {
        assert!(all.contains(part), "{part} in {all}");
    }
}

#[track_caller]
fn has_not(all: &str, parts: &[&str]) {
    for part in parts {
        assert!(!all.contains(part), "{part} in {all}");
    }
}

#[test]
fn a_picture_behind_a_section_fits_every_window_and_the_first_is_not_held_back() {
    let section = |more: &str| {
        format!(
            "<section style=\"backPicture: {}{more}\"><heading level=\"2\">Rye</heading></section>",
            PICTURES[0]
        )
    };
    let one = shown(&section(""));
    has(
        &one.html,
        &[
            "b-on",
            "<div class=\"b-back\" aria-hidden=\"true\"><img class=\"",
            " alt=\"\" fetchpriority=\"high\"",
            "1600w",
        ],
    );
    has(&one.css, &["object-fit:cover;object-position:50% 50%", ".b-back"]);
    assert!(one.script.is_empty());
    // The next one is probably below the window.
    let two = shown(&(section("") + &section("")));
    assert_eq!(two.html.matches("fetchpriority").count(), 1);
    assert_eq!(two.html.matches("loading=\"lazy\"").count(), 1);
    // The place can be exact, and it can be faint.
    let there = shown(&section(
        "; backFit: whole; backPosition: top-right; backX: 12px; backOpacity: 40",
    ));
    has(&there.css, &["object-fit:contain;object-position:12px 0;opacity:.4"]);
}

#[test]
fn a_small_picture_is_a_pattern() {
    let of = shown(&format!(
        "<container style=\"backPicture: {}; backFit: tile; backWidth: 40px; backRepeat: across\"/>",
        PICTURES[2]
    ));
    has(
        &of.css,
        &[&format!(
            "background:url(/media/{}/drawing.svg) 50% 50%/40px auto repeat-x",
            "3".repeat(43)
        )],
    );
    has_not(&of.html, &["<img"]);
}

#[test]
fn another_width_can_have_another_picture_or_none() {
    let of = shown(&format!(
        "<section style=\"backPicture: {}\" style.phone=\"backPicture: {}\"/>",
        PICTURES[0], PICTURES[2]
    ));
    has(
        &of.html,
        &[
            "<picture><source media=\"(width<768px)\" srcset=\"/media/333",
            "</picture>",
        ],
    );
    let none = shown(&format!(
        "<section style=\"backPicture: {}\" style.phone=\"backPicture: none\"/>",
        PICTURES[0]
    ));
    // A browser that doesn't show it doesn't fetch it either.
    has(&none.html, &["loading=\"lazy\""]);
    has(&none.css, &["@media (width<768px){", "display:none"]);
}

#[test]
fn what_is_gone_or_in_the_trash_is_not_behind_anything() {
    for gone in [3, 4] {
        let of = shown(&format!("<section style=\"backPicture: {}\"/>", PICTURES[gone]));
        has_not(&of.html, &["b-back", "b-on", "/media/"]);
    }
    let id: Id = PICTURES[0].parse().unwrap();
    let mut page = page(&format!(
        "<section style=\"backPicture: {id}; overlay: #0008\" style.phone=\"backPicture: {}\"><picture picture=\"{id}\"/></section>",
        PICTURES[2]
    ));
    assert_eq!(page.picture_ids().filter(|one| *one == id).count(), 2);
    page.lose_behind(&BTreeSet::from([id]));
    let left: Vec<_> = page.picture_ids().map(|id| id.to_string()).collect();
    assert_eq!(
        left,
        [PICTURES[0], PICTURES[2]],
        "the element itself, and the other behind it"
    );
    assert!(page.to_text(false).contains("overlay: "));
}

#[test]
fn colors_are_on_top_of_the_picture_and_gradients_under_it() {
    let of = shown(&format!(
        "<section style=\"gradient: linear(120deg, #e66c25, #f47e18); backPicture: {}; overlay: radial(60% 40% at 50% 0%, #a0f/40%, transparent), #0a0118/50%\"/>",
        PICTURES[0]
    ));
    has(
        &of.css,
        &["linear-gradient(120deg,", "radial-gradient(60% 40% at 50% 0%,"],
    );
    let at = |part: &str| of.html.find(part).unwrap();
    assert!(at("<img") < of.html.rfind("<div class=\"s-").unwrap(), "{}", of.html);
}

#[test]
fn a_video_from_elsewhere_waits_for_somebody_who_asks_for_it() {
    let text = "<section style=\"backVideo: https://www.youtube.com/watch?v=dQw4w9WgXcQ; backStart: 5; backEnd: 14\"><heading level=\"2\">Rye</heading></section>";
    let of = shown(text);
    has_not(&of.html, &["<iframe", " src="]);
    has(
        &of.html,
        &[
            "data-src=\"https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ",
            "data-from=\"5\"",
            "data-to=\"14\"",
            "class=\"b-ask\"",
            "Show the video <small>Plays from YouTube<",
        ],
    );
    assert_eq!(of.outside.len(), 1, "{:?}", of.outside);
    has(&of.script, &["b-film"]);
    // Nobody who builds asks another website for anything, and nothing plays there.
    let built = built(text);
    has_not(&built.html, &["b-ask"]);
    assert!(built.script.is_empty());
    assert!(refused("<section style=\"backVideo: https://example.com/a.mp4\"/>").contains("backVideo"));
    // Unless whoever built the page has chosen that.
    has_not(&of.html, &["data-by-itself"]);
    let by_itself = shown(&text.replace("backStart", "backPlays: by-itself; backStart"));
    has(&by_itself.html, &["data-by-itself=\"\"", "class=\"b-ask\""]);
    has_not(&by_itself.html, &["b-alone"]);
    // And there is no button that stops it when that is chosen.
    let alone = shown(&text.replace("backStart", "backPlays: by-itself; backPause: hidden; backStart"));
    has(&alone.html, &["class=\"b-film b-alone\""]);
}

#[test]
fn a_frame_makes_room_for_itself() {
    let of =
        shown("<container style=\"frameWidth: 1px; frameGap: 10px; frameColor: #ff9b7f; marginBlockStart: 40px\"/>");
    has(
        &of.css,
        &[
            "outline:1px solid #ff9b7f;outline-offset:10px",
            "margin-inline-start:calc(1px + 10px)",
            "margin-block-start:40px",
        ],
    );
    has_not(&of.css, &["margin-block-start:calc"]);
}

#[test]
fn a_picture_can_go_out_to_the_edge_or_have_a_width_of_its_own() {
    let of = shown(&format!(
        "<section width=\"wide\"><grid style=\"columns: 2\"><paragraph>Rye</paragraph><picture picture=\"{}\" style=\"reach: half-end\"/></grid></section>",
        PICTURES[0]
    ));
    has(
        &of.html,
        &["r-wide r-tablet r-phone", "sizes=\"(width<768px) 100vw, 50vw\""],
    );
    has(&of.css, &["--reach:50%", ".r-wide"]);
    let logo = shown(&format!(
        "<picture picture=\"{}\" style=\"width: 200px; opacity: 60\"/>",
        PICTURES[2]
    ));
    has(&logo.html, &["p-sized"]);
    has(&logo.css, &["width:200px", "opacity(60%)", ".p-sized .drawing"]);
    let photo = shown(&format!(
        "<picture picture=\"{}\" style=\"width: 200px\"/>",
        PICTURES[0]
    ));
    has(&photo.html, &["sizes=\"min(200px, 100vw)\""]);
    has_not(&photo.html, &["p-sized"]);
}

#[test]
fn a_list_can_have_an_icon_before_each_point() {
    let of = shown(
        "<list style=\"bullet: check; bulletColor: #ff9b7f\"><list-item>Rye</list-item><list-item>Oats</list-item></list>",
    );
    assert_eq!(of.html.matches("<svg").count(), 2, "{}", of.html);
    has(&of.html, &["l-own", "role=\"list\""]);
    has(&of.css, &["--bullet:#ff9b7f", ".l-own"]);
    // One inside has points of its own.
    let inside = shown(
        "<list style=\"bullet: check\"><list-item>Rye<list><list-item>Dark</list-item></list></list-item></list>",
    );
    assert_eq!(inside.html.matches("<svg").count(), 1, "{}", inside.html);
}

#[test]
fn the_number_is_there_for_whoever_has_no_scripts() {
    let of = shown("<counter number=\"3000\" before=\"over \" after=\"+\"/>");
    has(
        &of.html,
        &["over <span class=\"number\" data-count=\"3000\" data-for=\"2\">3,000</span>+"],
    );
    has(&of.script, &["data-count"]);
    let still = shown("<counter number=\"3000\" seconds=\"0\"/>");
    has(&still.html, &[">3,000<"]);
    assert!(still.script.is_empty());
    let built = built("<counter number=\"12.5\"/>");
    has(&built.html, &[">12.5<"]);
    assert!(built.script.is_empty());
    assert!(refused("<counter number=\"many\"/>").contains("number"));
    let from = shown("<counter number=\"900\" from=\"3000\" pace=\"gentle\" separator=\"point\"/>");
    has(
        &from.html,
        &[
            "data-count=\"900\" data-for=\"2\" data-from=\"3000\" data-group=\".\" data-point=\",\" data-pace=\"gentle\">900<",
        ],
    );
    let there = shown("<counter number=\"40\" from=\"40\"/>");
    assert!(there.script.is_empty(), "it's there already");
}

#[test]
fn slides_are_a_row_before_the_script_and_nobody_gets_a_button_that_does_nothing() {
    let slides = "<paragraph>One</paragraph><paragraph>Two</paragraph>";
    let of = shown(&format!("<carousel every=\"5\">{slides}</carousel>"));
    has(
        &of.html,
        &[
            "role=\"group\"",
            "tabindex=\"0\"",
            "data-every=\"5\"",
            "data-speed=\"500\"",
            "class=\"halt\"",
            "class=\"back\"",
            "class=\"dots\"",
        ],
    );
    has(&of.css, &["--shown:3", "--shown:2", "--shown:1", ".c-carousel"]);
    // Without a script they can't be seen, so nobody is offered what won't work.
    has(&of.html, &["<div class=\"turns\">"]);
    has(&of.script, &["is-on"]);
    let bare = shown(&format!(
        "<carousel every=\"5\" pause=\"none\" dots=\"none\" arrows=\"none\">{slides}</carousel>"
    ));
    has_not(&bare.html, &["turns", "<button"]);
    // There's nothing to stop when it doesn't move by itself.
    has_not(
        &shown(&format!("<carousel>{slides}</carousel>")).html,
        &["class=\"halt\""],
    );
}

#[test]
fn a_page_without_these_has_no_byte_of_them() {
    let plain = shown("<section><heading level=\"2\">Rye</heading><list><list-item>Rye</list-item></list></section>");
    has_not(
        &plain.css,
        &[
            "b-back",
            "b-film",
            "r-wide",
            "l-own",
            "p-sized",
            "c-carousel",
            "c-counter",
        ],
    );
    assert!(plain.script.is_empty());
}

#[test]
fn nothing_moves_by_itself_for_whoever_wants_less_motion() {
    for script in ["carousel.js", "counter.js", "film.js"] {
        let path = format!("{}/looks/{script}", env!("CARGO_MANIFEST_DIR"));
        assert!(
            std::fs::read_to_string(path)
                .unwrap()
                .contains("prefers-reduced-motion"),
            "{script}"
        );
    }
}

#[test]
fn a_named_style_has_no_picture_and_no_icon_of_one_site() {
    let style = |base: serde_json::Value| {
        let mut design =
            json!({ "styles": { "night": { "name": "Night", "for": "core/section", "style": { "base": base } } } });
        design.sort_all_objects();
        Design::from_json(&design)
    };
    assert!(style(json!({ "gradient": "linear(120deg, #e66c25, #f47e18)" })).is_ok());
    assert!(style(json!({ "backPicture": PICTURES[0] })).is_err());
    assert!(style(json!({ "bullet": PICTURES[0] })).is_err());
}

#[test]
fn what_people_write_comes_back_as_they_wrote_it() {
    let text = format!(
        "<section style=\"textCase: upper; gradient: linear(120deg, #e66c25 10%, color.accent/50% 80%); backPicture: {}; radiusBottomStart: 80px\">\n  <carousel every=\"4.5\" pause=\"none\" style=\"slideGap: 21px\">\n    <counter number=\"0.5\"/>\n  </carousel>\n</section>\n",
        PICTURES[0]
    );
    let once = page(&text).to_text(false);
    assert_eq!(page(&once).to_text(false), once);
    has(
        &once,
        &[
            "every=\"4.5\"",
            "pause=\"none\"",
            "number=\"0.5\"",
            "color.accent/50% 80%",
            "radiusBottomStart: 80px",
        ],
    );
}

/// Everything on a page that changes with the window does it at the widths of the site.
#[test]
fn a_page_changes_where_the_design_says() {
    let text = format!(
        "<section style=\"backPicture: {id}\" style.phone=\"paddingBlock: space.4\" \
                style.tablet=\"paddingBlock: space.8\"><menu/><grid><picture picture=\"{id}\" \
                style=\"reach: half-end\"/><paragraph>Bread</paragraph></grid></section>",
        id = PICTURES[0]
    );
    let page = page(&text);
    let pictures = pictures();
    let as_in = |json: Json| {
        let design = Design::from_json(&json).unwrap();
        let look = Look {
            styles: design.styles(),
            ..Look::plain(&pictures)
        };
        let shown = page.render(&look);
        format!("{}{}{}", shown.html, shown.css, page.room_above(&look))
    };
    let usual = as_in(json!({}));
    let other = as_in(json!({ "screen": { "tablet": 1025, "phone": 700 } }));
    for (width, now) in [("1024px", "1025px"), ("768px", "700px")] {
        assert!(usual.matches(width).count() > 2, "{width} in {usual}");
        assert!(!other.contains(width), "{width} in {other}");
        assert_eq!(usual.matches(width).count(), other.matches(now).count());
    }
    let same = |text: &str| text.replace("1025px", "1024px").replace("700px", "768px");
    assert_eq!(same(&other), usual, "the classes are the same on every site");
}

#[test]
fn the_parts_of_an_accordion_open_without_a_script() {
    let parts =
        "<accordion-item>One &lt;b><paragraph>First</paragraph></accordion-item><accordion-item>Two</accordion-item>";
    let of = shown(&format!(
        "<accordion open=\"first\" together=\"one\">{parts}</accordion>"
    ));
    let id = of.html.split("name=\"fold-").nth(1).unwrap().split('"').next().unwrap();
    assert_eq!(of.html.matches(&format!(" name=\"fold-{id}\"")).count(), 2);
    assert_eq!(of.html.matches(" open=\"\"").count(), 1);
    has(
        &of.html,
        &[
            "open=\"\"><summary class=\"fold\"><h3 class=\"title\"><span>One &lt;b&gt;</span></h3><svg class=\"icon is-turned\"",
            "</summary><div class=\"in\"><p>First</p></div></details>",
        ],
    );
    assert!(of.script.is_empty());
    let several = shown(&format!(
        "<accordion level=\"4\" open=\"all\" icon=\"plus\" icon-open=\"minus\" icon-at=\"start\">{parts}</accordion>"
    ));
    has(
        &several.html,
        &["<h4 class=\"title\">", "icon is-closed", "icon is-opened", "is-start"],
    );
    has_not(&several.html, &[" name=", "is-turned"]);
    assert_eq!(several.html.matches(" open=\"\"").count(), 2);
    let bare = shown(&format!("<accordion icon-at=\"none\">{parts}</accordion>"));
    has_not(&bare.html, &["<svg", " open="]);
    // One in another opens as it says itself, and the outer one goes on as before.
    let inner = format!(
        "<accordion level=\"2\" open=\"first\"><accordion-item>A<accordion level=\"5\">{parts}</accordion></accordion-item>\
         <accordion-item>B</accordion-item></accordion>"
    );
    let inner = shown(&inner);
    let levels = [
        "<h2 class=\"title\"><span>A",
        "<h5 class=\"title\"><span>Two",
        "<h2 class=\"title\"><span>B",
    ];
    has(&inner.html, &levels);
    assert_eq!(inner.html.matches(" open=\"\"").count(), 1);
    // Where somebody builds, everything can be reached, and nothing closes under them.
    let built = built(&format!("<accordion together=\"one\">{parts}</accordion>"));
    has_not(&built.html, &["<details", "<summary", " name="]);
    assert_eq!(built.html.matches(" open=\"\"").count(), 2);
}

#[test]
fn the_headings_of_an_accordion_count_as_headings() {
    let about = |level: u8| {
        let text = format!(
            "<section><heading level=\"2\">Questions</heading><accordion level=\"{level}\"><accordion-item>One<paragraph>First</paragraph></accordion-item></accordion></section>"
        );
        let all = page(&text).advice(&Design::default());
        all.iter().filter(|one| one.about == "headings").count()
    };
    assert_eq!([about(3), about(5)], [0, 1]);
}

#[test]
fn a_line_can_be_as_high_as_somebody_writes() {
    for (says, css) in [
        ("1.45", "line-height:1.45"),
        ("24px", "line-height:24px"),
        ("1.6em", "line-height:1.6em"),
    ] {
        let page = page(&format!("<paragraph style=\"lineHeight: {says}\">Rye</paragraph>"));
        has(&page.render(&Look::plain(&pictures())).css, &[css]);
        assert!(page.to_text(false).contains(&format!("lineHeight: {says}")));
    }
    for wrong in ["-2px", "12", "tall", "1px;color:red"] {
        refused(&format!("<paragraph style=\"lineHeight: {wrong}\">Rye</paragraph>"));
    }
    let row = shown(&format!(
        "<picture picture=\"{}\" style=\"imageHeight: 2.5rem\"/>",
        PICTURES[0]
    ));
    has(&row.html, &["p-high"]);
    has(&row.css, &["--high:2.5rem", ".p-high"]);
}

/// Where a heading breaks depends on how wide it is, and that's seen.
#[test]
fn a_heading_and_a_text_can_have_a_width_of_their_own() {
    let heading = shown("<heading level=\"2\" style=\"maxWidth: 520px\">Rye</heading>");
    has(&heading.css, &["max-width:520px"]);
    let text = shown("<paragraph style=\"maxWidth: 40ch\">Rye</paragraph>");
    has(&text.css, &["max-width:40ch"]);
}

/// How many bytes each of these adds to a page, before they are packed. Record 0005 has the numbers.
#[test]
fn each_of_these_costs_a_page_little() {
    let picture = PICTURES[0];
    let section = |style: &str| {
        let style = match style {
            "" => String::new(),
            style => format!(" style=\"{style}\""),
        };
        format!("<section{style}><paragraph>Rye</paragraph></section>")
    };
    let list = |style: &str| format!("<list{style}><list-item>Rye</list-item><list-item>Oats</list-item></list>");
    let shows = |style: &str| format!("<picture picture=\"{picture}\" decorative=\"true\"{style}/>");
    let slides = "<paragraph>One</paragraph><paragraph>Two</paragraph><paragraph>Three</paragraph>";
    let same = |inside: &str| format!("<container>{inside}</container>");
    let costs = [
        (
            "a gradient",
            section("gradient: linear(120deg, #e8662a, #f0a35e)"),
            section(""),
            150,
        ),
        (
            "a picture behind",
            section(&format!("backPicture: {picture}")),
            section(""),
            1_300,
        ),
        (
            "a video from elsewhere behind",
            section(&format!(
                "backVideo: https://www.youtube.com/watch?v=dQw4w9WgXcQ; backPicture: {picture}"
            )),
            section(""),
            5_000,
        ),
        ("out to the edge", shows(" style=\"reach: half-end\""), shows(""), 1_500),
        (
            "a frame",
            same("<paragraph>Rye</paragraph>").replacen(
                '>',
                " style=\"frameWidth: 1px; frameGap: 10px; frameColor: #ff9b7f\">",
                1,
            ),
            same("<paragraph>Rye</paragraph>"),
            250,
        ),
        ("icons in a list", list(" style=\"bullet: check\""), list(""), 1_000),
        (
            "a counter",
            "<counter number=\"3000\"/>".into(),
            "<paragraph>3,000</paragraph>".into(),
            1_700,
        ),
        (
            "a carousel",
            format!("<carousel every=\"5\">{slides}</carousel>"),
            same(slides),
            12_000,
        ),
        (
            "an accordion",
            "<accordion><accordion-item>Rye?<paragraph>Yes</paragraph></accordion-item></accordion>".into(),
            "<container><heading level=\"3\">Rye?</heading><paragraph>Yes</paragraph></container>".into(),
            2_500,
        ),
    ];
    for (name, with, without, most) in costs {
        let size = |text: &str| {
            let page = shown(text);
            page.html.len() + page.css.len() + page.script.len()
        };
        let cost = size(&with).saturating_sub(size(&without));
        eprintln!("{name}: {cost}");
        assert!(
            (1..=most).contains(&cost),
            "{name} takes {cost} bytes, and {most} are the most"
        );
    }
}
