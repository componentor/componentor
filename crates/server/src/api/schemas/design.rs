//! The design of the site, and what pages can be made of.

use componentor_core::access::Action;
use serde_json::{Value as Json, json};

use super::{about, anything, list, may, object, refer, text};

pub(super) fn schemas() -> Vec<(&'static str, Json)> {
    let tokens = |says: &str| about(json!({ "type": "object" }), says);
    let change = "The tokens to change, by group and name, as in `{\"color\": {\"accent\": {\"light\": \"#7a4a1f\", \
                  \"dark\": \"#e0b184\"}}}`. The others stay. `null` brings the usual one back. Under `styles` are the named \
                  styles, as in `{\"styles\": {\"primary-button\": {\"name\": \"Primary button\", \"for\": \"core/button\", \
                  \"style\": {\"base\": {\"radius\": \"radius.full\"}}}}}`. `null` takes one away. `css` is the CSS of the whole site, as text, and an empty one takes \
                  it away. It can use the tokens as variables, such as `var(--color-accent)`, but no `@import` and no addresses \
                  outside of the site.";
    let named = || ("name", text());
    let label = || ("label", about(text(), "What people call it."));
    let group = |more: &[(&str, Json)]| object(&[&[named(), label()], more].concat());
    vec![
        (
            "Design",
            object(&[
                (
                    "version",
                    about(json!({ "type": "integer" }), "Send it back with a change."),
                ),
                (
                    "tokens",
                    about(
                        json!({
                            "type": "object",
                            "additionalProperties": list(&object(&[
                                ("name", about(text(), "As a style uses it, such as `space.8`.")),
                                ("value", anything("What it is, as a change takes it.")),
                            ])),
                        }),
                        "Every token of the site, by its group.",
                    ),
                ),
                (
                    "styles",
                    about(
                        json!({
                            "type": "object",
                            "additionalProperties": object(&[
                                ("name", about(text(), "What people call it.")),
                                ("for", about(text(), "The type of the elements it's for, such as `core/button`.")),
                                ("style", json!({ "$ref": "#/components/schemas/Style" })),
                            ]),
                        }),
                        "The named styles of the site, by their short names. An element with `named` in its style follows one.",
                    ),
                ),
                ("fonts", list(&refer("Font"))),
                (
                    "css",
                    about(
                        text(),
                        "The CSS of the site, as somebody wrote it. It's on every page, after everything that the site makes itself.",
                    ),
                ),
                ("changed", tokens("Only what the site has changed, as it's stored.")),
                ("allowed", may(&Action::DESIGN)),
            ]),
        ),
        (
            "DesignEdit",
            object(&[
                (
                    "version",
                    about(json!({ "type": "integer" }), "The version of the design that you saw."),
                ),
                ("change", tokens(change)),
            ]),
        ),
        (
            "Elements",
            object(&[
                ("language", about(text(), "The language of the names in it.")),
                ("groups", list(&group(&[]))),
                (
                    "elements",
                    list(&json!({
                        "type": "object", "required": ["type", "version", "group", "label", "description", "settings"],
                        "description": "An element: what it's called, what it's for, its settings, what fits in it, which \
                                        styles and which motion it takes, and an example.",
                    })),
                ),
                (
                    "styles",
                    list(&group(&[(
                        "properties",
                        list(&anything("A property, and what it takes.")),
                    )])),
                ),
                (
                    "motion",
                    list(&anything(
                        "What can be said under `motion` in a style, and what it takes. An element has the names of those that it takes.",
                    )),
                ),
                (
                    "widths",
                    list(&group(&[(
                        "below",
                        about(json!({ "type": ["integer", "null"] }), "In pixels."),
                    )])),
                ),
                (
                    "icons",
                    list(&group(&[
                        ("words", about(text(), "What it can be found by.")),
                        ("path", about(text(), "The drawing, in a square of 24 by 24.")),
                    ])),
                ),
            ]),
        ),
    ]
}
