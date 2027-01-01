//! Elements that a plugin brings for the website builder.
//!
//! Each has a folder in `elements/`, as the site's own have: `element.json`, `template.html`, `style.css` and a file with
//! its texts for each language in `languages/`. `plugin.json` lists the folders, in the order that people see them in the builder:
//!
//! ```json
//! "elements": {
//!   "newest": { "function": "newest" },
//!   "basket": { "function": "basket", "each_visitor": true },
//!   "ribbon": {}
//! }
//! ```
//!
//! An element that shows only what somebody types in the builder needs no function. One with `given` in its `element.json`
//! has a function that gives it what else it shows. The site puts that into the template, so that it's always a text and
//! never HTML.
//!
//! ```
//! use componentor_plugin_sdk::elements::Asked;
//! use componentor_plugin_sdk::{Error, plugin};
//! use serde_json::{Value, json};
//!
//! fn newest(asked: Asked) -> Result<Value, Error> {
//!     let most = asked.number("most").unwrap_or(3);
//!     Ok(json!({ "title": format!("The {most} newest") }))
//! }
//!
//! plugin! { "newest" => newest }
//! ```
//!
//! **The site keeps the answer,** so that a page stays quick. It asks again when something has changed that the function
//! asked for: rows in the plugin's tables, its settings, or what is published. What a function got from another server, from
//! the list of users or from the clock is kept for 5 minutes, or for as many seconds as `keeps` says.
//!
//! With `each_visitor`, nothing is kept, and the function also gets what stands after the `?` in the address. Then no cache
//! can keep the page either, so use it only when visitors must see something of their own.
//!
//! `remembers` is for what stands on many pages, such as how much is in the cart. It gives something of their own only to those whom
//! the plugin [remembers](crate::addresses::Answer::remember). Everybody else gets the same, which is kept, and so is their page.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::hooks::Entry;

/// An element, as somebody has set it up on a page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Element {
    /// Such as `garden-notes/newest`.
    #[serde(rename = "type")]
    pub ty: String,
    /// What somebody has chosen for it in the builder.
    #[serde(default)]
    pub props: Map<String, Value>,
}

/// What the function of an element gets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Asked {
    pub element: Element,
    /// The language of the page, such as `en`.
    pub language: String,
    /// What it's on. Not in the builder's example.
    pub entry: Option<Entry>,
    /// What stands after the `?` in the address. Only with `each_visitor`.
    #[serde(default)]
    pub query: BTreeMap<String, String>,
    /// Whose page it is, when the plugin [remembers](crate::addresses::Answer::remember) this visitor: the same as
    /// [`Came::key`](crate::addresses::Came::key). Only with `each_visitor` or `remembers`.
    #[serde(default)]
    pub key: Option<String>,
}

impl Asked {
    /// What somebody has chosen, if it's a text.
    #[must_use]
    pub fn text(&self, name: &str) -> Option<&str> {
        self.element.props.get(name)?.as_str()
    }

    #[must_use]
    pub fn number(&self, name: &str) -> Option<i64> {
        let value = self.element.props.get(name)?;
        value.as_i64().or_else(|| value.as_str()?.parse().ok())
    }

    #[must_use]
    pub fn is_on(&self, name: &str) -> bool {
        self.element.props.get(name) == Some(&Value::Bool(true))
    }
}
