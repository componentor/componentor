//! What holds for pages that are built from elements: the elements themselves, their styles, and what several people do.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value as Json, json};

use super::tests::{
    Dice, assert_safe, html, new_page, paragraphs, pictures, random_changes, random_edit, random_page, stored,
};
use super::{BlockId, Edit, Elements, Folder, Icons, Look, Pack, Page, Rendered, What};
use crate::Id;
use crate::content::OwnIcon;
use crate::design::Design;
use crate::icons::{Drawing, Part};

fn rendered(page: &Page) -> Rendered {
    page.render(&Look::plain(&pictures()))
}

fn id(text: &str) -> BlockId {
    text.parse().unwrap()
}

/// One element, called `aaaaaaaaaa`, on a page.
fn page_with(ty: &str, props: Json, style: Json) -> Page {
    let element = json!({ "id": "aaaaaaaaaa", "type": ty, "props": props, "style": style });
    new_page(&json!({ "root": [element] }), &Dice::new(1)).unwrap()
}

fn edited(page: &Page, edits: &[Json]) -> Page {
    let edits: Vec<Edit> = edits
        .iter()
        .map(|edit| Edit::from_json(edit.as_object().unwrap()).unwrap().unwrap())
        .collect();
    page.edited(&edits, &Dice::new(9)).unwrap().page
}

fn why_not(page: &Page, edit: &Json) -> String {
    match Edit::from_json(edit.as_object().unwrap()) {
        Err(error) => error.to_string(),
        Ok(edit) => page.edited(&[edit.unwrap()], &Dice::new(9)).unwrap_err().to_string(),
    }
}

/// Checks CSS the hard way: only the rules that the core makes, with what it can write in them. Nothing in it can ask
/// for an address, reach another element or end where it shouldn't.
pub(super) fn assert_safe_css(css: &str) {
    let mut depth = 0;
    for letter in css.chars() {
        depth += i32::from(letter == '{') - i32::from(letter == '}');
        assert!(depth >= 0, "{css}");
    }
    assert_eq!(depth, 0, "{css}");
    // What somebody wrote themselves can say more, and has tests of its own.
    let css = css.split("@layer custom.").next().unwrap_or_default();
    let Some((_, page)) = css.split_once("@layer page{") else {
        return;
    };
    // The only address there is: that of one of the site's own pictures behind something.
    let mut parts = page.split("url(");
    let mut page = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (address, rest) = part.split_once(')').unwrap_or_else(|| panic!("{css}"));
        let is_ours = |one: char| one.is_ascii_alphanumeric() || "/._-".contains(one);
        assert!(
            address.starts_with("/media/") && address.chars().all(is_ours),
            "{address}"
        );
        page.push_str(rest);
    }
    let page = page.replace("object-position", "");
    for bad in [
        "url",
        "@import",
        "expression",
        "attr(",
        ";content:",
        "{content:",
        "position",
        "/*",
        "\\",
        "<",
        "javascript",
        "http",
    ] {
        assert!(!page.replace("(width<", "").contains(bad), "{bad} in {css}");
    }
    for rule in page.split('}').filter(|rule| !rule.is_empty()) {
        let rule = rule.rsplit_once("){.").map_or(rule, |(media, rule)| {
            assert!(
                media == "@media (width<1024px" || media == "@media (width<768px",
                "{media}"
            );
            rule
        });
        let (class, says) = rule
            .trim_start_matches('.')
            .split_once('{')
            .unwrap_or_else(|| panic!("{rule} in {css}"));
        assert!(class.starts_with("s-") && class.len() == 10, "{class}");
        for declaration in says.split(';') {
            let (property, value) = declaration.split_once(':').unwrap_or_else(|| panic!("{says}"));
            assert!(
                property.bytes().all(|byte| byte.is_ascii_lowercase() || byte == b'-'),
                "{property}"
            );
            let is_plain = |byte: u8| byte.is_ascii_alphanumeric() || b"-+#%.,()/* ".contains(&byte);
            assert!(!value.is_empty() && value.bytes().all(is_plain), "{value} in {css}");
        }
    }
}

#[test]
fn our_own_elements_are_right_and_their_examples_can_be_put_on_a_page() {
    let set = Elements::built_in();
    for language in ["en", "nb"] {
        let catalog = set.catalog("en", language);
        let elements = catalog["elements"].as_array().unwrap();
        assert_eq!(elements.len(), 29);
        for element in elements {
            let mut example = element["example"].clone();
            example["type"] = element["type"].clone();
            if let Some(holder) = element["only_in"][0].as_str() {
                example = json!({ "type": holder, "slots": { "default": [example] } });
            }
            let page = new_page(&json!({ "root": [example] }), &Dice::new(1));
            let page = page.unwrap_or_else(|error| panic!("{}: {error}", element["type"]));
            let rendered = rendered(&page);
            assert_safe(&rendered.html);
            assert_safe_css(&rendered.css);
            assert_eq!(set.schemas().len(), elements.len());
        }
    }
}

#[test]
fn elements_are_small_clean_html() {
    let dice = Dice::new(1);
    let section = json!({ "root": [{ "type": "core/section", "slots": { "default": [
        { "type": "core/heading", "props": { "level": 2, "text": "Our bread" } },
        { "type": "core/button", "props": { "text": "Order <now>", "link": "/order?a&b", "look": "second", "icon": "bread" } },
        { "type": "core/divider" },
        { "type": "core/icon", "props": { "icon": "clock" } },
        { "type": "core/icon", "props": { "icon": "clock", "description": "Opening hours" } },
    ] } }] });
    let page = new_page(&section, &dice).unwrap();
    let Rendered { html, css, outside, .. } = rendered(&page);
    let start = "<section class=\"c-section s-";
    assert!(html.starts_with(start), "{html}");
    for part in [
        "<h2>Our bread</h2>",
        "<a class=\"c-button is-second\" href=\"/order?a&amp;b\"><svg class=\"icon\" viewBox=\"0 0 24 24\" aria-hidden=\"true\">",
        "<span>Order &lt;now&gt;</span></a>",
        "<hr class=\"c-divider\">",
        "<span class=\"c-icon\" aria-hidden=\"true\"><svg",
        "<span class=\"c-icon\" role=\"img\" aria-label=\"Opening hours\"><svg",
    ] {
        assert!(html.contains(part), "{part} isn't in {html}");
    }
    assert!(
        css.starts_with("@layer elements{") && css.contains(".c-button{"),
        "{css}"
    );
    assert!(
        !css.contains("c-grid"),
        "a page has no CSS for elements that it doesn't use"
    );
    assert!(outside.is_empty());
    assert!(css.contains("padding-block-start:var(--space-20)"), "{css}");
    assert!(css.contains("@media (width<768px){."), "{css}");
}

