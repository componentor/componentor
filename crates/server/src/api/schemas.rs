//! What the documents that go in and out look like, as JSON Schema. The tests check every request they send and
//! every answer they get against these.

mod design;
mod fonts;
mod front_page;
mod icons;
mod menus;
mod search;
mod types;

use componentor_core::access::Action;
use componentor_core::content::PostStatus;
use componentor_core::content::media::PictureFormat;
use componentor_core::operations::MAX_EDITS;
use componentor_core::page::{Elements, style_schemas};
use serde_json::{Map, Value as Json, json};

/// An object with exactly these members. A name that ends in `?` may be left out.
pub fn object(members: &[(&str, Json)]) -> Json {
    let mut properties = Map::new();
    let mut required = Vec::new();
    for (name, schema) in members {
        let bare = name.trim_end_matches('?');
        if bare == *name {
            required.push(bare);
        }
        properties.insert(bare.into(), schema.clone());
    }
    json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
}

fn refer(name: &str) -> Json {
    json!({ "$ref": format!("#/components/schemas/{name}") })
}

fn list(of: &Json) -> Json {
    json!({ "type": "array", "items": of })
}

fn about(mut schema: Json, text: &str) -> Json {
    schema["description"] = text.into();
    schema
}

fn text() -> Json {
    json!({ "type": "string" })
}

fn text_or_null() -> Json {
    json!({ "type": ["string", "null"] })
}

fn yes_no() -> Json {
    json!({ "type": "boolean" })
}

fn time() -> Json {
    about(json!({ "type": "integer" }), "Milliseconds since 1970.")
}

fn time_or_null() -> Json {
    about(json!({ "type": ["integer", "null"] }), "Milliseconds since 1970.")
}

fn whole() -> Json {
    json!({ "type": "integer" })
}

fn formats() -> Json {
    json!({ "type": "string", "enum": PictureFormat::ALL.map(PictureFormat::as_str) })
}

fn picture() -> Json {
    let trash = object(&[
        ("since", time()),
        (
            "gone_at",
            about(time(), "When it's deleted for good, in milliseconds since 1970."),
        ),
    ]);
    object(&[
        ("id", text()),
        ("version", about(whole(), "Goes up by one with every change.")),
        ("name", text()),
        (
            "description",
            about(text(), "What it shows. Empty when nobody has said."),
        ),
        ("decorative", about(yes_no(), "Whether it's only decoration.")),
        ("caption", text()),
        (
            "uploaded_by",
            about(text_or_null(), "The id of a user. `null` when an import did."),
        ),
        ("uploaded_at", time()),
        ("changed_at", time()),
        ("trash", json!({ "oneOf": [trash, { "type": "null" }] })),
        ("file", refer("PictureFile")),
        ("allowed", may(&Action::PICTURES)),
    ])
}

fn copies() -> Json {
    list(&copy(&["still", "first_frame", "moving", "drawing"]))
}

/// The video that a picture has.
fn film() -> Json {
    copy(&["film"])
}

fn copy(kinds: &[&str]) -> Json {
    object(&[
        ("address", about(text(), "Where it is. It never changes its content.")),
        ("kind", json!({ "type": "string", "enum": kinds })),
        ("width", whole()),
        ("height", whole()),
        ("bytes", whole()),
    ])
}

/// The pictures of an entry, for whoever shows it.
fn pictures_used() -> Json {
    about(
        list(&object(&[
            ("id", about(text(), "The `picture` in an element or an image field.")),
            (
                "state",
                about(
                    json!({ "type": "string", "enum": ["there", "trash", "gone"] }),
                    "One in the trash leaves an empty place until it's restored. One that is gone never comes back.",
                ),
            ),
            ("width?", whole()),
            ("height?", whole()),
            ("copies?", about(copies(), "From small to large, when it's there.")),
            ("film?", about(film(), "Its video, when it has one.")),
            ("name?", about(text(), "For those who may see the working copy.")),
        ])),
        "The pictures on the page and in the image fields, as they are now.",
    )
}

