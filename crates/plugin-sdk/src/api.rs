//! Resources of the plugin's own in the site's API, under `/api/v1/plugins/<plugin>/`.
//!
//! ```json
//! "api": {
//!   "products": { "reads": "read_products", "changes": "change_products", "needs": "edit_posts" }
//! }
//! ```
//!
//! The site finds out who is calling, as for the rest of its API, and whether they have the right in `needs`. `reads` is called for
//! `GET`, and can change nothing. `changes` is called for `POST`, `PUT`, `PATCH` and `DELETE`. Without it, nobody can change
//! anything. What stands after the name of the resource is up to the plugin, such as `products/<id>/variations`.
//!
//! With `"open": true` in place of `needs`, a resource is for everybody, such as a cart that a shop window on another website shows.
//! Then the function knows nothing about who is calling. With the permission `remember-visitors`, it gets a [key](Asked::key) that
//! stands for them, and [`Answer::remember`] gives them the token that they send the next time, in the header `visitor-token`.
//!
//! ```
//! use componentor_plugin_sdk::api::{Answer, Asked};
//! use componentor_plugin_sdk::{Error, plugin};
//! use serde_json::json;
//!
//! fn read_products(asked: Asked) -> Result<Answer, Error> {
//!     Ok(match asked.at().as_slice() {
//!         [] => Answer::list(json!([]), 0, asked.page()),
//!         [id] => Answer::fine(json!({ "id": id })),
//!         _ => Answer::nothing_there(),
//!     })
//! }
//!
//! plugin! { "read_products" => read_products }
//! ```

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// So many in a list, when nobody says how many.
const USUALLY: u32 = 10;
/// And so many at most.
const MOST: u32 = 100;

/// What came to a resource.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Asked {
    /// `GET`, `POST`, `PUT`, `PATCH` or `DELETE`.
    pub method: String,
    /// Its name in `plugin.json`.
    pub resource: String,
    /// The parts of the address after it.
    #[serde(default)]
    pub path: Vec<String>,
    /// What stands after the `?`.
    #[serde(default)]
    pub query: BTreeMap<String, String>,
    /// What was sent, or `null`.
    #[serde(default)]
    pub body: Value,
    /// A program calls that somebody has connected, and not a person in the dashboard. Some things always take a person, such as to
    /// pay money back.
    #[serde(default)]
    pub is_program: bool,
    /// Stands for the visitor, in a resource that is `open` and with the permission `remember-visitors`. It's the same for
    /// everybody who sends the same `visitor-token`, and a new one otherwise.
    #[serde(default)]
    pub key: Option<String>,
    /// Of whoever is calling, for what is wrong.
    pub language: String,
}

/// Which part of a list somebody wants, by `page` and `per_page` in the address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Page {
    /// The first one is 1.
    pub number: u32,
    pub size: u32,
}

impl Page {
    /// How many come before it.
    #[must_use]
    pub const fn skips(self) -> u32 {
        (self.number - 1).saturating_mul(self.size)
    }
}

impl Asked {
    /// The parts of the address after the name of the resource.
    #[must_use]
    pub fn at(&self) -> Vec<&str> {
        self.path.iter().map(String::as_str).collect()
    }

    #[must_use]
    pub fn page(&self) -> Page {
        let number = |name: &str| self.query.get(name).and_then(|text| text.parse::<u32>().ok());
        Page {
            number: number("page").unwrap_or(1).max(1),
            size: number("per_page").unwrap_or(USUALLY).clamp(1, MOST),
        }
    }
}

/// What the caller gets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    /// The status of HTTP: 200 to 299, or 400 to 499.
    pub status: u16,
    #[serde(default)]
    pub body: Value,
    /// Of a list: how many there are in all, and on how many pages. The headers `x-total` and `x-total-pages` say it.
    #[serde(default)]
    pub total: Option<(u64, u64)>,
    /// Give the visitor the `visitor-token` that they are known by, in the header with that name.
    #[serde(default)]
    pub remember: bool,
}

impl Answer {
    #[must_use]
    pub const fn new(status: u16, body: Value) -> Self {
        Self {
            status,
            body,
            total: None,
            remember: false,
        }
    }

    /// Know this visitor again, by [`Asked::key`]. Only in a resource that is `open`, with the permission `remember-visitors`.
    #[must_use]
    pub fn remember(self) -> Self {
        Self { remember: true, ..self }
    }

    #[must_use]
    pub const fn fine(body: Value) -> Self {
        Self::new(200, body)
    }

    #[must_use]
    pub const fn made(body: Value) -> Self {
        Self::new(201, body)
    }

    /// One page of a list that has `all` in it.
    #[must_use]
    pub fn list(body: Value, all: u64, page: Page) -> Self {
        Self {
            total: Some((all, all.div_ceil(u64::from(page.size)))),
            ..Self::fine(body)
        }
    }

    /// Something that was sent is wrong. `code` is for programs, and `message` for people.
    #[must_use]
    pub fn wrong(status: u16, code: &str, message: impl Into<String>) -> Self {
        let error = json!({ "code": code, "message": message.into() });
        Self::new(status, json!({ "error": error }))
    }

    #[must_use]
    pub fn nothing_there() -> Self {
        Self::wrong(404, "not_found", "it doesn't exist, or you may not see it")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_has_pages() {
        let asked = |query: &[(&str, &str)]| Asked {
            query: query
                .iter()
                .map(|(name, value)| (String::from(*name), String::from(*value)))
                .collect(),
            ..Asked::default()
        };
        assert_eq!(asked(&[]).page(), Page { number: 1, size: 10 });
        let third = asked(&[("page", "3"), ("per_page", "500")]).page();
        assert_eq!((third.skips(), third.size), (200, 100));
        assert_eq!(
            asked(&[("page", "0"), ("per_page", "0")]).page(),
            Page { number: 1, size: 1 }
        );
        assert_eq!(Answer::list(json!([]), 201, third).total, Some((201, 3)));
    }
}
