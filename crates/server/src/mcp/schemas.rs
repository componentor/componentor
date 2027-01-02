//! What goes into the tools, as JSON Schema. The parts of a page are the same as in the API, and come from there.

use std::collections::BTreeSet;

use componentor_core::content::PostStatus;
use componentor_core::page::Elements;
use serde_json::{Map, Value as Json, json};

use crate::api;

const THERE: &str = "#/components/schemas/";
const HERE: &str = "#/$defs/";

/// The elements whose settings an AI asks list_elements for when it wants one. The others are in most pages.
const SETTINGS_IN_LIST: [&str; 9] = [
    "core/accordion",
    "core/carousel",
    "core/counter",
    "core/entries",
    "core/formatted",
    "core/logo",
    "core/map",
    "core/menu",
    "core/rows",
];

/// What in a style only a few elements take. list_elements says which, and what it can be.
const STYLES_IN_LIST: [&str; 40] = [
    "backEnd",
    "backFit",
    "backOpacity",
    "backPause",
    "backPicture",
    "backPlays",
    "backPosition",
    "backRepeat",
    "backStart",
    "backVideo",
    "backWidth",
    "backX",
    "backY",
    "bullet",
    "bulletColor",
    "dotColor",
    "dotGap",
    "dotSize",
    "frameColor",
    "frameGap",
    "frameWidth",
    "iconColor",
    "iconSize",
    "imageHeight",
    "insideRoom",
    "opacity",
    "order",
    "overlay",
    "radiusBottomEnd",
    "radiusBottomStart",
    "radiusTopEnd",
    "radiusTopStart",
    "reach",
    "shown",
    "slideGap",
    "titleColor",
    "titleFont",
    "titleRoom",
    "titleSize",
    "titleWeight",
];

/// The members of what goes in. A name that ends in `?` may be left out.
pub fn input(elements: &Elements, members: &[(&str, Json)]) -> Json {
    let mut schema = api::object(members);
    if schema["required"].as_array().is_some_and(Vec::is_empty) {
        schema.as_object_mut().map(|schema| schema.remove("required"));
    }
    let mut parts = api::schemas(elements);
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
    say_once(&mut schema, "", &mut BTreeSet::new());
    schema
}

/// What members with the same name have alike is only said at the first of them.
fn say_once(schema: &mut Json, name: &str, said: &mut BTreeSet<String>) {
    match schema {
        Json::Object(object) => {
            if let Some(Json::String(says)) = object.get("description")
                && !said.insert(format!("{name}: {says}"))
            {
                object.remove("description");
            }
            for (key, value) in object {
                say_once(value, key, said);
            }
        }
        Json::Array(list) => list.iter_mut().for_each(|value| say_once(value, name, said)),
        _ => {}
    }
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
        if SETTINGS_IN_LIST.iter().any(|ty| properties["type"]["const"] == *ty) {
            properties.remove("props");
            continue;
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
    new["description"] = "One that says nothing here about its settings has them in list_elements.".into();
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
    let alike = [
        ("Space", "gap"),
        ("Length", "borderWidth"),
        ("Color", "color"),
        ("Width", "width"),
        ("Radius", "radius"),
    ];
    for (name, first) in alike {
        let properties = &mut parts["StyleProperties"]["properties"];
        let one = properties[first].clone();
        for setting in properties.as_object_mut().into_iter().flat_map(Map::values_mut) {
            if *setting == one {
                *setting = part(name);
            }
        }
        parts[name] = one;
    }
    // What an element takes of these, and what for, is in list_elements.
    let style = &mut parts["Style"];
    for (name, about) in [
        ("motion", "How it moves, such as `{\"seen\": \"fade\"}`."),
        ("named", "One of the named styles for this type, from get_design."),
        ("class", "Names of your own for `css` to find it by."),
        (
            "css",
            "CSS for this element, which is `&`. Of a `core/css`, for the page.",
        ),
        (
            "from",
            "Settings that fill themselves in, such as `{\"text\": \"By {entry.author}\"}`.",
        ),
    ] {
        style["properties"][name] = json!({ "type": ["object", "null"], "description": about });
    }
    for name in ["named", "class", "css"] {
        style["properties"][name]["type"] = json!(["string", "null"]);
    }
    // Both sides at once.
    for name in ["paddingBlock", "paddingInline", "marginBlock", "marginInline"] {
        parts["StyleProperties"]["properties"][name] = json!({ "type": "string" });
    }
    let style = &mut parts["StyleProperties"];
    if let Some(properties) = style["properties"].as_object_mut() {
        properties.retain(|name, _| !STYLES_IN_LIST.contains(&name.as_str()));
    }
    style.as_object_mut().map(|style| style.remove("additionalProperties"));
    style["description"] =
        "`paddingBlock` is `paddingBlockStart` and `paddingBlockEnd` at once, and so on. list_elements has \
                            more for some elements, such as a picture or a video behind a section."
            .into();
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

/// One of the parts that the API has.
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

/// One edit of a content type. What a field can have is in front of an AI already, in `create_content_type`, and a place is said
/// in words.
pub fn type_edit() -> Json {
    const PLACE: &str = "`before`, `after`, `start_of` or `end_of`, with a field: `{\"after\": \"days\"}`. The last two are inside it, \
                         and `null` is the form.";
    let mut edit = api::schemas(&Elements::none())["ContentTypeEdit"].take();
    for one in edit["oneOf"].as_array_mut().into_iter().flatten() {
        let properties = &mut one["properties"];
        if properties["at"].is_object() {
            properties["at"] = if properties["do"]["const"] == "add_field" {
                json!({ "type": "object", "description": PLACE })
            } else {
                json!({ "type": "object" })
            };
        }
        if properties["only_inside"].is_object() {
            properties["only_inside"]["description"] = "No address for its entries: lists still show them.".into();
        }
        if properties["do"]["const"] == "add_field" {
            properties["field"] =
                json!({ "type": "object", "description": "As one of `fields` in create_content_type." });
        }
    }
    edit
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A name that is gone would hide nothing, and nobody would see it.
    #[test]
    fn what_is_asked_for_is_there() {
        let all = api::schemas(&Elements::built_in());
        for name in STYLES_IN_LIST {
            assert!(all["StyleProperties"]["properties"][name].is_object(), "{name}");
        }
        for name in SETTINGS_IN_LIST {
            let mut elements = all["NewElement"]["oneOf"].as_array().unwrap().iter();
            assert!(elements.any(|one| one["properties"]["type"]["const"] == name), "{name}");
        }
    }
}
