//! The elements this version knows, and what each of them holds.
//!
//! An element is data: a type, a version of that type, settings and slots with other elements (record 0005,
//! decision 5). One that isn't in this list, or has a newer version, is kept as it is (decision 16).

use serde_json::{Map, Value as Json, json};

use super::text::Text;
use crate::schema::describe;
use crate::{Error, Id, Result};

pub(super) const HEADING: &str = "core/heading";
pub(super) const PARAGRAPH: &str = "core/paragraph";
pub(super) const LIST: &str = "core/list";
pub(super) const LIST_ITEM: &str = "core/list-item";
pub(super) const QUOTE: &str = "core/quote";
pub(super) const PICTURE: &str = "core/picture";

/// The most characters of the description of a picture, and of what is written under it.
pub const MAX_WORDS: usize = 2_000;
/// How wide a picture is: as the text, or wider.
pub(super) const WIDTHS: &[&str] = &["text", "wide"];

/// The slot for what is inside an element that has one place for it.
pub(super) const DEFAULT_SLOT: &str = "default";

/// A setting besides the text.
#[derive(Debug, Clone, Copy)]
enum Setting {
    /// A whole number between two others.
    Whole(&'static str, u64, u64),
    /// Yes or no. No when nobody says.
    YesNo(&'static str),
    /// The id of a picture in the library.
    Picture(&'static str),
    /// Words without marks. None when nobody writes any.
    Words(&'static str),
    /// One of these. The first when nobody says.
    OneOf(&'static str, &'static [&'static str]),
}

/// What an element type holds, in the version this program writes.
#[derive(Debug)]
pub(super) struct Definition {
    pub name: &'static str,
    pub version: u32,
    /// Whether it has a text with marks.
    pub text: bool,
    settings: &'static [Setting],
    /// The elements that may be in its slot. Empty for no slot.
    inside: &'static [&'static str],
    /// Whether elements this version doesn't know may be there too.
    others_inside: bool,
}

const DEFINITIONS: [Definition; 6] = [
    Definition {
        name: HEADING,
        version: 1,
        text: true,
        settings: &[Setting::Whole("level", 1, 6)],
        inside: &[],
        others_inside: false,
    },
    Definition {
        name: PARAGRAPH,
        version: 1,
        text: true,
        settings: &[],
        inside: &[],
        others_inside: false,
    },
    Definition {
        name: LIST,
        version: 1,
        text: false,
        settings: &[Setting::YesNo("ordered")],
        inside: &[LIST_ITEM],
        others_inside: false,
    },
    Definition {
        name: LIST_ITEM,
        version: 1,
        text: true,
        settings: &[],
        inside: &[LIST],
        others_inside: false,
    },
    Definition {
        name: QUOTE,
        version: 1,
        text: false,
        settings: &[],
        inside: &[PARAGRAPH, LIST],
        others_inside: true,
    },
    Definition {
        name: PICTURE,
        version: 1,
        text: false,
        settings: &[
            Setting::Picture("picture"),
            Setting::Words("description"),
            // Two people can say one of these each, so a description may be there too. It isn't used then.
            Setting::YesNo("decorative"),
            Setting::Words("caption"),
            Setting::OneOf("width", WIDTHS),
        ],
        inside: &[],
        others_inside: false,
    },
];

/// The definition of an element type in the version that a page has, if this program knows it.
pub(super) fn definition(name: &str, version: u32) -> Option<&'static Definition> {
    newest(name).filter(|definition| definition.version == version)
}

/// The definition of an element type in the version this program writes.
pub(super) fn newest(name: &str) -> Option<&'static Definition> {
    DEFINITIONS.iter().find(|definition| definition.name == name)
}

/// The names of the known types, for messages.
pub(super) fn names() -> String {
    let names: Vec<_> = DEFINITIONS
        .iter()
        .map(|definition| format!("`{}`", definition.name))
        .collect();
    names.join(", ")
}

/// A JSON Schema for each known type, as someone sends in a new element of it. The documentation of the API and
/// what AI tools are told about elements come from here.
#[must_use]
pub fn element_schemas() -> Vec<Json> {
    DEFINITIONS.iter().map(Definition::schema).collect()
}

/// Whether an element of the type `name` may be directly inside `parent`, or on the page itself.
///
/// `parent` is `None` for the page. An element this version doesn't know takes anything, because only a
/// newer version knows its rules.
pub(super) fn check_place(name: &str, known: bool, parent: Option<(&str, u32)>) -> Result<()> {
    let rules = parent.and_then(|(parent, version)| definition(parent, version));
    let fits = match rules {
        Some(rules) => rules.inside.contains(&name) || (!known && rules.others_inside),
        None => parent.is_some() || name != LIST_ITEM,
    };
    if fits {
        return Ok(());
    }
    let place = match (parent, rules) {
        (Some((parent, _)), Some(rules)) if rules.inside.is_empty() => {
            format!("nothing can be inside a `{parent}`, so not a `{name}`")
        }
        (Some((parent, _)), Some(rules)) => {
            format!(
                "a `{parent}` holds only `{}`, not a `{name}`",
                rules.inside.join("` and `")
            )
        }
        _ => format!("a `{LIST_ITEM}` can only be in a `{LIST}`"),
    };
    Err(Error::Invalid(place))
}

impl Definition {
    fn schema(&self) -> Json {
        let mut props = Map::new();
        let mut required = Vec::new();
        if self.text {
            props.insert("text".into(), json!({ "type": "string" }));
            let marks = json!({ "type": "array", "items": { "$ref": "#/components/schemas/Mark" } });
            props.insert("marks".into(), marks);
            required.push("text");
        }
        for setting in self.settings {
            match setting {
                Setting::Whole(name, least, most) => {
                    let whole = json!({ "type": "integer", "minimum": least, "maximum": most });
                    props.insert((*name).into(), whole);
                    required.push(name);
                }
                Setting::YesNo(name) => drop(props.insert((*name).into(), json!({ "type": "boolean" }))),
                Setting::Picture(name) => {
                    let about = "The id of a picture in the library.";
                    props.insert((*name).into(), json!({ "type": "string", "description": about }));
                    required.push(name);
                }
                Setting::Words(name) => {
                    props.insert((*name).into(), json!({ "type": "string", "maxLength": MAX_WORDS }));
                }
                Setting::OneOf(name, these) => drop(props.insert((*name).into(), json!({ "enum": these }))),
            }
        }
        let mut schema = json!({
            "type": "object",
            "properties": {
                "type": { "const": self.name },
                "id": { "type": "string", "description": "Leave it out for a new one." },
                "version": { "type": "integer", "description": "Can be left out." },
                "props": {
                    "type": "object", "properties": props, "required": required, "additionalProperties": false,
                },
            },
            "required": if required.is_empty() { vec!["type"] } else { vec!["type", "props"] },
            "additionalProperties": false,
        });
        if !self.inside.is_empty() {
            let about = format!("Holds `{}`.", self.inside.join("` and `"));
            schema["properties"]["slots"] = json!({
                "type": "object",
                "description": about,
                "properties": {
                    DEFAULT_SLOT: { "type": "array", "items": { "$ref": "#/components/schemas/NewElement" } },
                },
                "additionalProperties": false,
            });
        }
        schema
    }

    /// The settings in the form to store.
    pub fn check(&self, mut props: Map<String, Json>) -> Result<Map<String, Json>> {
        for setting in self.settings {
            match *setting {
                Setting::Whole(name, min, max) => {
                    let value = props.get(name).and_then(Json::as_u64);
                    if !value.is_some_and(|value| (min..=max).contains(&value)) {
                        return Err(Error::Invalid(format!(
                            "`{name}` of a `{}` must be a whole number from {min} to {max}, not {}",
                            self.name,
                            props.get(name).map_or_else(|| "missing".into(), short)
                        )));
                    }
                }
                Setting::YesNo(name) => {
                    let value = props.entry(name).or_insert(Json::Bool(false));
                    if !value.is_boolean() {
                        return Err(Error::Invalid(format!(
                            "`{name}` of a `{}` must be true or false, not {}",
                            self.name,
                            describe(value)
                        )));
                    }
                }
                Setting::Picture(name) => {
                    let id = props
                        .get(name)
                        .and_then(Json::as_str)
                        .and_then(|id| id.parse::<Id>().ok());
                    let Some(id) = id else {
                        return Err(Error::Invalid(format!(
                            "`{name}` of a `{}` must be the id of a picture, not {}",
                            self.name,
                            props.get(name).map_or_else(|| "missing".into(), short)
                        )));
                    };
                    props.insert(name.into(), id.to_string().into());
                }
                Setting::Words(name) => {
                    let value = props.entry(name).or_insert_with(|| "".into());
                    let words = value.as_str().map(one_line);
                    *value = words
                        .filter(|words| words.chars().count() <= MAX_WORDS)
                        .ok_or_else(|| {
                            Error::Invalid(format!(
                                "`{name}` of a `{}` must be text of at most {MAX_WORDS} characters",
                                self.name
                            ))
                        })?
                        .into();
                }
                Setting::OneOf(name, these) => {
                    let value = props.entry(name).or_insert_with(|| these[0].into());
                    if !value.as_str().is_some_and(|value| these.contains(&value)) {
                        return Err(Error::Invalid(format!(
                            "`{name}` of a `{}` must be `{}`, not {}",
                            self.name,
                            these.join("` or `"),
                            short(value)
                        )));
                    }
                }
            }
        }
        if let Some(name) = props.keys().find(|name| !self.has(name)) {
            let mut names: Vec<_> = self.setting_names().collect();
            if self.text {
                names.extend(["text", "marks"]);
            }
            let has = if names.is_empty() {
                "It has none".into()
            } else {
                format!("It has `{}`", names.join("`, `"))
            };
            return Err(Error::Invalid(format!(
                "a `{}` has no setting `{}`. {has}",
                self.name,
                name.chars().take(60).collect::<String>()
            )));
        }
        if self.text {
            Text::from_props(&props)?.into_props(&mut props);
        }
        Ok(props)
    }

    fn setting_names(&self) -> impl Iterator<Item = &'static str> {
        self.settings.iter().map(|setting| match *setting {
            Setting::Whole(name, ..)
            | Setting::YesNo(name)
            | Setting::Picture(name)
            | Setting::Words(name)
            | Setting::OneOf(name, _) => name,
        })
    }

    fn has(&self, name: &str) -> bool {
        self.setting_names().any(|own| own == name) || (self.text && matches!(name, "text" | "marks"))
    }
}

/// Words on one line, without letters that no database keeps.
pub(crate) fn one_line(text: &str) -> String {
    text.chars()
        .filter(|letter| *letter != '\0')
        .map(|letter| if letter.is_control() { ' ' } else { letter })
        .collect()
}

/// A value in a message, without letting it fill the message.
fn short(value: &Json) -> String {
    let text: String = value.to_string().chars().take(40).collect();
    format!("`{text}`")
}