/// Pages from before the builder look as they did: no classes, and no CSS of their own.
#[test]
fn a_page_that_is_only_text_is_as_it_was() {
    let page = new_page(
        &json!({ "root": [
            { "type": "core/heading", "props": { "level": 2, "text": "Bread" } },
            { "type": "core/list", "props": { "ordered": true }, "slots": { "default": [
                { "type": "core/list-item", "props": { "text": "Rye" } },
            ] } },
            { "type": "core/quote", "slots": { "default": [{ "type": "core/paragraph", "props": { "text": "Good" } }] } },
        ] }),
        &Dice::new(1),
    )
    .unwrap();
    let Rendered { html, css, outside, .. } = rendered(&page);
    assert_eq!(
        html,
        "<h2>Bread</h2><ol><li>Rye</li></ol><blockquote><p>Good</p></blockquote>"
    );
    assert_eq!((css.as_str(), outside.len(), page.is_built()), ("", 0, false));
}

#[test]
fn a_video_asks_nobody_until_somebody_wants_it() {
    let page = page_with(
        "core/video",
        json!({ "video": "https://youtu.be/dQw4w9WgXcQ?si=x" }),
        json!({}),
    );
    let nothing = super::Pictures::default();
    let look = Look {
        language: "nb",
        ..Look::plain(&nothing)
    };
    let of = page.render(&look);
    assert!(
        of.html.starts_with("<div class=\"c-video\"><p aria-hidden=\"true\">"),
        "{}",
        of.html
    );
    for part in [
        "<span>Vis videoen</span><small>Spilles av fra YouTube</small>",
        "srcdoc=\"&lt;body marginwidth=&quot;0&quot; marginheight=&quot;0&quot;&gt;&lt;a href=&quot;https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?autoplay=1&quot; aria-label=&quot;YouTube&quot;",
        "sandbox=\"allow-scripts allow-same-origin allow-popups\"",
        "allowfullscreen=\"\"",
    ] {
        assert!(of.html.contains(part), "{part} isn't in {}", of.html);
    }
    assert!(!of.html.contains(" src="), "{}", of.html);
    assert_eq!(
        of.outside,
        ["https://player.vimeo.com", "https://www.youtube-nocookie.com"]
    );
    let refused = why_not(
        &Page::default(),
        &json!({
            "do": "insert", "at": { "end_of": null },
            "block": { "type": "core/video", "props": { "video": "https://evil.example/embed" } },
        }),
    );
    assert!(
        refused.contains("the address of a video at YouTube or Vimeo"),
        "{refused}"
    );
}

#[test]
fn a_style_is_stored_one_way_and_written_from_its_parts() {
    let page = page_with(
        "core/container",
        json!({}),
        json!({ "base": { "paddingBlock": "space.8", "background": "#0B7", "direction": "row", "minHeight": "0px" },
                "phone": { "direction": "column", "hidden": true }, "tablet": {} }),
    );
    assert_eq!(
        page.to_json()["root"][0]["style"],
        json!({ "base": { "paddingBlockStart": "space.8", "paddingBlockEnd": "space.8", "background": "#00bb77",
                          "direction": "row", "minHeight": "0" },
                "phone": { "direction": "column", "hidden": true } })
    );
    let css = rendered(&page).css;
    for part in [
        "background-color:#00bb77;padding-block-start:var(--space-8);padding-block-end:var(--space-8);",
        "gap:var(--space-4)}",
        "@media (width<768px){.",
        "{flex-direction:column;display:none}",
    ] {
        assert!(css.contains(part), "{part} isn't in {css}");
    }
    // The same number is stored the same way, however it was written.
    let line =
        |height: Json| page_with("core/paragraph", json!({}), json!({ "base": { "lineHeight": height } })).to_json();
    assert_eq!(line(json!(2.0)).to_string(), line(json!(2)).to_string());
}

/// Whoever writes a style, and whatever they put in it, no more than a color or a length gets out.
#[test]
fn a_style_can_not_leave_its_place() {
    let page = page_with("core/container", json!({}), json!({}));
    let values = [
        "red;}body{display:none}",
        "url(https://evil.example/?x)",
        "var(--color-page)",
        "calc(1px + 1px)",
        "#fff;background:url(//evil.example)",
        "expression(alert(1))",
        "color.accent)",
        "space.8;position:fixed",
        "</style><script>alert(1)</script>",
        "1px/**/",
        "\\75rl(x)",
        "#fff\u{0}",
        "inherit",
        "12px !important",
    ];
    let set = Elements::built_in();
    for definition in [
        "core/container",
        "core/grid",
        "core/heading",
        "core/button",
        "core/picture",
        "core/spacer",
    ] {
        for property in &set.newest(definition).unwrap().properties {
            for value in values
                .iter()
                .map(|value| json!(value))
                .chain([json!(1e9), json!([]), json!({}), json!(false)])
            {
                let style = json!({ "base": { property.name: value } });
                let block = json!({ "type": definition, "style": style, "props": {
                    "level": 1, "picture": super::tests::PICTURES[0] } });
                let mut block = block;
                if definition != "core/heading" {
                    block["props"].as_object_mut().unwrap().remove("level");
                }
                if definition != "core/picture" {
                    block["props"].as_object_mut().unwrap().remove("picture");
                }
                let edit = json!({ "do": "insert", "block": block, "at": { "end_of": null } });
                let message = why_not(&page, &edit);
                assert!(message.contains(property.name), "{message}");
                // Somebody who got it into the database gets no further.
                let mut json = page_with(definition, block["props"].clone(), json!({})).to_json();
                json["root"][0]["style"] = style;
                let css = rendered(&stored(&json).unwrap()).css;
                assert_safe_css(&css);
                assert!(!css.contains("evil") && !css.contains("alert"), "{css}");
            }
        }
    }
    let position = json!({ "do": "set_style", "block": "aaaaaaaaaa", "style": { "base": { "position": "fixed" } } });
    assert!(why_not(&page, &position).contains("has no `position`. It has `"));
    let wide = json!({ "do": "set_style", "block": "aaaaaaaaaa", "style": { "print": {} } });
    assert!(why_not(&page, &wide).contains("a `style` has no `print`"));
}

#[test]
fn a_newer_versions_style_is_kept_and_not_shown() {
    let mut json = page_with(
        "core/paragraph",
        json!({ "text": "Hi" }),
        json!({ "base": { "color": "color.soft" } }),
    )
    .to_json();
    json["root"][0]["style"]["base"]["glow"] = json!({ "a": 1 });
    json["root"][0]["style"]["watch"] = json!("small");
    let page = stored(&json).unwrap();
    assert_eq!(page.to_json(), json);
    let css = rendered(&page).css;
    assert!(
        css.contains("{color:var(--color-soft)}") && !css.contains("glow"),
        "{css}"
    );
    // It can be taken away, and the rest stays.
    let without = edited(
        &page,
        &[json!({ "do": "set_style", "block": "aaaaaaaaaa", "style": { "base": { "color": null } } })],
    );
    assert_eq!(
        without.to_json()["root"][0]["style"],
        json!({ "base": { "glow": { "a": 1 } }, "watch": "small" })
    );
}

