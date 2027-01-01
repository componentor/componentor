//! What the site's own fonts look like, as JSON Schema.

use serde_json::{Value as Json, json};

use super::{about, list, object, refer, text, whole, yes_no};

pub(super) fn schemas() -> Vec<(&'static str, Json)> {
    let weight = json!({ "type": "array", "items": { "type": "integer" }, "minItems": 2, "maxItems": 2 });
    let file = object(&[
        ("id", about(text(), "To delete it by.")),
        (
            "weight",
            about(
                weight,
                "How bold it is, from and to. The two are the same when it can't be changed.",
            ),
        ),
        ("italic", yes_no()),
        ("bytes", whole()),
        (
            "address",
            about(text(), "Where visitors get it. It never changes its content."),
        ),
        (
            "axes?",
            about(list(&text()), "What can be moved in a variable font, such as `wght`."),
        ),
    ]);
    let mut font = object(&[
        (
            "font",
            about(
                text(),
                "Its short name. `font.` and this is a token, such as `font.nunito-sans`.",
            ),
        ),
        ("name", about(text(), "What it's called, also in CSS.")),
        (
            "like",
            about(
                json!({ "type": "string", "enum": ["sans", "serif", "mono"] }),
                "What is seen for as long as it isn't there.",
            ),
        ),
        (
            "css",
            about(text(), "For `font-family`, with what is seen when it isn't there."),
        ),
        ("files", list(&file)),
    ]);
    font["description"] = "A font of the site's own. Visitors get it from the site, and from nobody else.".into();
    vec![
        ("Font", font),
        ("FontList", object(&[("fonts", list(&refer("Font")))])),
        (
            "AddedFont",
            object(&[
                (
                    "font",
                    about(text(), "The short name of the font that the file is in now."),
                ),
                ("design", refer("Design")),
            ]),
        ),
        ("FontUses", super::uses()),
    ]
}
