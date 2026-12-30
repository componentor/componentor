//! The kinds of field as people choose between them. Some are one type with a setting, such as a text of one line and one of
//! several, because people see two different things.

use serde::Serialize;
use serde_json::{Map, Value as Json, json};

use super::super::visit::Visit;

/// The name of a kind, its icon, and what a new one is.
type Made = (&'static str, &'static str, &'static str);

/// The kinds, in groups with a name of their own.
const KINDS: [(&str, &[Made]); 5] = [
    (
        "write",
        &[
            ("text", "field-text", r#"{"type":"text","multiline":null}"#),
            ("lines", "field-lines", r#"{"type":"text","multiline":true}"#),
            ("rich", "bold", r#"{"type":"rich_text"}"#),
            ("number", "field-number", r#"{"type":"number"}"#),
            ("date", "field-date", r#"{"type":"date","time":null}"#),
            ("moment", "log", r#"{"type":"date","time":true}"#),
            ("link", "link", r#"{"type":"link"}"#),
            ("color", "design", r#"{"type":"color"}"#),
        ],
    ),
    (
        "choose",
        &[
            ("one", "field-one", r#"{"type":"select","multiple":null}"#),
            ("several", "field-several", r#"{"type":"select","multiple":true}"#),
            ("yes", "field-yes", r#"{"type":"true_false"}"#),
        ],
    ),
    (
        "hold",
        &[
            ("list", "field-list", r#"{"type":"repeater"}"#),
            ("group", "field-group", r#"{"type":"group"}"#),
            ("mixed", "field-mixed", r#"{"type":"flexible_content"}"#),
        ],
    ),
    (
        "media",
        &[
            ("image", "media", r#"{"type":"image"}"#),
            ("gallery", "album", r#"{"type":"gallery"}"#),
            ("file", "field-file", r#"{"type":"file"}"#),
        ],
    ),
    (
        "point",
        &[
            ("entries", "posts", r#"{"type":"relation","to":"posts"}"#),
            ("people", "users", r#"{"type":"relation","to":"users"}"#),
            ("terms", "field-tag", r#"{"type":"relation","to":"terms"}"#),
        ],
    ),
];

/// A kind, for the page.
#[derive(Debug, Clone, Serialize)]
pub struct Kind {
    pub id: &'static str,
    pub icon: &'static str,
    pub name: String,
    /// What it's for, when its name doesn't say enough.
    help: Option<String>,
    /// What a new one is, as JSON.
    new: String,
    /// Whether somebody can choose it now. A field can still be one that they can't, such as one that an AI tool made.
    pub is_offered: bool,
}

impl Kind {
    /// What a field gets when it becomes this one: everything but its name.
    pub fn settings(&self) -> String {
        let mut new: Json = serde_json::from_str(&self.new).unwrap_or_else(|_| json!({}));
        new.as_object_mut().map(|new| new.remove("label"));
        new.to_string()
    }
}

#[derive(Debug, Serialize)]
pub struct Group {
    name: String,
    pub kinds: Vec<Kind>,
}

/// Every kind in its group. `has_terms` says whether the site has something to choose in a field for terms: nobody can make them
/// in the dashboard yet, so on most sites such a field would always be empty. The library only takes pictures yet, so
/// nobody is offered a field for another file.
pub fn all(visit: &Visit, has_terms: bool) -> laravel::Result<Vec<Group>> {
    let group = |(group, kinds): &(&str, &[Made])| {
        let kind = |(id, icon, new): &Made| {
            let name = visit.text(&format!("kind-{id}"))?;
            let mut new: Json = serde_json::from_str(new)?;
            new["label"] = name.clone().into();
            Ok(Kind {
                id,
                icon,
                name,
                help: visit.text(&format!("kind-{id}-help")).ok(),
                new: new.to_string(),
                is_offered: match *id {
                    "file" => false,
                    "terms" => has_terms,
                    _ => true,
                },
            })
        };
        Ok(Group {
            name: visit.text(&format!("kinds-{group}"))?,
            kinds: kinds.iter().map(kind).collect::<laravel::Result<_>>()?,
        })
    };
    KINDS.iter().map(group).collect()
}

/// Which kind a definition is, with its icon. `None` for one that people don't choose, such as from a newer version.
pub fn of(row: &Map<String, Json>) -> Option<(&'static str, &'static str)> {
    let ty = row.get("type")?;
    let mut kinds = KINDS.iter().flat_map(|(_, kinds)| kinds.iter());
    let same = |json: &Json, key: &str| json.get(key).unwrap_or(&Json::Null) == row.get(key).unwrap_or(&Json::Null);
    kinds.find_map(|(id, icon, new)| {
        let new: Json = serde_json::from_str(new).unwrap_or_else(|_| json!({}));
        let is_it = new["type"] == *ty
            && match ty.as_str() {
                Some("text") => same(&new, "multiline"),
                Some("date") => same(&new, "time"),
                Some("select") => same(&new, "multiple"),
                Some("relation") => same(&new, "to"),
                _ => true,
            };
        is_it.then_some((*id, *icon))
    })
}

#[cfg(test)]
mod tests {
    use componentor_core::schema::TYPES;
    use serde_json::json;

    use super::{KINDS, of};

    /// Every type is one, but the page, which every entry has without a field.
    #[test]
    fn every_type_is_a_kind() {
        let kinds: Vec<_> = KINDS.iter().flat_map(|(_, kinds)| kinds.iter()).collect();
        for ty in TYPES.into_iter().filter(|ty| *ty != "page") {
            assert!(
                kinds
                    .iter()
                    .any(|(.., new)| new.contains(&format!("\"type\":\"{ty}\""))),
                "{ty}"
            );
        }
        for (id, _, new) in kinds {
            let new: serde_json::Value = serde_json::from_str(new).unwrap();
            assert_eq!(of(new.as_object().unwrap()).unwrap().0, *id);
        }
        assert!(of(json!({ "type": "page" }).as_object().unwrap()).is_none());
    }
}