#[test]
fn what_someone_chose_for_wide_windows_counts_on_narrow_ones_too() {
    // The room in a section is smaller on phones, until someone chooses it.
    let section = page_with(
        "core/section",
        json!({}),
        json!({ "base": { "paddingBlockStart": "0" } }),
    );
    let css = rendered(&section).css;
    assert!(
        css.contains("@media (width<768px){.") && !css.contains("{padding-block-start:var(--space-12)"),
        "{css}"
    );
    // Columns are under each other on phones, until someone says something else about phones.
    let grid = page_with("core/grid", json!({}), json!({ "base": { "columns": 3 } }));
    let css = rendered(&grid).css;
    assert!(
        css.contains("repeat(3,minmax(0,1fr))") && css.contains("repeat(1,minmax(0,1fr))"),
        "{css}"
    );
}

#[test]
fn the_same_look_is_written_once() {
    let one =
        json!({ "type": "core/paragraph", "props": { "text": "a" }, "style": { "base": { "color": "color.soft" } } });
    let page = new_page(&json!({ "root": vec![one; 100] }), &Dice::new(1)).unwrap();
    let of = rendered(&page);
    assert_eq!(of.css.matches("color:").count(), 1, "{}", of.css);
    assert!(of.css.len() < 80, "{}", of.css);
    // The class comes from what it says, so it's the same on every page.
    let class = of.html[10..20].to_owned();
    assert!(
        rendered(&page_with(
            "core/heading",
            json!({ "level": 2 }),
            json!({ "base": { "color": "color.soft" } })
        ))
        .html
        .contains(&class)
    );
}

#[test]
fn copying_wrapping_and_styling() {
    let dice = Dice::new(3);
    let page = new_page(&paragraphs(3, "a"), &dice).unwrap();
    let ids: Vec<String> = page.root().iter().map(|one| one.id().to_string()).collect();
    let wrapped = edited(
        &page,
        &[json!({ "do": "wrap", "blocks": [ids[1], ids[0]], "in": { "id": "wrapperwra", "type": "core/section" } })],
    );
    assert_eq!(wrapped.root().len(), 2);
    let inside: Vec<String> = wrapped.root()[0].children().map(|one| one.id().to_string()).collect();
    assert_eq!(inside, ids[..2], "in the order they stood in");

    let copy = json!({ "do": "duplicate", "block": "wrapperwra", "as": "copycopyco" });
    let copied = edited(&wrapped, std::slice::from_ref(&copy));
    assert_eq!(
        copied,
        edited(&wrapped, std::slice::from_ref(&copy)),
        "the ids inside follow from the first"
    );
    assert_eq!(copied.root()[1].id(), id("copycopyco"));
    assert_eq!(
        html(&Page {
            root: vec![copied.root()[1].clone()],
            ..Page::default()
        }),
        html(&Page {
            root: vec![copied.root()[0].clone()],
            ..Page::default()
        })
    );
    let all: BTreeSet<BlockId> = copied.elements().map(super::Element::id).collect();
    assert_eq!(all.len(), 7, "no id is used twice");

    for (edit, says) in [
        (
            json!({ "do": "duplicate", "block": "wrapperwra", "as": ids[2] }),
            "there is an element",
        ),
        (
            json!({ "do": "duplicate", "block": "wrapperwra", "as": "X" }),
            "ten lowercase",
        ),
        (
            json!({ "do": "wrap", "blocks": [ids[0], ids[2]], "in": { "type": "core/section" } }),
            "stand in the same place",
        ),
        (
            json!({ "do": "wrap", "blocks": [ids[0]], "in": { "type": "core/list" } }),
            "holds only `core/list-item`",
        ),
        (
            json!({ "do": "wrap", "blocks": [], "in": { "type": "core/list" } }),
            "needs `blocks`",
        ),
        (json!({ "do": "wrap", "blocks": [ids[0]] }), "needs `in`"),
        (
            json!({ "do": "wrap", "blocks": [ids[0]], "in": { "type": "core/section", "slots": {} } }),
            "can't have anything inside",
        ),
        (json!({ "do": "set_style", "block": ids[0] }), "needs `style`"),
        (
            json!({ "do": "set_style", "block": ids[0], "style": { "base": { "columns": 2 } } }),
            "has no `columns`",
        ),
    ] {
        let message = why_not(&wrapped, &edit);
        assert!(message.contains(says), "{message:?} should say {says:?}");
    }
    let marks = json!([{ "type": "bold", "from": 0, "to": 1 }]);
    let button = page_with(
        "core/button",
        json!({ "text": "Order\nnow", "link": "/order" }),
        json!({}),
    );
    assert_eq!(button.root()[0].text().unwrap().as_str(), "Order now");
    let bold = json!({ "do": "replace_text", "block": "aaaaaaaaaa", "text": "Go", "marks": marks });
    assert!(why_not(&button, &bold).contains("has no marks"));
    let attack = json!({ "do": "set", "block": "aaaaaaaaaa", "settings": { "link": "javascript:alert(1)" } });
    assert!(why_not(&button, &attack).contains("a link can't go to"));
}

/// One of two people hears of the other's edits later. Whichever comes first at the server, everyone who has done all of
/// them in the server's order has the same page, and what they said about different things is all there.
#[test]
fn two_people_end_with_the_same_page() {
    let (mut both, mut refused) = (0, 0);
    for seed in 0..1_500 {
        let dice = Dice::new(seed);
        let start = random_page(&dice);
        // Each looks at the page as it was.
        let hers = random_edit(&dice, &start);
        let his = random_edit(&dice, &start);
        let send = |edits: [&Edit; 2]| {
            let mut page = start.clone();
            let mut done = Vec::new();
            for edit in edits {
                // A program gives new elements their ids itself, or the server says them in its answer.
                match page.edited(std::slice::from_ref(edit), &Dice::new(seed)) {
                    Ok(after) => {
                        done.push(after.touched);
                        page = after.page;
                    }
                    Err(_) => refused += 1,
                }
            }
            (page, done)
        };
        let mut send = send;
        let (server, done) = send([&hers, &his]);
        // Another copy gets the same in the same order, one from the network and one from the database.
        let copy = send([&hers, &his]).0;
        assert_eq!(copy, server, "seed {seed}");
        assert_eq!(copy.to_json().to_string(), server.to_json().to_string(), "seed {seed}");
        assert_eq!(stored(&server.to_json()).unwrap(), server, "seed {seed}");
        // Texts, settings and styles that are about different things are the same in both orders.
        let is_simple = |edit: &Edit| {
            matches!(
                edit,
                Edit::ReplaceText { .. } | Edit::Set { .. } | Edit::SetStyle { .. }
            )
        };
        if let [one, other] = &done[..]
            && is_simple(&hers)
            && is_simple(&his)
            && one.is_disjoint(other)
        {
            both += 1;
            assert_eq!(send([&his, &hers]).0, server, "seed {seed}");
        }
    }
    assert!(both > 30 && refused > 100, "both happened: {both} and {refused}");
}

