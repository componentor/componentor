//! What content types and their fields look like, as JSON Schema.

use componentor_core::access::Action;
use componentor_core::schema::TYPES;
use serde_json::{Value as Json, json};

use super::{about, list, may, object, refer, text, text_or_null, time, whole, yes_no};

pub(super) fn schemas() -> Vec<(&'static str, Json)> {
    let name = || about(text(), "Its name in addresses and code, which stays.");
    let label = || {
        about(
            text(),
            "What people call its entries. Empty for posts and pages, which every site has.",
        )
    };
    let is_new = || {
        about(
            yes_no(),
            "Whether it was never published. Then nobody can write entries of it yet.",
        )
    };
    let has_changes = || about(yes_no(), "Whether the draft says something else than what is live.");
    let seen = about(whole(), "The version of the content type that the caller looked at.");
    vec![
        ("ContentType", content_type([name(), label(), is_new(), has_changes()])),
        (
            "ContentTypeList",
            object(&[(
                "types",
                list(&object(&[
                    ("name", name()),
                    ("label", label()),
                    ("is_new", is_new()),
                    ("has_changes", has_changes()),
                ])),
            )]),
        ),
        (
            "NewContentType",
            object(&[
                (
                    "label",
                    about(text(), "What people call its entries, such as `Recipes`."),
                ),
                ("edits?", list(&refer("ContentTypeEdit"))),
            ]),
        ),
        (
            "ContentTypeEdits",
            object(&[("edits", list(&refer("ContentTypeEdit")))]),
        ),
        ("ContentTypeEdit", edit()),
        ("FieldPlace", place()),
        ("NewField", field()),
        ("SeenContentType", object(&[("version", seen)])),
        ("ContentTypeEffects", object(&[("effects", list(&effect()))])),
        ("ContentTypeHistory", object(&[("changes", list(&change()))])),
        (
            "Pointable",
            object(&[
                ("found", list(&pointed())),
                (
                    "more",
                    about(
                        yes_no(),
                        "Whether there is more. Search for more of the name to find it.",
                    ),
                ),
            ]),
        ),
    ]
}

fn way(says: &str) -> Json {
    about(text(), says)
}

fn content_type([name, label, is_new, has_changes]: [Json; 4]) -> Json {
    let fields = |says| about(list(&refer("NewField")), says);
    let lacks = object(&[
        ("field", way("The names on the way to it, such as `days.title`.")),
        (
            "needs",
            about(text(), "Such as `label`, or `choices` for a choice that has none."),
        ),
    ]);
    let overwritten = object(&[
        ("field", text()),
        ("setting", text()),
        ("was", json!({ "description": "What somebody else had written there." })),
    ]);
    object(&[
        ("name", name),
        ("label", label),
        (
            "hierarchical",
            about(yes_no(), "Whether its entries can be under each other."),
        ),
        (
            "only_inside",
            about(
                yes_no(),
                "Whether its entries are only shown inside other pages, and have no address of their own.",
            ),
        ),
        ("is_new", is_new),
        ("has_changes", has_changes),
        ("version", about(whole(), "Goes up by one with every change.")),
        ("fields", fields("Those of the draft.")),
        ("live", fields("Those that entries have now.")),
        (
            "from_plugins",
            fields("Those that entries have from a plugin, which are changed there."),
        ),
        (
            "taken_away",
            about(
                list(&text()),
                "Fields that entries still have something in. `bring_back` puts one back with all of it.",
            ),
        ),
        (
            "lacks",
            about(list(&lacks), "What is missing before it can be published."),
        ),
        ("allowed", may(&Action::TYPES)),
        (
            "change?",
            about(
                text_or_null(),
                "After a change: its id, to undo it by. `null` when nothing changed.",
            ),
        ),
        ("made?", about(list(&text()), "After a change: the fields that came.")),
        (
            "overwritten?",
            about(list(&overwritten), "After a change with `seen`: what it wrote over."),
        ),
    ])
}

fn effect() -> Json {
    object(&[
        ("field", way("The names on the way to a field that is live.")),
        ("label", text()),
        ("choice?", about(text(), "Only this choice goes, by its value.")),
        (
            "moved_to?",
            about(
                text(),
                "Where the field is in the draft. What is written in it doesn't move along.",
            ),
        ),
        (
            "entries",
            about(
                whole(),
                "How many entries have something there, those in the trash included.",
            ),
        ),
        (
            "or_more",
            about(yes_no(), "Whether there are more, which weren't counted."),
        ),
    ])
}

fn change() -> Json {
    let did = object(&[
        ("added", list(&text())),
        ("removed", list(&text())),
        ("changed", list(&text())),
        ("moved", list(&text())),
        (
            "set",
            about(
                list(&json!({ "type": "string", "enum": ["label", "hierarchical", "only_inside"] })),
                "What is different of the type itself.",
            ),
        ),
    ]);
    object(&[
        ("change", about(text(), "The id to undo it by.")),
        ("action", text_or_null()),
        ("by", refer("Actor")),
        ("at", time()),
        ("version", about(whole(), "The version it led to.")),
        ("did", about(did, "The labels of the fields of the draft.")),
    ])
}

