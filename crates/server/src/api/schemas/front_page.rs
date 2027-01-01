//! What the front page shows.

use componentor_core::access::Action;
use serde_json::{Value as Json, json};

use super::{about, list, may, object, statuses, text, text_or_null};

pub(super) fn schemas() -> Vec<(&'static str, Json)> {
    let shown = |says: &str| {
        let page = object(&[
            ("id", text()),
            ("title", about(text(), "As visitors see it.")),
            ("status", statuses()),
        ]);
        about(json!({ "anyOf": [page, { "type": "null" }] }), says)
    };
    let version = |says: &str| ("version", about(json!({ "type": "integer" }), says));
    vec![
        (
            "FrontPage",
            object(&[
                version("Send it back with a change. 0 before anyone has chosen."),
                (
                    "page",
                    shown(
                        "The page that was chosen, or `null` for the newest posts. Visitors only get it while it's published. \
                         Until then they get the newest posts.",
                    ),
                ),
                (
                    "languages",
                    about(
                        list(&object(&[
                            ("language", text()),
                            ("address", about(text(), "The front page, such as `/` or `/nb`.")),
                            (
                                "page",
                                shown("The version of the page that is there now. `null` for the newest posts."),
                            ),
                            (
                                "posts",
                                about(
                                    text(),
                                    "Where the newest posts are: `/post` when the front page is a page, otherwise the same \
                                     as `address`.",
                                ),
                            ),
                        ])),
                        "What visitors get now.",
                    ),
                ),
                ("allowed", may(&Action::FRONT_PAGE)),
            ]),
        ),
        (
            "FrontPageEdit",
            object(&[
                version("The version that you saw."),
                (
                    "page",
                    about(
                        text_or_null(),
                        "The id of a page, in any language. Each language shows its own version when it's published. `null` for \
                         the newest posts.",
                    ),
                ),
            ]),
        ),
    ]
}
