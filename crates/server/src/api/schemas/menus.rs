//! What menus look like, as JSON Schema.

use componentor_core::access::Action;
use serde_json::{Value as Json, json};

use super::{about, list, may, object, refer, text, text_or_null, time, time_or_null, whole, yes_no};

pub(super) fn schemas() -> Vec<(&'static str, Json)> {
    vec![
        ("Menu", menu(true)),
        ("MenuList", object(&[("menus", list(&menu(false)))])),
        ("MenuItem", menu_item()),
        ("MenuItemEdit", object(&menu_item_edit())),
        (
            "NewMenu",
            object(&[
                ("name", about(text(), "What people call it. Visitors don't see it.")),
                ("items?", list(&refer("MenuItemEdit"))),
                (
                    "from_pages?",
                    about(
                        yes_no(),
                        "Whether to begin with the published pages that are under no other, as the header shows by itself.",
                    ),
                ),
            ]),
        ),
        (
            "MenuEdit",
            object(&[
                (
                    "version",
                    about(whole(), "The version of the menu that the caller looked at."),
                ),
                ("name?", text()),
                (
                    "items?",
                    about(
                        list(&refer("MenuItemEdit")),
                        "All the items, in their order. One that isn't there is removed.",
                    ),
                ),
            ]),
        ),
        (
            "SeenMenu",
            object(&[(
                "version",
                about(whole(), "The version of the menu that the caller looked at."),
            )]),
        ),
        (
            "MenuPlaces",
            object(&[(
                "places",
                list(&object(&[
                    ("location", about(text(), "Such as `header`.")),
                    ("shows", shows()),
                    ("counts", counts()),
                    (
                        "usual",
                        about(
                            json!({ "type": "string", "enum": ["pages", "nothing"] }),
                            "What it shows when nobody has chosen: the site's pages, or nothing.",
                        ),
                    ),
                    (
                        "languages",
                        about(
                            list(&object(&[
                                ("language", text()),
                                ("shows", shows()),
                                ("counts", counts()),
                            ])),
                            "The languages that have something else there.",
                        ),
                    ),
                ])),
            )]),
        ),
        (
            "MenuPlacing",
            object(&[
                ("location", about(text(), "The name of a place, such as `header`.")),
                ("shows", shows()),
                (
                    "language?",
                    about(
                        text_or_null(),
                        "Only in this language, such as `nb`. Otherwise in every language that has nothing of its own. In one \
                 language, `usual` means what the others show.",
                    ),
                ),
            ]),
        ),
        (
            "MenuHistory",
            object(&[(
                "changes",
                list(&object(&[
                    ("change", about(text(), "The id to undo it by.")),
                    ("action", text_or_null()),
                    ("by", refer("Actor")),
                    ("at", time()),
                    ("version", about(whole(), "The version it led to.")),
                    (
                        "did",
                        about(
                            object(&[
                                ("added", whole()),
                                ("removed", whole()),
                                ("moved", whole()),
                                ("changed", whole()),
                            ]),
                            "How many items of the draft.",
                        ),
                    ),
                ])),
            )]),
        ),
    ]
}

fn shows() -> Json {
    about(
        text(),
        "The id of a menu, `nothing`, or `usual` for what is there when nobody has chosen.",
    )
}

fn counts() -> Json {
    about(
        yes_no(),
        "Whether visitors get it. A menu that isn't published or is in the trash doesn't count, and the place shows its \
         usual.",
    )
}

/// A menu, with its items or without.
fn menu(whole_tree: bool) -> Json {
    let places = object(&[("location", text()), ("language", text_or_null())]);
    let mut members = vec![
        ("id", text()),
        ("version", about(whole(), "Goes up by one with every change.")),
        ("name", about(text(), "What people call it. Visitors don't see it.")),
        (
            "state",
            about(
                json!({ "type": "string", "enum": ["draft", "changed", "published", "trash"] }),
                "`changed` is published, with a draft that is different.",
            ),
        ),
        ("published_at", time_or_null()),
        ("changed_at", time()),
        ("shown_in", about(list(&places), "The places that it was chosen for.")),
        ("allowed", may(&Action::MENUS)),
    ];
    if whole_tree {
        members.push(("items", about(list(&refer("MenuItem")), "Those of the draft.")));
    }
    object(&members)
}