fn pointed() -> Json {
    object(&[
        ("id", about(text(), "What the field keeps.")),
        (
            "name?",
            about(text(), "Its name or title. An entry can be without one."),
        ),
        ("type?", about(text(), "The type of an entry.")),
        ("status?", about(text(), "The status of an entry.")),
        ("taxonomy?", about(text(), "The taxonomy of a term.")),
        ("language?", text()),
        (
            "hidden?",
            about(
                json!({ "const": true }),
                "It's there, but the caller may not know what it's called.",
            ),
        ),
    ])
}

fn edit() -> Json {
    let edit = |name: &str, members: &[(&str, Json)]| {
        let mut all = vec![("do", json!({ "const": name }))];
        all.extend_from_slice(members);
        object(&all)
    };
    let field = || way("Its name, with those on the way to it: `days.title`.");
    let at = || refer("FieldPlace");
    json!({ "oneOf": [
        edit("add_field", &[("field", refer("NewField")), ("at?", at())]),
        edit("change_field", &[
            ("field", field()),
            ("set", about(json!({ "type": "object" }), "Settings as in a new field. `null` takes one away.")),
            (
                "seen?",
                about(json!({ "type": "object" }), "What they were, to be told if somebody else wrote there."),
            ),
        ]),
        edit("move_field", &[("field", field()), ("at", at())]),
        edit("duplicate_field", &[("field", field()), ("at?", at())]),
        edit("remove_field", &[("field", field())]),
        edit("bring_back", &[("field", about(text(), "One of `taken_away`."))]),
        edit("set_type", &[("label?", text()), ("hierarchical?", yes_no()), ("only_inside?", yes_no())]),
    ] })
}

/// A place in a form.
fn place() -> Json {
    let one = |how: &str, to: Json| object(&[(how, to)]);
    let place = json!({ "oneOf": [
        one("before", text()),
        one("after", text()),
        one("start_of", text_or_null()),
        one("end_of", text_or_null()),
    ] });
    about(
        place,
        "By a field. `start_of` and `end_of` are inside a group, list or kind of row, and `null` is the form \
         itself.",
    )
}

/// A field, as it's made and as it's read.
fn field() -> Json {
    let types: Vec<_> = TYPES.into_iter().filter(|name| *name != "page").collect();
    let number = |says: &str| about(json!({ "type": "number" }), says);
    let fields = || list(&refer("NewField"));
    object(&[
        (
            "name?",
            about(
                text(),
                "Lowercase letters, digits and underscores, starting with a letter. In a draft it can be left out, and follows \
                 the label.",
            ),
        ),
        (
            "type?",
            about(
                json!({ "type": "string", "enum": types }),
                "Needed, except for a kind of row in `flexible_content`.",
            ),
        ),
        ("label?", about(text(), "What people see.")),
        ("help?", about(text(), "What to fill in.")),
        (
            "required?",
            about(yes_no(), "Whether an entry needs it before it's published."),
        ),
        (
            "default?",
            json!({ "description": "The value of a new entry, for a simple type." }),
        ),
        ("same_in_every_language?", about(yes_no(), "Such as a price.")),
        (
            "show_when?",
            object(&[
                ("field", about(text(), "Another field next to it.")),
                (
                    "is",
                    json!({ "type": "array", "description": "The values that show this one." }),
                ),
            ]),
        ),
        ("multiline?", about(yes_no(), "For `text`.")),
        (
            "max_length?",
            json!({ "type": "integer", "description": "For `text`." }),
        ),
        ("whole?", about(yes_no(), "For `number`: no decimals.")),
        (
            "min?",
            number("For `number`, and the fewest rows of `repeater` and `flexible_content`."),
        ),
        ("max?", number("The same, for the most. Also for `relation`.")),
        ("time?", about(yes_no(), "For `date`: with a time.")),
        ("multiple?", about(yes_no(), "For `select` and `relation`.")),
        (
            "choices?",
            about(
                list(&object(&[("value?", text()), ("label?", text())])),
                "For `select`, which needs it.",
            ),
        ),
        (
            "to?",
            about(
                json!({ "type": "string", "enum": ["posts", "terms", "users"] }),
                "For `relation`, which needs it.",
            ),
        ),
        (
            "only?",
            about(
                list(&text()),
                "For `relation`: the content types or taxonomies it can lead to.",
            ),
        ),
        (
            "add_label?",
            about(
                text(),
                "For `repeater` and `flexible_content`: what the button for a new row says, such as `Add a stop`.",
            ),
        ),
        (
            "fields?",
            about(fields(), "For `group`, `repeater` and a kind of row, which need it."),
        ),
        (
            "layouts?",
            about(fields(), "For `flexible_content`, which needs it: the kinds of rows."),
        ),
    ])
}