/// Two people change the look of the same element. Each has a change of their own that can be taken back alone.
#[test]
fn each_part_of_a_style_is_a_change_of_its_own() {
    let page = page_with(
        "core/grid",
        json!({}),
        json!({ "base": { "columns": 3, "gap": "space.4" } }),
    );
    let hers = edited(
        &page,
        &[json!({ "do": "set_style", "block": "aaaaaaaaaa", "style": { "base": { "columns": 4 } } })],
    );
    let both = edited(
        &hers,
        &[json!({ "do": "set_style", "block": "aaaaaaaaaa",
        "style": { "base": { "gap": null }, "phone": { "columns": 2 } } })],
    );
    let names: Vec<_> = page.differences(&both).iter().map(|one| one.what.name()).collect();
    assert_eq!(names, ["style:base.columns", "style:base.gap", "style:phone.columns"]);
    let without_hers = both.revert(&page, &hers).unwrap().unwrap();
    assert_eq!(
        without_hers.to_json()["root"][0]["style"],
        json!({ "base": { "columns": 3 }, "phone": { "columns": 2 } })
    );
    // Somebody has changed the same since.
    let later = edited(
        &both,
        &[json!({ "do": "set_style", "block": "aaaaaaaaaa", "style": { "base": { "columns": 5 } } })],
    );
    let clash = later.revert(&page, &hers).unwrap().unwrap_err();
    assert_eq!(clash, [(id("aaaaaaaaaa"), What::Style("base.columns".into()))]);
}

#[test]
fn a_page_says_which_tokens_the_site_must_have() {
    let page = page_with(
        "core/section",
        json!({}),
        json!({ "base": { "background": "color.brand" }, "phone": { "background": "color.surface" } }),
    );
    assert_eq!(page.own_tokens(), ["color.brand"].into());
    assert!(!Design::default().has("color.brand"));
}

#[test]
fn the_first_heading_is_one_that_everyone_sees() {
    let heading = |text: &str, style: Json| json!({ "type": "core/heading", "props": { "level": 2, "text": text }, "style": style });
    let first = |root: Json| {
        let page = Page::from_new_json(&json!({ "root": root }), &Elements::built_in(), &Dice::new(1));
        page.unwrap().first_heading()
    };
    let plain = |text: &str| heading(text, json!({}));
    let within = |inside: Json| json!({ "type": "core/section", "slots": { "default": inside } });
    assert_eq!(first(json!([])), None);
    assert_eq!(
        first(json!([plain("  "), plain(" Fresh \n bread ")])).unwrap(),
        "Fresh bread"
    );
    assert_eq!(
        first(json!([within(json!([plain("Inside")])), plain("After")])).unwrap(),
        "Inside"
    );
    let hidden = heading("Hidden", json!({ "phone": { "hidden": true } }));
    assert_eq!(first(json!([hidden, plain("Seen")])).unwrap(), "Seen");
    // It would show the title, and that is what is missing.
    let filled = heading("Made up", json!({ "from": { "text": "{entry.title}" } }));
    assert_eq!(first(json!([filled, plain("Written")])).unwrap(), "Written");
}

#[test]
fn a_built_page_can_have_a_title_of_its_own() {
    let title = |style: Json| {
        new_page(
            &json!({ "root": [{ "type": "core/section", "style": style, "slots": { "default": [
            { "type": "core/heading", "props": { "level": 1, "text": "Bread" } },
        ] } }] }),
            &Dice::new(1),
        )
        .unwrap()
    };
    assert!(title(json!({})).has_title() && title(json!({})).is_built());
    assert!(
        !title(json!({ "phone": { "hidden": true } })).has_title(),
        "on phones there would be none"
    );
    assert!(!new_page(&paragraphs(1, "a"), &Dice::new(1)).unwrap().has_title());
}

/// An element that a plugin could bring.
fn slider(version: u32, tag: &str, more: &Json) -> Folder {
    let mut element = json!({
        "type": "acme/card", "version": version, "group": "text", "icon": "M4 4h16", "holds": "anything",
        "settings": [{ "name": "title", "type": "text" }],
    });
    element
        .as_object_mut()
        .unwrap()
        .extend(more.as_object().unwrap().clone());
    let words = "name = Card\ndescription = A card\nsetting-title = Title\n";
    let class = if version == 1 {
        "acme--card".to_owned()
    } else {
        format!("acme--card-v{version}")
    };
    Folder {
        element: element.to_string(),
        template: format!("<{tag}>{{{{ title }}}}{{{{ inside }}}}</{tag}>"),
        style: format!(".{class} {{ gap: {version}px; }}"),
        languages: [words.into(), words.into()],
        from: None,
    }
}

const CARD: &str = r#"{"format":1,"root":[{"id":"aaaaaaaaaa","type":"acme/card","version":1,"props":{"title":"Rye"},
    "slots":{"default":[{"id":"bbbbbbbbbb","type":"core/paragraph","version":1,"props":{"text":"Dark"}}]}}]}"#;

/// Record 0001, decision 86: a page that has begun with one set of elements ends with it, whatever happens to the site.
#[test]
fn a_page_keeps_the_elements_it_was_read_with() {
    let json: Json = serde_json::from_str(CARD).unwrap();
    let old = Elements::built_in().with(&[slider(1, "div", &json!({}))]).unwrap();
    let page = Page::from_json(&json, &old).unwrap();
    let new = Elements::built_in().with(&[slider(1, "section", &json!({}))]).unwrap();
    drop(old);
    assert_eq!(html(&page), "<div class=\"acme--card\">Rye<p>Dark</p></div>");
    let edit = json!({ "do": "set", "block": "aaaaaaaaaa", "settings": { "title": "Oats" } });
    assert_eq!(
        html(&edited(&page, &[edit])),
        "<div class=\"acme--card\">Oats<p>Dark</p></div>"
    );
    let next = Page::from_json(&json, &new).unwrap();
    assert_eq!(html(&next), "<section class=\"acme--card\">Rye<p>Dark</p></section>");
}

