//! What goes into the tools, as JSON Schema. The parts of a page are the same as in the API, and come from there.

use std::collections::BTreeSet;

use componentor_core::content::PostStatus;
use componentor_core::page::Elements;
use componentor_core::schema::TYPES;
use serde_json::{Map, Value as Json, json};

use crate::api;

const THERE: &str = "#/components/schemas/";
const HERE: &str = "#/$defs/";

/// The members of what goes in. A name that ends in `?` may be left out.
pub fn input(elements: &Elements, members: &[(&str, Json)]) -> Json {
    let mut schema = api::object(members);
    if schema["required"].as_array().is_some_and(Vec::is_empty) {
        schema.as_object_mut().map(|schema| schema.remove("required"));
    }
    let mut parts = api::schemas(elements);
    parts["NewField"] = field();
    // There are many, so their names are asked for.
    parts["Icon"] = text("From get_icons: the name of a built-in one, or an id.");
    parts["MenuItemEdit"]["properties"]["icon"] =
        json!({ "type": ["string", "null"], "description": "From get_icons: the name of a built-in one, or an id." });
    parts["Inside"] = json!({ "type": "array", "items": part("NewElement") });
    parts["Marks"] = json!({ "type": "array", "items": part("Mark") });
    shorten(&mut parts);
    let mut found = Map::new();
    let mut waiting = Vec::new();
    move_refs(&mut schema, &mut waiting);
    while let Some(name) = waiting.pop() {
        if found.contains_key(&name) {
            continue;
        }
        let mut part = parts[&name].take();
        move_refs(&mut part, &mut waiting);
        found.insert(name, part);
    }
    if !found.is_empty() {
        schema["$defs"] = found.into();
    }
    schema
}

/// What an AI is told about the elements is in front of it in every conversation, so it's only what it can't do without.
/// Which version an element has is the site's business, and an element that doesn't take a style says which it takes.
/// What several of them have alike is said once.
fn shorten(parts: &mut Json) {
    let mut link = None;
    for element in parts["NewElement"]["oneOf"].as_array_mut().into_iter().flatten() {
        let Some(properties) = element["properties"].as_object_mut() else {
            continue;
        };
        for name in ["version", "id", "style"] {
            properties.remove(name);
        }
        if let Some(slots) = properties.get_mut("slots") {
            *slots = match slots["description"].take() {
                // An element that says nothing here takes any that can be on a page.
                Json::String(says) if says.contains('`') => {
                    json!({ "$ref": part("Slots")["$ref"], "description": says })
                }
                _ => part("Slots"),
            };
        }
        let Some(props) = properties.get_mut("props") else {
            continue;
        };
        if props["required"].as_array().is_some_and(Vec::is_empty) {
            props.as_object_mut().map(|props| props.remove("required"));
        }
        // The core says so itself when there is no such setting, and which there are.
        props.as_object_mut().map(|props| props.remove("additionalProperties"));
        let Some(settings) = props["properties"].as_object_mut() else {
            continue;
        };
        if settings.is_empty() {
            properties.remove("props");
            continue;
        }
        for (name, setting) in settings {
            match name.as_str() {
                "icon" => *setting = part("Icon"),
                "marks" => *setting = part("Marks"),
                "link" => {
                    let first = link.get_or_insert_with(|| setting.clone());
                    if first == setting {
                        *setting = part("Link");
                    }
                }
                _ => {}
            }
        }
    }
    let new = &mut parts["NewElement"];
    for element in new["oneOf"].as_array_mut().into_iter().flatten() {
        let needs_type_only = element["required"] == json!(["type"]);
        if let Some(element) = element.as_object_mut() {
            element.remove("type");
            // The core says so itself too when an element has something that there isn't.
            element.remove("additionalProperties");
            if needs_type_only {
                element.remove("required");
            }
        }
    }
    new["type"] = "object".into();
    new["properties"] = json!({ "id": { "type": "string" }, "style": part("Style") });
    new["required"] = json!(["type"]);
    if let Some(link) = link {
        parts["Link"] = link;
    }
    parts["Slots"] = json!({
        "type": "object",
        "description": "Any element that can be on a page, if nothing else is said.",
        "properties": { "default": part("Inside") },
        "additionalProperties": false,
    });
    for (name, first) in [("Space", "gap"), ("Length", "borderWidth"), ("Color", "color")] {
        let properties = &mut parts["StyleProperties"]["properties"];
        let one = properties[first].clone();
        for setting in properties.as_object_mut().into_iter().flat_map(Map::values_mut) {
            if *setting == one {
                *setting = part(name);
            }
        }
        parts[name] = one;
    }
    // Both sides at once.
    for name in ["paddingBlock", "paddingInline", "marginBlock", "marginInline"] {
        parts["StyleProperties"]["properties"][name] = json!({ "type": "string" });
    }
    parts["StyleProperties"]["description"] =
        "`paddingBlock` is `paddingBlockStart` and `paddingBlockEnd` at once, and so on.".into();
    parts["Block"] = text("The id of an element.");
    parts["Edit"]["type"] = "object".into();
    for edit in parts["Edit"]["oneOf"].as_array_mut().into_iter().flatten() {
        edit.as_object_mut().map(|edit| edit.remove("type"));
        if edit["properties"]["block"]["type"] == "string" {
            edit["properties"]["block"] = part("Block");
        }
        if !edit["properties"]["marks"].is_null() {
            edit["properties"]["marks"] = part("Marks");
        }
    }
}

