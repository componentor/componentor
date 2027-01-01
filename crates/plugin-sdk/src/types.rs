//! Content types that the plugin brings, such as products.
//!
//! ```json
//! "types": {
//!   "product": {
//!     "name": { "en": "Products", "nb": "Produkter" }, "icon": "package", "saves": "save_product",
//!     "fields": [
//!       { "name": "price", "type": "number", "min": 0, "same_in_every_language": true,
//!         "label": { "en": "Price", "nb": "Pris" } }
//!     ],
//!     "sections": [{ "key": "general", "name": { "en": "General", "nb": "Generelt" }, "fields": ["price"] }]
//!   }
//! }
//! ```
//!
//! The site makes the type when the plugin is turned on, and then its entries are like all others: with drafts, history, undo,
//! languages, the API and the tools of an AI. The fields are those that the site has for its own types, and what people read in
//! them can be in several languages. `sections` puts them together on the page where an entry is written.
//!
//! **What the plugin must be sure of goes in tables of its own,** such as a price that somebody pays. For that it has a
//! function in `saves`. The site calls it before something of an entry goes live, changes there or is taken off, with what is
//! live before and after. The function only reads. It answers with what is wrong, which the person sees, or with changes of its
//! tables. The site writes those in the same step as the entry: both, or none of it.
//!
//! ```
//! use componentor_plugin_sdk::tables::{Changes, col, table};
//! use componentor_plugin_sdk::types::{Saved, Saving};
//! use componentor_plugin_sdk::{Error, plugin};
//!
//! fn save_product(saving: Saving) -> Result<Saved, Error> {
//!     let row = table("prices").filter(col("product").is(saving.group.as_str()));
//!     let Some(live) = saving.after.first() else {
//!         return Ok(Changes::new().delete(row).into());
//!     };
//!     let Some(price) = live.fields.get("price").and_then(|price| price.as_i64()) else {
//!         return Ok(Saved::No("Give it a price first.".into()));
//!     };
//!     let is_new = saving.before.is_empty();
//!     Ok(if is_new {
//!         Changes::new().insert("prices", |row| row.set("product", saving.group).set("price", price))
//!     } else {
//!         Changes::new().update(row, |row| row.set("price", price))
//!     }.into())
//! }
//!
//! plugin! { "save_product" => save_product }
//! ```
//!
//! While the plugin is off, people can go on writing drafts, and what is live stays. But nothing of its entries goes live or is
//! taken off, because nobody could tell the plugin.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::tables::Changes;

/// What is live of an entry is about to change.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Saving {
    /// The id that all its languages have in common. It never changes.
    pub group: String,
    /// The name of its type.
    #[serde(rename = "type")]
    pub ty: String,
    /// In each language that is live now. None when it isn't live.
    #[serde(default)]
    pub before: Vec<Live>,
    /// In each language that is live after it. None when it's taken off.
    #[serde(default)]
    pub after: Vec<Live>,
    /// The language of whoever does it, for [`Saved::No`].
    pub language: String,
}

/// An entry in one language.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Live {
    pub id: String,
    pub language: String,
    pub title: String,
    /// The last part of its address.
    pub slug: String,
    /// What it's under, such as another entry.
    pub parent: Option<String>,
    /// In milliseconds since 1970.
    pub published_at: Option<i64>,
    /// The values of its fields, without the page.
    pub fields: Map<String, Value>,
}

/// What the plugin says to it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Saved {
    /// It's fine, and this is written with it. When somebody else has changed the same rows meanwhile, the site asks again.
    Keep(Changes),
    /// It isn't done, and this is why, for the person.
    No(String),
}

impl From<Changes> for Saved {
    fn from(changes: Changes) -> Self {
        Self::Keep(changes)
    }
}