#[test]
fn an_element_whose_plugin_is_gone_is_kept_and_comes_back() {
    let json: Json = serde_json::from_str(CARD).unwrap();
    let with = Elements::built_in().with(&[slider(1, "div", &json!({}))]).unwrap();
    let without = with.without("acme");
    let page = Page::from_json(&json, &without).unwrap();
    assert_eq!(
        html(&page),
        "<p>Dark</p>",
        "visitors see what is inside, and nothing broken"
    );
    let missing: Vec<_> = page
        .outline()
        .iter()
        .map(|one| one.to_json()["missing"].clone())
        .collect();
    assert_eq!(missing, [json!(true), Json::Null], "whoever edits it is told");
    // Others go on with the rest of the page.
    let changed = edited(
        &page,
        &[json!({ "do": "replace_text", "block": "bbbbbbbbbb", "text": "Light" })],
    );
    let back = Page::from_json(&changed.to_json(), &with).unwrap();
    assert_eq!(html(&back), "<div class=\"acme--card\">Rye<p>Light</p></div>");
    assert_eq!(rendered(&back).css, "@layer elements{.acme--card{gap:1px}}");
}

/// An element that is on a page can say what came later, and has the version before for as long as it doesn't.
#[test]
fn an_element_gets_the_version_that_has_what_it_says() {
    let json: Json = serde_json::from_str(CARD).unwrap();
    let old = Elements::built_in().with(&[slider(1, "div", &json!({}))]).unwrap();
    let more = |since: u32| {
        let settings = json!([{ "name": "title", "type": "text" }, { "name": "note", "type": "text", "since": since }]);
        let mut next = slider(2, "div", &json!({ "settings": settings }));
        next.style = ".acme--card { gap: 1px; }".into();
        next.languages
            .iter_mut()
            .for_each(|words| words.push_str("setting-note = Note\n"));
        next
    };
    let new = Elements::built_in().with(&[more(2)]).unwrap();
    let version = |page: &Page| page.root()[0].to_json()["version"].clone();
    let set = |page: &Page, settings: Json| {
        edited(
            page,
            &[json!({ "do": "set", "block": "aaaaaaaaaa", "settings": settings })],
        )
    };
    let page = Page::from_json(&json, &new).unwrap();
    assert_eq!(html(&page), "<div class=\"acme--card\">Rye<p>Dark</p></div>");
    let titled = set(&page, json!({ "title": "Oats" }));
    assert_eq!(version(&titled), 1);
    // So going back loses nothing.
    let back = Page::from_json(&titled.to_json(), &old).unwrap();
    assert_eq!(html(&back), "<div class=\"acme--card\">Oats<p>Dark</p></div>");
    let noted = set(&page, json!({ "note": "Warm" }));
    assert_eq!(version(&noted), 2);
    assert!(!noted.to_text(false).contains("version"), "{}", noted.to_text(false));
    let back = Page::from_json(&noted.to_json(), &old).unwrap();
    assert_eq!(
        back.to_json(),
        noted.to_json(),
        "one that an older program doesn't know is kept"
    );
    assert_eq!(version(&set(&noted, json!({ "note": "" }))), 1);
    // A new one is no different, and whoever says another version gets the right one.
    let insert = |more: Json| {
        let mut block = json!({ "type": "acme/card" });
        block.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let page = edited(
            &page,
            &[json!({ "do": "insert", "block": block, "at": { "end_of": null } })],
        );
        page.root()[1].to_json()["version"].clone()
    };
    assert_eq!(insert(json!({})), 1);
    assert_eq!(insert(json!({ "version": 2 })), 1);
    assert_eq!(insert(json!({ "props": { "note": "Warm" } })), 2);
    assert!(
        new.with(&[slider(1, "div", &json!({}))]).is_err(),
        "there's one already"
    );
    for since in [1, 3] {
        assert!(Elements::built_in().with(&[more(since)]).is_err(), "{since}");
    }
}

#[test]
fn an_element_goes_on_in_its_own_version_after_an_update_and_after_going_back() {
    let json: Json = serde_json::from_str(CARD).unwrap();
    let old = Elements::built_in().with(&[slider(1, "div", &json!({}))]).unwrap();
    let more = json!({ "settings": [{ "name": "heading", "type": "text" }], "only_read": true });
    let mut next = slider(2, "section", &more);
    next.template = next.template.replace("title", "heading");
    next.languages = ["name = Card\ndescription = A card\nsetting-heading = Heading\n"; 2].map(str::to_owned);
    let new = old.with(&[next.clone()]).unwrap();
    // After the update it's the same, and stays the same when somebody edits it.
    let page = Page::from_json(&json, &new).unwrap();
    assert_eq!(html(&page), "<div class=\"acme--card\">Rye<p>Dark</p></div>");
    let page = edited(
        &page,
        &[json!({ "do": "set", "block": "aaaaaaaaaa", "settings": { "title": "Oats" } })],
    );
    // After going back too.
    let back = Page::from_json(&page.to_json(), &old).unwrap();
    assert_eq!(html(&back), "<div class=\"acme--card\">Oats<p>Dark</p></div>");
    // The first release with a new version reads it, and doesn't make any, so that the one before can read every page.
    let insert = json!({ "do": "insert", "block": { "type": "acme/card" }, "at": { "end_of": null } });
    assert_eq!(
        edited(&page, std::slice::from_ref(&insert)).root()[1].to_json()["version"],
        1
    );
    next.element = next
        .element
        .replace(",\"only_read\":true", "")
        .replace("\"only_read\":true,", "");
    let later = old.with(&[next.clone()]).unwrap();
    let page = Page::from_json(&page.to_json(), &later).unwrap();
    let page = edited(&page, &[insert]);
    assert_eq!(page.root()[1].to_json()["version"], 2);
    let css = rendered(&page).css;
    assert!(
        css.contains(".acme--card{") && css.contains(".acme--card-v2{"),
        "each has its own look: {css}"
    );
    assert!(later.with(&[next]).is_err(), "there's one already");
}

#[test]
fn a_folder_that_is_not_right_makes_no_new_set() {
    let set = Elements::built_in();
    let right = || slider(1, "div", &json!({}));
    assert!(set.with(&[right()]).is_ok());
    let mut folders = BTreeMap::new();
    let mut wrong = |why: &'static str, change: &dyn Fn(&mut Folder)| {
        let mut folder = right();
        change(&mut folder);
        folders.insert(why, folder);
    };
    wrong("an element.json", &|folder| folder.element = "{".into());
    wrong("its template", &|folder| folder.template = "<script></script>".into());
    wrong("the texts in nb", &|folder| folder.languages[1] = "name".into());
    wrong("`setting-title` is missing", &|folder| {
        folder.languages[0] = "name = a\ndescription = b\n".into()
    });
    wrong("nobody knows `script`", &|folder| {
        folder.element = folder.element.replace("\"holds\"", "\"script\"")
    });
    wrong("isn't the path of a drawing", &|folder| {
        folder.element = folder.element.replace("M4 4h16", "<script>");
    });
    wrong("no group of styles", &|folder| {
        folder.element = folder
            .element
            .replace("\"holds\":", "\"styles\":[\"magic\"],\"holds\":")
    });
    for (why, folder) in folders {
        let error = set.with(&[folder]).unwrap_err().to_string();
        assert!(error.contains(why), "{error:?} should say {why:?}");
    }
}