/// What uses a picture, an icon or a font.
fn uses() -> Json {
    object(&[
        (
            "entries",
            about(
                list(&object(&[
                    ("id", text()),
                    ("type", text()),
                    ("title", text()),
                    ("status", statuses()),
                    ("unpublished_changes", yes_no()),
                ])),
                "The first entries that the caller may read.",
            ),
        ),
        (
            "menus",
            about(
                list(&object(&[("id", text()), ("name", text())])),
                "The menus with it, for whoever may see menus.",
            ),
        ),
        (
            "design",
            about(
                list(&text()),
                "The parts of the design with it: a token such as `font.heading`, a named style such as `styles.quiet`, or \
                 `css` for the CSS of the site.",
            ),
        ),
        (
            "others",
            about(
                whole(),
                "How many more there are, also those that the caller may not read.",
            ),
        ),
    ])
}

/// The icons of the site's own in an entry, for whoever shows it.
fn icons_used() -> Json {
    about(
        list(&object(&[
            ("id", about(text(), "The `icon` in an element.")),
            (
                "state",
                about(
                    json!({ "type": "string", "enum": ["there", "gone"] }),
                    "Of one that is gone, only the words beside it are shown.",
                ),
            ),
            ("name?", about(text(), "For those who may see the working copy.")),
            (
                "svg?",
                about(text(), "How it looks, as a file. With the whole page only."),
            ),
            (
                "drawing?",
                json!({ "type": "object", "description": "What it's made of, for the builder." }),
            ),
        ])),
        "The icons on the page that are in a set of the site, as they are now. The built-in ones aren't here.",
    )
}

fn picture_file() -> Json {
    let hidden = json!({ "type": "string", "enum": ["place", "camera"] });
    object(&[
        ("format", about(formats(), "What the original is.")),
        ("bytes", about(whole(), "The size of the original.")),
        ("stored_bytes", about(whole(), "The same with all copies.")),
        ("width", whole()),
        ("height", whole()),
        (
            "hidden",
            about(
                list(&hidden),
                "What the original says besides its picture. The copies don't.",
            ),
        ),
        ("copies", about(copies(), "From small to large.")),
        (
            "film",
            json!({ "oneOf": [film(), { "type": "null" }], "description": "The video that it's the still picture of, for `backVideo`." }),
        ),
    ])
}

fn refused_picture() -> Json {
    let kinds = json!({ "type": "string", "enum": [
        "not_a_picture", "not_supported", "too_large", "too_many_pixels", "too_heavy", "too_much_motion", "too_narrow",
        "print_colors", "cut_off", "damaged", "unusual", "suspicious", "too_slow", "no_memory",
    ] });
    let found = object(&[
        ("what", about(text(), "Such as `script` or `external`.")),
        ("line", json!({ "type": ["integer", "null"] })),
        (
            "text?",
            about(text_or_null(), "For people: what is on that line, if it's short."),
        ),
        ("message", text()),
    ]);
    object(&[
        ("kind", kinds),
        (
            "format?",
            about(text(), "What the file is, such as `heic` with `not_supported`."),
        ),
        ("most?", whole()),
        ("width?", whole()),
        ("height?", whole()),
        ("frames?", whole()),
        ("pixels?", whole()),
        (
            "found?",
            about(list(&found), "What isn't drawing in a drawing, with `suspicious`."),
        ),
    ])
}

fn statuses() -> Json {
    json!({ "type": "string", "enum": PostStatus::ALL.map(PostStatus::as_str) })
}

fn actions() -> Json {
    may(&Action::ALL)
}

fn may(actions: &[Action]) -> Json {
    let names: Vec<_> = actions.iter().map(|action| action.as_str()).collect();
    about(
        list(&json!({ "type": "string", "enum": names })),
        "What the caller may do here.",
    )
}

/// Any value at all.
fn anything(text: &str) -> Json {
    json!({ "description": text })
}