/// One of the parts that the API has, or `NewField`.
pub fn part(name: &str) -> Json {
    json!({ "$ref": format!("{THERE}{name}") })
}

pub fn text(about: &str) -> Json {
    json!({ "type": "string", "description": about })
}

pub fn yes_no(about: &str) -> Json {
    json!({ "type": "boolean", "description": about })
}

pub fn status(about: &str) -> Json {
    json!({ "type": "string", "enum": PostStatus::ALL.map(PostStatus::as_str), "description": about })
}

/// The members of one of the API's own objects.
pub fn members_of(name: &str) -> Vec<(String, Json)> {
    let schema = api::schemas(&Elements::none())[name].take();
    let required: BTreeSet<&str> = schema["required"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Json::as_str)
        .collect();
    let properties = schema["properties"].as_object().cloned().unwrap_or_default();
    properties
        .into_iter()
        .map(|(name, schema)| {
            let name = if required.contains(name.as_str()) {
                name
            } else {
                format!("{name}?")
            };
            (name, schema)
        })
        .collect()
}

/// Make every reference lead to a part inside the same schema, and note which.
fn move_refs(schema: &mut Json, found: &mut Vec<String>) {
    match schema {
        Json::Object(object) => {
            for (key, value) in object {
                match value {
                    Json::String(to) if key == "$ref" => {
                        if let Some(name) = to.strip_prefix(THERE).map(str::to_owned) {
                            *to = format!("{HERE}{name}");
                            found.push(name);
                        }
                    }
                    value => move_refs(value, found),
                }
            }
        }
        Json::Array(list) => list.iter_mut().for_each(|value| move_refs(value, found)),
        _ => {}
    }
}

/// A field of a new content type.
fn field() -> Json {
    let types: Vec<_> = TYPES.into_iter().filter(|name| *name != "page").collect();
    let number = |about: &str| json!({ "type": "number", "description": about });
    let fields = || json!({ "type": "array", "items": part("NewField") });
    api::object(&[
        (
            "name",
            text("Lowercase letters, digits and underscores, starting with a letter."),
        ),
        ("type", json!({ "type": "string", "enum": types })),
        ("label?", text("What people see.")),
        ("help?", text("What to fill in.")),
        ("required?", yes_no("Whether an entry needs it before it's published.")),
        (
            "default?",
            json!({ "description": "The value of a new entry, for a simple type." }),
        ),
        ("same_in_every_language?", yes_no("Such as a price.")),
        (
            "show_when?",
            api::object(&[
                ("field", text("Another field next to it.")),
                (
                    "is",
                    json!({ "type": "array", "description": "The values that show this one." }),
                ),
            ]),
        ),
        ("multiline?", yes_no("For `text`.")),
        (
            "max_length?",
            json!({ "type": "integer", "description": "For `text`." }),
        ),
        ("whole?", yes_no("For `number`: no decimals.")),
        (
            "min?",
            number("For `number`, and the fewest rows of `repeater` and `flexible_content`."),
        ),
        ("max?", number("The same, for the most. Also for `relation`.")),
        ("time?", yes_no("For `date`: with a time.")),
        ("multiple?", yes_no("For `select` and `relation`.")),
        (
            "choices?",
            json!({
                "type": "array", "description": "For `select`, which needs it.",
                "items": api::object(&[("value", json!({ "type": "string" })), ("label?", json!({ "type": "string" }))]),
            }),
        ),
        (
            "to?",
            json!({ "type": "string", "enum": ["posts", "terms", "users"], "description": "For `relation`, which needs it." }),
        ),
        (
            "only?",
            json!({
                "type": "array", "items": { "type": "string" },
                "description": "For `relation`: the content types or taxonomies it can lead to.",
            }),
        ),
        ("fields?", {
            let mut fields = fields();
            fields["description"] = "For `group` and `repeater`, which need it.".into();
            fields
        }),
        (
            "layouts?",
            json!({
                "type": "array", "description": "For `flexible_content`, which needs it: the kinds of rows.",
                "items": api::object(&[("name", json!({ "type": "string" })), ("label?", json!({ "type": "string" })), ("fields?", fields())]),
            }),
        ),
    ])
}