/// A list that a plugin gives, and a form that goes to one of its addresses (record 0018, Decisions 38 and 41).
fn shop() -> Elements {
    shop_that(false)
}

fn shop_that(is_off: bool) -> Elements {
    let words = "name = A\ndescription = B\nsend = Send\n";
    let folder = |ty: &str, more: Json, template: &str| {
        let mut element = json!({ "type": ty, "version": 1, "group": "text", "icon": "M4 4h16" });
        element
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        Folder {
            element: element.to_string(),
            template: template.into(),
            style: String::new(),
            languages: [words.into(), words.into()],
            from: Some(Pack {
                name: ["Shop".into(), "Butikk".into()],
                is_off,
            }),
        }
    };
    let list = folder(
        "shop/list",
        json!({
            "given": { "total": "text", "items": { "name": "text", "to": "link", "is_new": "true_false", "shot": "picture" } },
            "holds": "anything",
            "example": { "given": { "total": 1, "items": [{ "name": { "en": "Rye", "nb": "Rug" }, "to": "/rye" }] } },
        }),
        "<ul>{% each given.items %}<li>{% if item.shot %}{{ item.shot }}{% end %}<a href=\"{{ item.to }}\">{{ item.name }}</a>{% if item.is_new %} *{% end %}</li>{% end %}\
         {{ given.total }}{{ inside }}</ul>",
    );
    let form = folder(
        "shop/form",
        json!({ "holds": "anything" }),
        "<form to=\"order\">{{ inside }}<button type=\"submit\">{{ t.send }}</button></form>",
    );
    let field = folder(
        "shop/field",
        json!({}),
        "<label><input type=\"text\" name=\"{{ element.id }}\"><input type=\"radio\" name=\"{{ parent.id }}\"></label>",
    );
    let folders = [list, form, field];
    // The core in the browser gets them like this.
    let same = folders.iter().map(|one| Folder::from_json(&one.to_json()));
    assert_eq!(same.collect::<Option<Vec<_>>>().unwrap(), folders);
    Elements::built_in().with(&folders).unwrap()
}

/// What is on a page stays, and nobody is offered a new one. A form that nobody would answer isn't shown.
#[test]
fn a_plugin_that_is_off_leaves_what_there_is() {
    let set = shop_that(true);
    let paragraph =
        |id: &str| json!([{ "id": id, "type": "core/paragraph", "version": 1, "props": { "text": "Bread" } }]);
    let json = json!({ "format": 1, "root": [
        { "id": "aaaaaaaaaa", "type": "shop/list", "version": 1, "props": {}, "slots": { "default": paragraph("bbbbbbbbbb") } },
        { "id": "cccccccccc", "type": "shop/form", "version": 1, "props": {}, "slots": { "default": paragraph("dddddddddd") } },
    ] });
    let page = Page::from_json(&json, &set).unwrap();
    assert_eq!(page.to_json(), json);
    let mut given = super::FromPlugins::default();
    let gives = json!({ "total": 2, "items": [] });
    let nothing = super::Pictures::default();
    let wanted = page.render(&Look::plain(&nothing)).wanted;
    given.put(wanted[0].key.clone(), set.check_given("shop/list", 1, &gives).unwrap());
    let look = Look {
        from_plugins: &given,
        sends_from: Some("entry"),
        ..Look::plain(&nothing)
    };
    assert_eq!(page.to_html(&look), "<ul>2<p>Bread</p></ul><p>Bread</p>");
    let catalog = set.catalog("en", "en");
    let is_off = |ty: &str| {
        let all = catalog["elements"].as_array().unwrap();
        all.iter().find(|one| one["type"] == ty).unwrap()["is_off"] == true
    };
    assert!(is_off("shop/list") && !is_off("core/section"));
    assert!(!set.schemas().iter().any(|one| one.to_string().contains("shop/list")));
    let forms: Vec<_> = set.forms_in("shop").collect();
    assert_eq!(forms, [("shop/form", vec!["order"])]);
}

/// A plugin only says which picture it is. One that is in the trash, or that nobody has, isn't there.
#[test]
fn a_picture_that_a_plugin_gives_is_one_of_the_site() {
    let set = shop();
    let json = json!({ "format": 1, "root": [{ "id": "aaaaaaaaaa", "type": "shop/list", "version": 1, "props": {}, "slots": {} }] });
    let page = Page::from_json(&json, &set).unwrap();
    let [nothing, all] = [super::Pictures::default(), super::tests::pictures()];
    let wanted = page.render(&Look::plain(&nothing)).wanted;
    let show = |id: &str| {
        let gives = json!({ "items": [{ "name": "Rye", "to": "/rye", "shot": id }] });
        let gives = set.check_given("shop/list", 1, &gives).unwrap();
        let ids = set.pictures_given("shop/list", 1, &gives);
        assert_eq!(ids.len(), usize::from(!id.is_empty()));
        let mut given = super::FromPlugins::default();
        given.put(wanted[0].key.clone(), gives);
        given.pictures = all.clone();
        page.to_html(&Look {
            from_plugins: &given,
            ..Look::plain(&nothing)
        })
    };
    let without = "<ul><li><a href=\"/rye\">Rye</a></li></ul>";
    let shown = show(super::tests::PICTURES[0]);
    assert!(shown.starts_with("<ul><li><img src=\"/"), "{shown}");
    assert!(
        shown.contains(" sizes=\"12rem\"") && shown.contains(" alt=\"\""),
        "{shown}"
    );
    assert!(shown.ends_with("<a href=\"/rye\">Rye</a></li></ul>"), "{shown}");
    for id in ["", "01234567-89ab-7def-8123-456789abcdef"] {
        assert_eq!(show(id), without, "{id}");
    }
    let hidden = |id: &&&str| all.get(id.parse().unwrap()).is_none_or(|one| one.trashed_at.is_some());
    let hidden: Vec<_> = super::tests::PICTURES.iter().filter(hidden).collect();
    assert!(!hidden.is_empty());
    for id in hidden {
        assert_eq!(show(id), without, "{id}");
    }
}