fn names() -> Json {
    about(
        json!({ "type": "object", "additionalProperties": { "type": "string" } }),
        "Names of its own by language, such as `{\"en\": \"About\"}`. Without one, it has the title of the entry.",
    )
}

/// An item as it's sent. What is left out stays as it was.
fn menu_item_edit() -> Vec<(&'static str, Json)> {
    vec![
        (
            "id?",
            about(text(), "The item, if the menu has it. A new one has none."),
        ),
        (
            "entry?",
            about(
                text(),
                "It leads to this page, post or other entry, by its id. It follows its title and address.",
            ),
        ),
        (
            "front?",
            about(json!({ "const": true }), "Or it leads to the front page."),
        ),
        (
            "address?",
            about(
                text(),
                "Or to this address: `https`, `http`, `mailto`, `tel`, or a path on the site. It needs a name.",
            ),
        ),
        (
            "heading?",
            about(
                json!({ "const": true }),
                "Or nowhere: it's only a heading for the items under it, and needs a name. Visitors don't see one with \
                 nothing under it.",
            ),
        ),
        ("names?", names()),
        ("about?", descriptions()),
        ("picture?", about(text_or_null(), PICTURE)),
        ("icon?", or_none(icon())),
        ("icon_only?", about(yes_no(), ICON_ONLY)),
        ("new_tab?", about(yes_no(), NEW_TAB)),
        ("opens?", opens()),
        ("seen_by?", seen_by()),
        (
            "items?",
            about(list(&refer("MenuItemEdit")), "Those under it. Three levels in all."),
        ),
    ]
}

const PICTURE: &str = "The id of a picture of the media library. A wide panel shows it.";
const ICON_ONLY: &str = "Whether visitors see the icon alone. The name is still read out.";
const NEW_TAB: &str = "Whether it opens in a new tab.";

fn descriptions() -> Json {
    about(
        json!({ "type": "object", "additionalProperties": { "type": "string" } }),
        "A short description by language, of 300 characters at most. A wide panel shows it under the name.",
    )
}

fn icon() -> Json {
    about(refer("Icon"), "The icon in front of it.")
}

fn or_none(schema: Json) -> Json {
    json!({ "anyOf": [schema, { "type": "null" }] })
}

fn opens() -> Json {
    about(
        json!({ "type": "string", "enum": ["list", "panel"] }),
        "How what is under an item on the first level opens: as a list, or as a wide panel, where each item under it is a \
         column and those under that are its links. `list` if it isn't there.",
    )
}

fn seen_by() -> Json {
    about(
        json!({ "anyOf": [
            { "type": "string", "enum": ["everyone", "signed_in", "signed_out"] },
            object(&[("roles", list(&text()))]),
        ] }),
        "Who sees it, with those under it: who is signed in to the site, who isn't, or who has one of these roles, by their \
         names. It hides the link and doesn't protect the page. `everyone` if it isn't there.",
    )
}

fn menu_item() -> Json {
    object(&[
        ("id", text()),
        (
            "entry?",
            about(text(), "The page, post or other entry that it leads to."),
        ),
        (
            "type?",
            about(text(), "The type of the entry. Empty when it's deleted."),
        ),
        ("title?", about(text(), "The title of the entry.")),
        (
            "left_out?",
            about(
                json!({ "type": ["string", "null"], "enum": ["not_published", "in_trash", "deleted", null] }),
                "Why visitors don't see it. Those under it take its place.",
            ),
        ),
        (
            "missing_in?",
            about(
                list(&text()),
                "The languages that the entry isn't published in. There it's left out.",
            ),
        ),
        ("front?", json!({ "const": true })),
        ("address?", text()),
        ("heading?", json!({ "const": true })),
        ("names", names()),
        ("about?", descriptions()),
        ("picture?", about(text(), PICTURE)),
        ("icon?", icon()),
        ("icon_only?", about(json!({ "const": true }), ICON_ONLY)),
        ("new_tab?", about(json!({ "const": true }), NEW_TAB)),
        ("opens?", opens()),
        ("seen_by?", seen_by()),
        (
            "gone_roles?",
            about(
                list(&text()),
                "Those of its roles that the site doesn't have any more. Nobody sees it through them.",
            ),
        ),
        ("items", list(&refer("MenuItem"))),
    ])
}
