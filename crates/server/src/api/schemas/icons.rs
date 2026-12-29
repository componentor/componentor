//! What icon sets look like, as JSON Schema.

use componentor_core::access::Action;
use componentor_core::icons::ours;
use serde_json::{Value as Json, json};

use super::{about, list, may, object, text, text_or_null, whole};
use crate::icons::Reason;

pub(super) fn schemas() -> Vec<(&'static str, Json)> {
    let names: Vec<_> = ours().iter().map(|icon| icon.name.as_str()).collect();
    let own = about(text(), "The id of an icon in a set of the site.");
    let mut set = object(&set_members());
    let whole_set = [
        set_members(),
        vec![
            (
                "icons",
                list(&object(&[
                    ("id", text()),
                    ("name", text()),
                    (
                        "svg",
                        about(
                            text_or_null(),
                            "How it looks, as a file. It isn't the file that was sent. `null` when it can't be drawn.",
                        ),
                    ),
                ])),
            ),
            (
                "more",
                about(whole(), "How many more there are. Search with `find` to get those."),
            ),
        ],
    ]
    .concat();
    set["description"] = "A set of icons that belongs to the site.".into();
    vec![
        ("Icon", json!({ "anyOf": [{ "type": "string", "enum": names }, own] })),
        ("IconSet", set),
        ("IconSetList", object(&[("sets", list(&super::refer("IconSet")))])),
        ("IconSetWithIcons", object(&whole_set)),
        (
            "NewIcons",
            object(&[
                ("name?", about(text(), "The name of a new set.")),
                (
                    "set?",
                    about(
                        text(),
                        "Instead of `name`: the id of a set that is there. An icon with the name of one that it has takes its place.",
                    ),
                ),
                (
                    "icons",
                    list(&object(&[
                        ("name", about(text(), "What people find it by, such as `arrow left`.")),
                        (
                            "svg",
                            about(
                                text(),
                                "The text of an SVG file. Only shapes and their colors are read from it.",
                            ),
                        ),
                    ])),
                ),
            ]),
        ),
        (
            "AddedIcons",
            object(&[
                ("set", super::refer("IconSet")),
                ("new", list(&object(&[("id", text()), ("name", text())]))),
                ("changed", about(whole(), "How many got another drawing.")),
                ("same", about(whole(), "How many were there already.")),
                (
                    "left_out",
                    list(&object(&[
                        ("name", text()),
                        (
                            "why",
                            json!({ "type": "string", "enum": Reason::all().into_iter().map(Reason::as_str).collect::<Vec<_>>() }),
                        ),
                    ])),
                ),
            ]),
        ),
        ("IconSetName", object(&[("name", text())])),
        ("IconUses", super::uses()),
    ]
}

fn set_members() -> Vec<(&'static str, Json)> {
    vec![
        ("id", text()),
        ("name", text()),
        ("count", about(whole(), "How many icons it has.")),
        ("allowed", may(&Action::ICONS)),
    ]
}