#[test]
fn what_a_plugin_gives_is_shown_as_text() {
    let set = shop();
    let json = json!({ "format": 1, "root": [{ "id": "aaaaaaaaaa", "type": "shop/list", "version": 1, "props": {}, "slots": {
        "default": [{ "id": "bbbbbbbbbb", "type": "core/paragraph", "version": 1, "props": { "text": "Bread" } }],
    } }] });
    let page = Page::from_json(&json, &set).unwrap();
    let nothing = super::Pictures::default();
    let show = |from_plugins: &super::FromPlugins| {
        page.to_html(&Look {
            from_plugins,
            ..Look::plain(&nothing)
        })
    };
    let mut given = super::FromPlugins::default();
    // Until it's given something, there's only what is inside it. Whoever builds sees the example.
    assert_eq!(show(&given), "<p>Bread</p>");
    given.or_examples = true;
    assert_eq!(show(&given), "<ul><li><a href=\"/rye\">Rye</a></li>1<p>Bread</p></ul>");
    let norwegian = Look {
        from_plugins: &given,
        language: "nb",
        ..Look::plain(&nothing)
    };
    assert!(page.to_html(&norwegian).contains(">Rug</a>"));
    let wanted = page.render(&Look::plain(&nothing)).wanted;
    assert_eq!((wanted.len(), wanted[0].ty.as_str()), (1, "shop/list"));
    let gives = json!({ "total": 2, "items": [{ "name": "<b>Rye", "to": "/rye?a&b", "is_new": true }, {}] });
    given.put(wanted[0].key.clone(), set.check_given("shop/list", 1, &gives).unwrap());
    assert_eq!(
        show(&given),
        "<ul><li><a href=\"/rye?a&amp;b\">&lt;b&gt;Rye</a> *</li><li><a></a></li>2<p>Bread</p></ul>"
    );
    for wrong in [
        json!([]),
        json!({ "other": 1 }),
        json!({ "total": [] }),
        json!({ "total": "a".repeat(2_001) }),
        json!({ "items": [{ "to": "javascript:alert(1)" }] }),
        json!({ "items": [{ "name": {} }] }),
        json!({ "items": [{ "shot": "/a.png" }] }),
        json!({ "items": [{ "shot": 1 }] }),
        json!({ "items": vec![json!({}); 201] }),
    ] {
        assert!(set.check_given("shop/list", 1, &wrong).is_err(), "{wrong}");
    }
    let catalog = set.catalog("nb", "en");
    assert!(
        catalog["groups"]
            .as_array()
            .unwrap()
            .contains(&json!({ "name": "shop", "label": "Butikk" }))
    );
}

#[test]
fn a_form_goes_to_its_own_plugin_and_there_is_none_in_it() {
    let form = |id: &str, inside: Json| json!({ "id": id, "type": "shop/form", "version": 1, "props": {}, "slots": { "default": inside } });
    let field = json!({ "id": "cccccccccc", "type": "shop/field", "version": 1, "props": {} });
    let json = json!({ "format": 1, "root": [form("aaaaaaaaaa", json!([field, form("bbbbbbbbbb", json!([]))]))] });
    let page = Page::from_json(&json, &shop()).unwrap();
    let nothing = super::Pictures::default();
    let of = page.render(&Look {
        sends_from: Some("page"),
        ..Look::plain(&nothing)
    });
    assert_eq!(
        of.html,
        "<form method=\"post\" action=\"/p/shop/order\"><input type=\"hidden\" name=\"_from\" value=\"page/aaaaaaaaaa\">\
         <label><input type=\"text\" name=\"cccccccccc\"><input type=\"radio\" name=\"aaaaaaaaaa\"></label>\
         <div><button type=\"submit\">Send</button></div><button type=\"submit\">Send</button></form>"
    );
    assert!(of.has_forms);
    // Where somebody only looks at it, it sends nothing.
    let of = page.render(&Look::plain(&nothing));
    assert!(of.html.starts_with("<form><label>") && !of.has_forms, "{}", of.html);
}

/// In a list, a plugin's element is shown once for each entry, with the values of that one in its settings.
#[test]
fn a_plugins_element_in_a_list_is_asked_for_with_each_entry() {
    use super::{About, FromPlugins, Given, Listed, Value, Values};
    let folder = |name: &str, about: Json, template: &str| {
        let words = "name = One\ndescription = One\nsetting-title = Title".to_owned();
        let mut json = json!({ "type": format!("shop/{name}"), "version": 1, "group": "text", "icon": "M0 0",
            "settings": [{ "name": "title", "type": "text", "max": 100 }] });
        json.as_object_mut().unwrap().extend(about.as_object().unwrap().clone());
        Folder {
            element: json.to_string(),
            template: template.into(),
            style: String::new(),
            languages: [words.clone(), words],
            from: None,
        }
    };
    let price = json!({ "given": { "price": "text" }, "example": { "given": { "price": "1" } } });
    let set = Elements::built_in();
    let set = set.with(&[
        folder("price", price, "<p>{{ title }}: {{ given.price }}</p>"),
        folder(
            "buy",
            json!({ "example": {} }),
            "<form to=\"buy\"><button type=\"submit\">{{ title }}</button></form>",
        ),
    ]);
    let set = set.unwrap();
    let title = json!({ "from": { "title": "{entry.title}" } });
    let one = |id: &str, ty: &str| json!({ "id": id, "type": ty, "version": 1, "props": {}, "style": title });
    let list = json!({ "id": "aaaaaaaaaa", "type": "core/entries", "version": 1, "props": { "type": "post", "hide-section": true },
        "slots": { "default": [one("bbbbbbbbbb", "shop/price"), one("cccccccccc", "shop/buy")] } });
    let section = json!({ "id": "dddddddddd", "type": "core/section", "version": 1, "slots": { "default": [list] } });
    let page = Page::from_json(
        &json!({ "format": 1, "root": [section, one("eeeeeeeeee", "shop/price")] }),
        &set,
    )
    .unwrap();
    let ids = [
        "00000000-0000-7000-8000-00000000000a",
        "00000000-0000-7000-8000-00000000000b",
    ];
    let entry = |id: &str, title: &str| {
        let all = [
            ("entry.id", Value::Text(id.into())),
            ("entry.type", Value::Text("post".into())),
            ("entry.title", Value::Text(title.into())),
            ("entry.link", Value::Link(format!("/post/{title}"))),
        ];
        Values(all.map(|(name, value)| (name.to_owned(), value)).into())
    };
    let listed = Listed {
        entries: vec![entry(ids[0], "Rye"), entry(ids[1], "Oats")],
        ..Listed::default()
    };
    let mut given = Given {
        lists: [(page.lists()[0].key(), listed)].into(),
        ..Given::default()
    };
    let nothing = super::Pictures::default();
    let look = Look {
        given: &given,
        sends_from: Some("page"),
        ..Look::plain(&nothing)
    };
    let wanted = page.render(&look).wanted;
    assert_eq!(wanted.len(), 3);
    let mut from_plugins = FromPlugins::default();
    for one in &wanted {
        let price = match &one.about {
            About::Listed(entry) => format!("{} {}", one.props["title"].as_str().unwrap(), entry.link),
            about => format!("{about:?}"),
        };
        from_plugins.put(one.key.clone(), json!({ "price": price }));
    }
    let html = page
        .render(&Look {
            from_plugins: &from_plugins,
            ..look
        })
        .html;
    assert!(
        html.contains("<p>Rye: Rye /post/Rye</p>") && html.contains("<p>Oats: Oats /post/Oats</p>"),
        "{html}"
    );
    assert!(html.ends_with("<p>: Page</p>"), "{html}");
    // The form says which of them it was.
    for id in ids {
        assert!(html.contains(&format!("value=\"page/{id}/cccccccccc\"")), "{html}");
    }
    // Above and below every page, it's about the site.
    let wanted = page.render(&Look { of_site: true, ..look }).wanted;
    assert!(wanted.iter().any(|one| one.about == About::Site));
    // Nobody is asked for what isn't shown.
    given.lists.clear();
    let shown = page.render(&Look {
        given: &given,
        sends_from: Some("page"),
        ..Look::plain(&nothing)
    });
    assert_eq!((shown.wanted.len(), shown.has_forms), (1, false), "{}", shown.html);
}

