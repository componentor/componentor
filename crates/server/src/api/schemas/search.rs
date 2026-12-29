//! What the site says to search engines.

use componentor_core::access::Action;
use componentor_core::content::search::MOST;
use serde_json::{Value as Json, json};

use super::{about, may, object, text, yes_no};

pub(super) fn schemas() -> Vec<(&'static str, Json)> {
    let hidden = || {
        about(
            yes_no(),
            "Whether search engines are asked to leave the whole site out.",
        )
    };
    let descriptions = |of: Json, says: &str| {
        about(
            json!({ "type": "object", "additionalProperties": of }),
            &format!("What the site is about, by language: `{{\"en\": \"Bread.\"}}`. {says}"),
        )
    };
    let version = |says: &str| ("version", about(json!({ "type": "integer" }), says));
    let written = json!({ "type": ["string", "null"] });
    vec![
        (
            "SearchEngines",
            object(&[
                version("Send it back with a change."),
                ("hidden", hidden()),
                (
                    "descriptions",
                    descriptions(
                        text(),
                        "Search engines, shared links and AI tools show it with the front page.",
                    ),
                ),
                ("allowed", may(&Action::SEARCH_ENGINES)),
            ]),
        ),
        (
            "SearchEnginesEdit",
            object(&[
                version("The version that you saw."),
                ("hidden?", hidden()),
                (
                    "descriptions?",
                    descriptions(
                        written,
                        &format!("At most {MOST} characters. One that isn't named stays, `null` takes it away."),
                    ),
                ),
            ]),
        ),
    ]
}