/// The members that an entry and its outline share.
fn entry(with: (&str, Json)) -> Json {
    object(&[
        ("id", text()),
        ("version", about(text(), "Send it back with an edit, and to publish.")),
        ("type", text()),
        ("status", statuses()),
        ("language", text()),
        ("translation_group", about(text(), "Shared by every language version.")),
        ("author", text_or_null()),
        ("published_at", time_or_null()),
        (
            "working_copy",
            about(yes_no(), "Whether this is the working copy, and not only what is live."),
        ),
        ("unpublished_changes", yes_no()),
        ("title", text()),
        ("slug", text()),
        ("parent", text_or_null()),
        ("fields", json!({ "type": "object" })),
        (
            "withheld_fields",
            about(list(&text()), "Fields with a value that can't be sent yet."),
        ),
        (
            "start",
            about(
                text(),
                "How its text begins. Search engines get it when `search_description` is empty.",
            ),
        ),
        ("pictures", pictures_used()),
        ("icons", icons_used()),
        (
            "reminders",
            about(
                list(&object(&[
                    ("element", text()),
                    ("lacks", json!({ "enum": ["name", "description", "words"] })),
                    ("text?", about(text(), "Of words: the example that is still there.")),
                    ("says", about(text(), "What is missing, and what to do about it.")),
                ])),
                "What people who listen to the page would miss, and texts that are still examples. It can be published \
                 anyway.",
            ),
        ),
        ("allowed", actions()),
        with,
    ])
}

fn edits() -> Json {
    let edit = |name: &str, members: &[(&str, Json)]| {
        let mut all = vec![("do", json!({ "const": name }))];
        all.extend(members.iter().cloned());
        object(&all)
    };
    let block = || ("block", about(text(), "The id of an element."));
    let row = || ("row", about(text(), "The place of a row, such as `steps.#k3v9x2m7qa`."));
    let marks = |name: &'static str| (name, list(&refer("Mark")));
    json!({ "oneOf": [
        edit("insert", &[("block", refer("NewElement")), ("at", refer("Place"))]),
        edit("replace_text", &[block(), ("text", text()), marks("marks?")]),
        edit("set_marks", &[block(), marks("marks")]),
        edit("set", &[block(), ("settings", json!({ "type": "object" }))]),
        edit("set_style", &[block(), ("style", refer("Style"))]),
        edit("move", &[block(), ("at", refer("Place"))]),
        edit("duplicate", &[block(), ("as?", about(text(), "The id of the copy. Otherwise it gets one."))]),
        edit("wrap", &[
            ("blocks", about(list(&text()), "Elements that stand next to each other.")),
            ("in", about(refer("NewElement"), "What they are put in, with nothing inside yet.")),
        ]),
        edit("remove", &[block()]),
        edit("set_title", &[("title", text())]),
        edit("set_slug", &[("slug", text())]),
        edit("set_parent", &[("parent", text_or_null())]),
        edit("set_field", &[
            ("field", about(text(), "Its name, or its place inside others: `address.street`, or `steps.#k3v9x2m7qa.text` with the \
                                     `_id` of a row.")),
            ("value", anything("What the field takes. `null` empties it.")),
        ]),
        edit("add_row", &[
            ("row", about(
                json!({ "type": "object" }),
                "The fields of the new row, with `layout` in flexible content and `picture` in a gallery.",
            )),
            ("at", refer("RowPlace")),
        ]),
        edit("move_row", &[row(), ("at", refer("RowPlace"))]),
        edit("duplicate_row", &[row(), ("at?", about(refer("RowPlace"), "Else right after it."))]),
        edit("remove_row", &[row()]),
    ] })
}