/// Pages with today's elements, and pages with new ones, are the same after any changes and back.
#[test]
fn any_changes_and_back_give_the_same_html_and_css() {
    for seed in 0..200 {
        let dice = Dice::new(seed);
        let before = random_page(&dice);
        let after = random_changes(&dice, &before, 4);
        let back = after.revert(&before, &after).unwrap().unwrap();
        assert_eq!(rendered(&back), rendered(&before), "seed {seed}");
    }
}

/// The guide for those who make elements: what it says works, word for word (record 0001, decision 81).
#[test]
fn the_element_in_the_guide_works() {
    let guide = include_str!("../../../../docs/plugins/elements.md");
    let part = |kind: &str| {
        let (_, rest) = guide.split_once(&format!("```{kind}\n")).unwrap();
        rest.split_once("```").unwrap().0.to_owned()
    };
    let folder = Folder {
        element: part("json"),
        template: part("html"),
        style: part("css"),
        languages: [part("ftl"), part("ftl")],
        from: None,
    };
    let set = Elements::built_in().with(&[folder]).unwrap();
    let note = |of_page: &str| {
        let catalog = set.catalog("en", of_page);
        let all = catalog["elements"].as_array().unwrap();
        all.iter().find(|one| one["type"] == "acme/note").unwrap().clone()
    };
    // A new one speaks the language of its page, whatever whoever builds speaks.
    let norwegian = note("nb-NO");
    assert_eq!(
        (&norwegian["label"], &norwegian["example"]["props"]["title"]),
        (&json!("Note"), &json!("Godt å vite"))
    );
    assert_eq!(
        set.example_as_text("acme/note", "nb", &Dice::new(1)).unwrap(),
        "<acme:note title=\"Godt å vite\">\n  <paragraph>Vi holder stengt på mandager.</paragraph>\n</acme:note>"
    );
    // One that can only be in another one is written alone.
    let item = set.example_as_text("core/list-item", "nb", &Dice::new(1)).unwrap();
    assert_eq!(item, "<list-item>Rug</list-item>");
    let mut root = note("de")["example"].clone();
    root["type"] = json!("acme/note");
    root["props"]["look"] = json!("loud");
    let edits = json!({ "do": "insert", "at": { "end_of": null }, "block": root });
    let empty = Page::from_json(&json!({ "format": 1, "root": [] }), &set).unwrap();
    let page = edited(&empty, &[edits]);
    let html = html(&page);
    assert!(
        html.contains("is-loud")
            && html.contains("<strong>Good to know</strong><p>We are closed on Mondays.</p></div>"),
        "{html}"
    );
}

/// An icon of the site's own: a line.
fn own_icons(id: Id) -> Icons {
    let part = |element: &str, attributes: &[(&str, &str)], parts| {
        let attributes = attributes.iter().map(|(name, value)| (*name, (*value).to_owned()));
        Part::new(element, attributes, parts).unwrap()
    };
    let drawing = Drawing::new(
        "0 0 24 24",
        vec![part("path", &[("d", "M4 4h16"), ("stroke", "#123456")], Vec::new())],
    );
    let icon = OwnIcon {
        id,
        set: id,
        name: "our oven".into(),
        drawing: Some(drawing.unwrap()),
    };
    Icons::new([id], BTreeMap::from([(id, icon)]))
}

#[test]
fn an_element_shows_an_icon_of_the_site_until_that_is_deleted() {
    let icon: Id = "019f0000-0000-7000-8000-000000000001".parse().unwrap();
    let name = icon.to_string();
    let shown = |page: &Page, icons: &Icons| {
        page.to_html(&Look {
            icons,
            ..Look::plain(&pictures())
        })
    };
    let (there, gone) = (own_icons(icon), Icons::new([icon], BTreeMap::new()));
    // What the program in the browser is told is the same.
    assert_eq!(Icons::from_json(&there.to_json(true, true)), there);
    assert_eq!(Icons::from_json(&gone.to_json(true, true)), gone);
    assert_eq!(
        there.to_json(true, false),
        json!([{ "id": name, "state": "there", "name": "our oven" }])
    );

    for (ty, props, without) in [
        (
            "core/button",
            json!({ "text": "Order <now>", "label": "x" }),
            "Order &lt;now&gt;",
        ),
        ("core/button", json!({ "label": "Order" }), "Order"),
        ("core/button", json!({}), "Link"),
        ("core/link", json!({ "text": "Order" }), "Order"),
        ("core/link", json!({ "label": "Order" }), "Order"),
        ("core/icon", json!({ "description": "Baked today" }), "Baked today"),
        ("core/icon", json!({}), ""),
    ] {
        let mut props = props;
        // However somebody writes the id, it's stored in one way.
        props["icon"] = name.to_uppercase().into();
        let page = page_with(ty, props, json!({}));
        assert_eq!(page.own_icons().collect::<Vec<_>>(), [icon], "{ty}");
        assert_eq!(super::ids_in(&page.to_json()), [vec![], vec![icon]]);
        let html = shown(&page, &there);
        assert!(
            html.contains("<svg class=\"icon\" viewBox=\"0 0 24 24\" aria-hidden=\"true\">"),
            "{html}"
        );
        for icons in [&gone, &Icons::default()] {
            let html = shown(&page, icons);
            assert!(
                !html.contains("svg") && html.contains(&format!("<span>{without}</span>")),
                "{ty}: {html}"
            );
            // What is shown is what is read aloud.
            assert!(ty != "core/icon" || !html.contains("role"), "{html}");
        }
        // As text it's the same page.
        assert!(
            page.to_text(false).contains(&format!("icon=\"{name}\"")),
            "{}",
            page.to_text(false)
        );
        assert_eq!(
            Page::from_new_text(&page.to_text(true), &Elements::built_in(), &Dice::new(3))
                .unwrap()
                .own_icons()
                .count(),
            1
        );
    }
    // A button that somebody hasn't written anything in yet isn't one that has lost its icon.
    assert!(shown(&page_with("core/button", json!({}), json!({})), &gone).contains("<span></span>"));

    let refused = why_not(
        &Page::default(),
        &json!({
            "do": "insert", "at": { "end_of": null }, "block": { "type": "core/icon", "props": { "icon": "whet" } },
        }),
    );
    assert!(refused.contains("the id of one of the site's own icons"), "{refused}");
}
