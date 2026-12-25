//! Where a field group applies.

use std::fmt;

use serde_json::{Value as Json, json};

use crate::{Error, Result};

/// One kind of entry that a field group or taxonomy is for. More kinds, such as menu items and options
/// pages, come with the things they name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Location {
    /// The posts of a post type.
    PostType(String),
    /// The terms of a taxonomy.
    Taxonomy(String),
    /// The site's users.
    Users,
}

impl Location {
    /// Read a location, such as `{"post_type": "recipe"}`, `{"taxonomy": "category"}` or
    /// `{"users": true}`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when it's none of them.
    pub fn from_json(json: &Json) -> Result<Self> {
        let known = json.as_object().filter(|object| object.len() == 1).and_then(|object| {
            let (key, value) = object.iter().next()?;
            match (key.as_str(), value) {
                ("post_type", Json::String(name)) if !name.is_empty() => Some(Self::PostType(name.clone())),
                ("taxonomy", Json::String(name)) if !name.is_empty() => Some(Self::Taxonomy(name.clone())),
                ("users", Json::Bool(true)) => Some(Self::Users),
                _ => None,
            }
        });
        known.ok_or_else(|| {
            Error::Invalid(format!(
                "{json} is not a location. Use {{\"post_type\": \"…\"}}, {{\"taxonomy\": \"…\"}} or {{\"users\": true}}"
            ))
        })
    }

    /// Read a list of locations.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when it isn't a list, or one of them isn't a location.
    pub fn list(json: &Json) -> Result<Vec<Self>> {
        let list = json
            .as_array()
            .ok_or_else(|| Error::Invalid("the locations must be a list".into()))?;
        list.iter().map(Self::from_json).collect()
    }

    /// The form that [`from_json`](Self::from_json) reads.
    #[must_use]
    pub fn to_json(&self) -> Json {
        match self {
            Self::PostType(name) => json!({ "post_type": name }),
            Self::Taxonomy(name) => json!({ "taxonomy": name }),
            Self::Users => json!({ "users": true }),
        }
    }
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PostType(name) => write!(f, "the post type `{name}`"),
            Self::Taxonomy(name) => write!(f, "the taxonomy `{name}`"),
            Self::Users => f.write_str("users"),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::Location;

    #[test]
    fn locations_round_trip() {
        let all = json!([{ "post_type": "recipe" }, { "taxonomy": "category" }, { "users": true }]);
        let read = Location::list(&all).unwrap();
        assert_eq!(read[0], Location::PostType("recipe".into()));
        assert_eq!(json!(read.iter().map(Location::to_json).collect::<Vec<_>>()), all);
    }

    #[test]
    fn anything_else_is_refused() {
        for bad in [
            json!(null),
            json!("recipe"),
            json!({}),
            json!({ "post_type": "" }),
            json!({ "post_type": 1 }),
            json!({ "users": false }),
            json!({ "template": "wide" }),
            json!({ "post_type": "recipe", "taxonomy": "category" }),
        ] {
            assert!(Location::from_json(&bad).is_err(), "{bad}");
        }
        assert!(Location::list(&json!({ "users": true })).is_err());
    }
}
