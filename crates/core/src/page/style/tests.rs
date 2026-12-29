//! What a style says beside the widths, and the styles with a name.

use serde_json::{Value as Json, json};

use super::*;
use crate::page::tests::Dice;
use crate::page::{Edit, Elements, Look, Page, Pictures};

fn styles(json: &Json) -> Result<NamedStyles> {
    let mut styles = NamedStyles::default();
    for (name, style) in json.as_object().unwrap() {
        styles.change(name, style)?;
    }
    Ok(styles)
}

fn page(element: &Json) -> Page {
    Page::from_json(&json!({ "format": 1, "root": [element] }), &Elements::built_in()).unwrap()
}

fn button(style: &Json) -> Page {
    page(&json!({ "id": "b1b2b3b4b5", "type": "core/button", "version": 1, "props": { "text": "Go" }, "style": style }))
}

fn grid(style: &Json) -> Page {
    page(&json!({ "id": "g1b2b3b4b5", "type": "core/grid", "version": 1, "style": style }))
}

fn css(page: &Page, styles: &NamedStyles) -> String {
    let pictures = Pictures::default();
    page.render(&Look {
        styles,
        ..Look::plain(&pictures)
    })
    .css
}

fn round() -> NamedStyles {
    styles(&json!({ "primary-button": {
        "name": "Primary  button\n", "for": "core/button",
        "style": { "base": { "radius": "radius.full", "paddingInline": "space.8" }, "phone": { "paddingInline": "space.4" } },
    } }))
    .unwrap()
}

#[test]
fn an_element_has_the_look_of_its_named_style_and_what_it_chooses_itself_counts_first() {
    let round = round();
    let plain = css(&button(&json!({})), &round);
    let named = css(&button(&json!({ "named": "primary-button" })), &round);
    assert!(
        !plain.contains("--radius-full") && named.contains("border-radius:var(--radius-full)"),
        "{named}"
    );
    let on_phones = |css: &str| css.split("@media (width<768px)").nth(1).unwrap_or_default().to_owned();
    assert!(
        on_phones(&named).contains("padding-inline-start:var(--space-4)"),
        "{named}"
    );
    // What it says for every width counts on a phone too, also where the named style says something there.
    let own = button(&json!({ "named": "primary-button", "base": { "paddingInlineStart": "space.1" } }));
    let own = css(&own, &round);
    assert!(
        own.contains("padding-inline-start:var(--space-1)") && !own.contains("padding-inline-start:var(--space-8)")
    );
    assert!(!on_phones(&own).contains("padding-inline-start") && on_phones(&own).contains("padding-inline-end"));
    // A name of its own is seen by nobody, and one that is gone, or is for others, changes nothing.
    assert_eq!(css(&button(&json!({ "called": "Order" })), &round), plain);
    assert_eq!(css(&button(&json!({ "named": "gone" })), &round), plain);
    let for_others = styles(
        &json!({ "primary-button": { "name": "One", "for": "core/link", "style": { "base": { "radius": "radius.full" } } } }),
    );
    assert_eq!(
        css(&button(&json!({ "named": "primary-button" })), &for_others.unwrap()),
        plain
    );
    let html =
        button(&json!({ "called": "<Order>", "named": "primary-button" })).to_html(&Look::plain(&Pictures::default()));
    assert!(!html.contains("Order") && !html.contains("primary-button"), "{html}");
}

#[test]
fn a_named_style_changes_what_an_element_has_from_the_start() {
    let one = styles(&json!({ "wide": { "name": "Wide", "for": "core/grid", "style": { "base": { "columns": 4, "gap": "space.1" } } } })).unwrap();
    let was = css(&grid(&json!({})), &one);
    let now = css(&grid(&json!({ "named": "wide" })), &one);
    assert!(was.contains("repeat(3") || was.contains("repeat(2"), "{was}");
    assert!(now.contains("repeat(4") && now.contains("var(--space-1)"), "{now}");
    // Under each other on a phone all the same, until somebody says so there.
    let phone = now.split("@media (width<768px)").nth(1).unwrap();
    assert!(phone.contains("repeat(1") || phone.contains("minmax"), "{now}");
}

#[test]
fn names_are_read_strictly() {
    let elements = Elements::built_in();
    let new = |style: Json| {
        let json = json!({ "root": [{ "type": "core/button", "props": { "text": "Go" }, "style": style }] });
        Page::from_new_json(&json, &elements, &Dice::new(7))
    };
    let kept = new(json!({ "called": " Order\nnow ", "named": "" })).unwrap();
    assert_eq!(
        (kept.root()[0].called(), kept.root()[0].named()),
        (Some("Order now"), None)
    );
    for wrong in [
        json!({ "called": 5 }),
        json!({ "called": "x".repeat(MAX_CALLED + 1) }),
        json!({ "named": "Primary Button" }),
        json!({ "named": { "x": 1 } }),
        json!({ "titled": "x" }),
    ] {
        assert!(new(wrong.clone()).is_err(), "{wrong}");
    }
    for wrong in [
        json!({ "A": { "name": "A", "for": "core/button" } }),
        json!({ "a": { "for": "core/button" } }),
        json!({ "a": { "name": " ", "for": "core/button" } }),
        json!({ "a": { "name": "A" } }),
        json!({ "a": { "name": "A", "for": "button" } }),
        json!({ "a": { "name": "A", "for": "core/button", "more": 1 } }),
        json!({ "a": { "name": "A", "for": "core/button", "style": { "base": { "hidden": true } } } }),
        json!({ "a": { "name": "A", "for": "core/button", "style": { "base": { "color": "red;}*{" } } } }),
        json!({ "a": { "name": "A", "for": "core/button", "style": { "named": "b" } } }),
        json!({ "a": [] }),
    ] {
        assert!(styles(&wrong).is_err(), "{wrong}");
    }
    let many: Map<String, Json> = (0..=100)
        .map(|n| (format!("s{n}"), json!({ "name": "S", "for": "core/button" })))
        .collect();
    assert!(styles(&many.into()).is_err());
}

#[test]
fn a_name_and_a_named_style_are_changed_as_any_other_part_of_the_style() {
    let edit = |page: &Page, style: &Json| {
        let json = json!({ "do": "set_style", "block": "b1b2b3b4b5", "style": style });
        let edit = Edit::from_json(json.as_object().unwrap()).unwrap().unwrap();
        page.edited(&[edit], &Dice::new(7)).map(|edited| edited.page)
    };
    let was = button(&json!({ "base": { "radius": "radius.s" } }));
    let named = edit(&was, &json!({ "called": "Order", "named": "primary-button" })).unwrap();
    assert_eq!(named.root()[0].called(), Some("Order"));
    // It's in the text, as attributes, and comes back from there.
    let text = named.to_text(false);
    assert!(
        text.contains(r#"called="Order" named="primary-button" style="radius: radius.s""#),
        "{text}"
    );
    let read = Page::from_new_text(&text, &Elements::built_in(), &Dice::new(7)).unwrap();
    assert_eq!(read.root()[0].style, named.root()[0].style);
    // Somebody else gave it another color meanwhile. Taking the name back leaves that.
    let theirs = edit(&named, &json!({ "phone": { "color": "color.soft" } })).unwrap();
    let back = theirs.revert(&was, &named).unwrap().unwrap();
    assert_eq!(
        back.to_json()["root"][0]["style"],
        json!({ "base": { "radius": "radius.s" }, "phone": { "color": "color.soft" } })
    );
    let none = edit(&named, &json!({ "called": null, "named": null })).unwrap();
    assert_eq!(none, was);
    assert!(edit(&was, &json!({ "called": 5 })).is_err());
}