/// Every schema, by its name, on a site with these elements.
pub fn schemas(elements: &Elements) -> Json {
    let part = |more: &[(&str, Json)]| {
        let kinds = ["live", "title", "slug", "parent", "field", "order", "block"];
        let mut members = vec![
            ("part", json!({ "type": "string", "enum": kinds })),
            (
                "field?",
                about(
                    text(),
                    "The place of the field or the row. With `order`, of what has the rows.",
                ),
            ),
            ("block?", text()),
            ("what?", about(text(), "Which part of the element.")),
        ];
        members.extend(more.iter().cloned());
        object(&members)
    };
    let mut error = object(&[
        (
            "code",
            json!({ "type": "string", "enum": [
                "signed_out", "not_json", "not_a_file", "not_found", "refused", "overtaken", "read_again", "busy", "taken", "fields", "invalid", "stopped",
                "needs_title", "above_unpublished", "in_trash",
                "too_much", "no_place", "no_room", "disk_full", "paused", "broken", "picture", "font", "failed",
            ] }),
        ),
        (
            "message",
            about(text(), "What is wrong and what to do, for people and AI tools."),
        ),
        ("action?", text()),
        ("reason?", text()),
        (
            "allowed?",
            may(&[
                &Action::ALL[..],
                &Action::PICTURES,
                &Action::MENUS,
                &Action::ICONS,
                &Action::DESIGN,
                &Action::FRONT_PAGE,
                &Action::SEARCH_ENGINES,
            ]
            .concat()),
        ),
        (
            "plugins?",
            about(
                list(&object(&[
                    ("name", text()),
                    (
                        "why",
                        about(
                            json!({ "type": ["string", "null"] }),
                            "In its own words. `null` when it didn't answer.",
                        ),
                    ),
                    (
                        "about",
                        about(
                            json!({ "type": ["string", "null"] }),
                            "The title of an entry in another language that this would change as well, when it's about that one.",
                        ),
                    ),
                ])),
                "The plugins that said no, with `stopped`. Nothing was changed.",
            ),
        ),
        ("free?", about(text(), "An address like it that is free, with `taken`.")),
        (
            "wait?",
            about(
                json!({ "type": "integer" }),
                "How many seconds to wait, with `too_much`, `no_place`, `disk_full` and `paused`.",
            ),
        ),
        (
            "advice?",
            about(
                text(),
                "What to do about it, with `picture`, in the same language as `message`.",
            ),
        ),
        ("picture?", refer("RefusedPicture")),
        (
            "font?",
            about(
                json!({ "type": "string", "enum": ["not_a_font", "collection", "old", "broken", "empty", "too_large"] }),
                "Why a file can't be a font, with `font`.",
            ),
        ),
        ("version?", text()),
        ("clashes?", list(&refer("Clash"))),
        (
            "is_save?",
            about(
                json!({ "type": "boolean" }),
                "Yes when the request had a `save`, or can't be read, and nothing was done.",
            ),
        ),
        (
            "fields?",
            list(&object(&[("field", text()), ("label", text()), ("message", text())])),
        ),
    ]);
    error["description"] = "`refused` has `allowed`, `overtaken` has `clashes`, `fields` has `fields`, and `picture` \
                            has `picture`. What is wrong with an upload is said in the language of the person's \
                            profile, or else in what `accept-language` asks for."
        .into();
    let element = object(&[
        ("id", text()),
        ("type", text()),
        ("version", json!({ "type": "integer" })),
        ("props", json!({ "type": "object" })),
        ("style?", json!({ "type": "object" })),
        (
            "slots?",
            json!({ "type": "object", "additionalProperties": list(&refer("Element")) }),
        ),
    ]);
    let words = list(&object(&[
        (
            "what",
            json!({ "type": "string", "enum": ["same", "removed", "added"] }),
        ),
        ("text", text()),
    ]));
    let address = || {
        let mut shown = object(&[
            ("before", about(text(), "What comes before the website.")),
            ("host", about(text(), "The website, or nothing.")),
            ("after", about(text(), "The rest.")),
            (
                "goes_to",
                about(
                    text_or_null(),
                    "Where a browser really goes, when `host` doesn't look like that.",
                ),
            ),
        ]);
        shown["type"] = json!(["object", "null"]);
        shown
    };
    let links = about(
        list(&object(&[
            ("text", about(text(), "The words it's on.")),
            ("was", about(text_or_null(), "Where it went.")),
            ("now", about(text_or_null(), "Where it goes.")),
            (
                "shown",
                about(
                    object(&[("was", address()), ("now", address())]),
                    "The addresses as text to read, with what can't be seen written out.",
                ),
            ),
        ])),
        "Links that go somewhere else, are new or are gone.",
    );
    let (was, now) = (("was", anything("What it was.")), ("now", anything("What it is.")));
    let mut all = json!({
        "Entry": entry(("content", refer("Page"))),
        "EntryOutline": entry(("outline", list(&object(&[
            ("id", text()),
            ("type", text()),
            ("depth", json!({ "type": "integer" })),
            ("text", about(text(), "The start of its text.")),
            ("length", about(json!({ "type": "integer" }), "How many characters the whole text has.")),
            ("level?", json!({ "type": "integer" })),
            ("missing?", about(yes_no(), "Whether the site has no such element now. What is in it is kept.")),
        ])))),
        "EntryList": object(&[
            ("entries", list(&object(&[
                ("id", text()),
                ("version", text()),
                ("type", text()),
                ("status", statuses()),
                ("language", text()),
                ("translation_group", text()),
                ("author", text_or_null()),
                ("title", text()),
                ("slug", text()),
                ("unpublished_changes", yes_no()),
                ("published_at", time_or_null()),
                ("changed_at", time()),
                ("changed_by", about(
                    json!({ "oneOf": [refer("Actor"), { "type": "null" }] }),
                    "`null` if the caller may not see the history.",
                )),
                ("created_at", time()),
                ("allowed", actions()),
            ]))),
            ("next", about(text_or_null(), "Send it as `after` for the next page. `null` on the last one.")),
            ("previous", about(
                text_or_null(),
                "Send it as `before` for the page before. `null` on the first one.",
            )),
        ]),
        "NewEntry": object(&[
            ("language?", about(text(), "Otherwise the main language of the site.")),
            ("translation_of?", about(text(), "The entry it's a translation of. It starts as a copy of its page.")),
            ("title?", text()),
            ("slug?", about(text(), "Otherwise it's made from the title or the first heading when it's published.")),
            ("parent?", text()),
            ("fields?", json!({ "type": "object" })),
            ("content?", object(&[
                ("format?", json!({ "const": 1 })),
                ("root", list(&refer("NewElement"))),
            ])),
        ]),
        "Page": object(&[("format", json!({ "const": 1 })), ("root", list(&refer("Element")))]),
        "Element": element,
        "NewElement": { "oneOf": elements.schemas() },
        "Mark": object(&[
            ("type", json!({ "type": "string", "enum": ["bold", "italic", "link"] })),
            ("from", about(json!({ "type": "integer" }), "The first character it's on, counted in Unicode code points.")),
            ("to", about(json!({ "type": "integer" }), "The first character after it.")),
            ("href?", about(text(), "Where a link goes.")),
        ]),
        "Place": { "oneOf": [
            object(&[("after", text())]),
            object(&[("before", text())]),
            object(&[("start_of", about(text_or_null(), "An element, or `null` for the page."))]),
            object(&[("end_of", about(text_or_null(), "An element, or `null` for the page."))]),
        ] },
        "RowPlace": about(json!({ "oneOf": [
            object(&[("after", text())]),
            object(&[("before", text())]),
            object(&[("start_of", text())]),
            object(&[("end_of", text())]),
        ] }), "`after` or `before` the place of a row, or the start or end of a list, such as `steps`. A row can move to another \
               list of the same field that has the same fields."),
        "Edits": object(&[
            ("version", about(text(), "The version of the entry that the edits were made on.")),
            ("edits", json!({ "type": "array", "items": refer("Edit"), "minItems": 1, "maxItems": MAX_EDITS })),
            ("save?", refer("Save")),
        ]),
        "Save": about(object(&[
            ("window", about(text(), "A UUID that the window makes up when it opens.")),
            ("number", about(whole(), "Which save of that window it is, from 1. Each is higher than the one before.")),
            ("by_ai?", json!({
                "type": "boolean",
                "description": "Yes when an AI tool in the browser made the change, in the window of this person. Then it's done \
                                by the rules for AI tools, and the history says so.",
            })),
            ("seen", about(object(&[
                ("title?", anything("The title.")),
                ("slug?", anything("The slug.")),
                ("parent?", anything("The parent.")),
                ("fields?", json!({ "type": "object" })),
                ("elements?", json!({ "type": "array", "items": { "type": "object" } })),
            ]), "What that person had on the screen of the parts that this changes, before they changed them. The elements are \
                without what is inside them. Of what is taken away, every element in it is here.")),
        ]), "For a window that somebody writes in. The same save is done once: when it comes again because its answer got \
            lost, it gets the same answer, with the entry as it is now. What others wrote elsewhere in the same text since it was `seen` \
            is kept. `overwritten` has what else differs from what was `seen`."),
        "Edit": edits(),
        "Seen": object(&[("version", about(text(), "The version of the entry that the caller looked at."))]),
        "Change": object(&[("change", about(text(), "The id of a change, from the history."))]),
        "EditedEntry": object(&[
            ("entry", refer("Entry")),
            ("inserted", about(list(&text()), "The ids of the new elements, one for each `insert`, `duplicate` and `wrap`.")),
            ("inserted_rows", about(list(&text()), "The places of the new rows, one for each `add_row` and `duplicate_row`.")),
            ("overwritten", about(
                list(&refer("Clash")),
                "Parts that were changed since that version, and that this changed again. `theirs` is in the \
                 history too. It can be the caller's own change, from another window.",
            )),
            ("changed_by_others", about(list(&part(&[])), "Other parts that others changed since that version.")),
        ]),
        "Clash": part(&[
            ("theirs", anything("What the other one made of it.")),
            ("yours", anything("What the caller made of it, or wants to.")),
            ("by", json!({ "oneOf": [refer("Actor"), { "type": "null" }] })),
            ("at", time_or_null()),
        ]),
        "Actor": object(&[
            ("kind", about(text(), "`user` for a person, and `mcp_client` for an AI tool.")),
            ("user", about(text_or_null(), "The person, or the one an AI tool acts for.")),
            ("tool", about(text_or_null(), "What it was done through, such as `dashboard` or `Claude`.")),
            ("name?", about(text_or_null(), "What the person is called. Only in the answer to a save in the dashboard.")),
        ]),
        "Preview": object(&[
            ("version", text()),
            ("language", text()),
            ("title", about(text(), "Text, not HTML.")),
            ("html", about(text(), "Safe HTML. Each element has its id in `data-block`.")),
            ("css", about(text(), "What the elements on it look like, on top of the design of the site.")),
            ("text", text()),
        ]),
        "History": object(&[("changes", list(&object(&[
            ("change", about(text(), "The id to undo it by.")),
            ("action", about(text_or_null(), "`null` when it followed from a change to another entry.")),
            ("by", refer("Actor")),
            ("at", time()),
            ("version", about(text(), "The version it led to.")),
        ])))]),
        "Comparison": object(&[
            ("from", text()),
            ("to", text()),
            ("status", object(&[("was", statuses()), ("now", statuses())])),
            ("parts", list(&part(&[was.clone(), now.clone()]))),
            ("blocks", list(&object(&[
                was,
                now,
                ("block", text()),
                ("what", text()),
                ("words?", words.clone()),
                ("links?", links.clone()),
            ]))),
        ]),
        "Marks": object(&[
            ("version", about(text(), "The version of the entry that they belong to.")),
            ("marks", list(&object(&[
                ("place", about(
                    text(),
                    "Where it is: `entry` when a tool made all of it, `title`, `slug`, `parent`, `field:` with a name, \
                     or `block:` with the id of an element.",
                )),
                ("by", about(list(&refer("Actor")), "The tools, with who connected them.")),
                ("at", time()),
                ("changes", about(list(&text()), "The ids of the changes in the history.")),
                ("did", about(list(&object(&[
                    ("what", about(text(), "`value`, or as in `Comparison`.")),
                    ("was?", anything("What it was. The whole element when it's gone.")),
                    ("now?", anything("What it is.")),
                    ("words?", about(words, "Only what the tools wrote is `added`, and only what they took out is \
                                             `removed`. Everything is `same` when it isn't known who wrote what.")),
                    ("links?", links),
                    ("at?", refer("Place")),
                    ("withheld?", about(yes_no(), "Whether the values can't be sent yet.")),
                ])), "What the tools did there.")),
                ("inside", about(list(&text()), "The ids of the elements inside it that share its mark.")),
            ]))),
        ]),
        "MarkedPlaces": object(&[
            ("version", about(text(), "The version of the marks that the caller looked at.")),
            ("places", about(
                json!({ "type": ["array", "null"], "items": text() }),
                "The `place` of each mark, or `null` for all of them.",
            )),
        ]),
        "UndoneMarks": object(&[
            ("entry", refer("Entry")),
            ("change", about(text_or_null(), "The undo, to undo in turn. `null` if there was nothing to undo.")),
        ]),
        "UndoneSession": object(&[
            ("entries", about(list(&refer("Entry")), "The entries that changed.")),
            ("from", time()),
            ("to", time()),
            ("gone", about(json!({ "type": "integer" }), "How many entries are deleted for good, and stay so.")),
        ]),
        "Picture": picture(),
        "PictureFile": picture_file(),
        "PictureList": object(&[
            ("pictures", list(&refer("Picture"))),
            ("next", about(text_or_null(), "Send it as `after` for the next page. `null` on the last one.")),
            ("previous", about(
                text_or_null(),
                "Send it as `before` for the page before. `null` on the first one.",
            )),
        ]),
        "PictureDetails": object(&[
            ("picture", refer("Picture")),
            ("used_in", refer("PictureUses")),
            ("earlier", about(list(&object(&[
                ("id", about(text(), "To bring it back by.")),
                ("file", refer("PictureFile")),
                ("replaced_at", time()),
                ("gone_at", about(time(), "When it's deleted, in milliseconds since 1970.")),
            ])), "The files it had before, newest first. Empty for whoever may not replace it.")),
        ]),
        "PictureUses": uses(),
        "PictureSpace": object(&[
            ("used", about(whole(), "How many bytes all pictures take, with their copies, earlier files and the trash.")),
            ("most", about(json!({ "type": ["integer", "null"] }), "How many they may take. `null` without a limit.")),
            ("largest_file", about(whole(), "How many bytes a file can have.")),
            ("largest_video", about(whole(), "The same for a video.")),
            ("formats", list(&formats())),
            ("pictures", about(whole(), "How many there are outside the trash.")),
            ("without_description", whole()),
            ("in_trash", whole()),
        ]),
        "PictureEdit": object(&[
            ("version", about(whole(), "The version of the picture that the caller looked at.")),
            ("name?", text()),
            ("description?", about(text(), "What it shows, for those who can't see it.")),
            ("decorative?", about(yes_no(), "Whether it's only decoration. Then it has no description.")),
            ("caption?", text()),
        ]),
        "EarlierPicture": object(&[("earlier", about(text(), "The id of the earlier file."))]),
        "UploadedPicture": object(&[
            ("picture", refer("Picture")),
            ("already", about(yes_no(), "Whether the site had this file already. Then nothing was added.")),
            ("left_out", about(
                list(&json!({ "type": "string", "enum": ["motion", "fonts", "links", "styles", "parts"] })),
                "What a drawing lost that can change how it looks.",
            )),
        ]),
        "RefusedPicture": refused_picture(),
        "EmptiedTrash": object(&[
            ("deleted", about(whole(), "How many are deleted for good.")),
            ("more", about(yes_no(), "Whether there are more. Then ask again.")),
        ]),
        "Error": object(&[("error", error)]),
        "Unreadable": about(object(&[("message", text())]), "What is answered before anyone looks at who is calling."),
    });
    let [style, properties] = style_schemas();
    all["Style"] = style;
    all["StyleProperties"] = properties;
    for (name, schema) in design::schemas()
        .into_iter()
        .chain(menus::schemas())
        .chain(types::schemas())
        .chain(icons::schemas())
        .chain(fonts::schemas())
        .chain(front_page::schemas())
        .chain(search::schemas())
    {
        all[name] = schema;
    }
    all
}
