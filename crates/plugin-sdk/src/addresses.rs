//! Addresses of the plugin's own, under `/p/<plugin>/`.
//!
//! ```json
//! "addresses": {
//!   "send": { "function": "send", "takes": "form" },
//!   "reports": { "function": "reports", "takes": "call" }
//! }
//! ```
//!
//! - **`form`** is for a form in one of the plugin's elements: `<form to="send">` in its template. The site takes it only
//!   from its own pages, and tells the function which element it came from, with everything inside it, as it's published.
//!   So a visitor can't change what the form asks for.
//! - **`call`** is for other servers, such as a supplier that says what became of something. Everybody can send anything
//!   there, so check a [signature](crate::signatures) or a secret first.
//!
//! An address can also be a whole page, made of elements. The site shows it in its own look, in the language after `?language=`, or
//! else in its main one:
//!
//! ```json
//! "addresses": {
//!   "cart": { "title": { "en": "Cart", "nb": "Handlekurv" }, "page": [{ "type": "shop/cart" }] }
//! }
//! ```
//!
//! With the permission `remember-visitors`, a plugin can know somebody again who has done something with it. Each visitor has a
//! [key](Came::key), and the site keeps the cookie that belongs to it: only when the answer to a form asks for that with
//! [`Answer::remember`], and never for another plugin. So nobody gets a cookie by only looking at pages.
//!
//! The function never gets a cookie or a password, and gets who is signed in only with the permission `read-visitor`. It
//! answers with a [page](Answer::page) in the look of the site, with JSON, a text, or by sending the visitor to another
//! page. It can't answer with HTML of its own.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::hooks::Entry;

/// What came to an address.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Came {
    /// `GET` or `POST`. A form always comes with `POST`.
    pub method: String,
    /// The language of the page that the form is on, or the one that the visitor's browser prefers.
    pub language: String,
    /// What stands after the `?` in the address.
    #[serde(default)]
    pub query: BTreeMap<String, String>,
    /// What somebody has filled in, by the name of the field. A name can have several values.
    #[serde(default)]
    pub fields: BTreeMap<String, Vec<String>>,
    /// Where the form is.
    pub from: Option<From>,
    /// The body of a call, as it was sent.
    #[serde(default)]
    pub body: String,
    /// Of a call: `content-type`, and the headers that `plugin.json` names for this address. In small letters.
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    /// Who is signed in on the site, if somebody is and the plugin may know.
    pub visitor: Option<Visitor>,
    /// Stands for this visitor, with the permission `remember-visitors`: 64 letters and digits that nobody can guess. It's a new
    /// one until an [answer](Answer::remember) asks the site to remember them.
    #[serde(default)]
    pub key: Option<String>,
}

/// The element with the form, as everybody can see it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct From {
    /// What the form was on: a page, or the entry that it was beside in a list. `None` when it's in the header or the footer of a
    /// page that isn't about an entry, such as the list of the newest posts.
    pub entry: Option<Entry>,
    /// The title of that. Of the site when it's no entry.
    pub title: String,
    /// Where that page is on the site, as [`Answer::redirect`] takes it, such as `/contact`.
    #[serde(default)]
    pub address: String,
    pub element: Inside,
}

/// An element with everything inside it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Inside {
    /// The same for as long as it's on the page.
    pub id: String,
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(default)]
    pub props: Map<String, Value>,
    #[serde(default)]
    pub inside: Vec<Inside>,
}

impl Inside {
    /// What somebody has written there in the builder, if it's a text.
    #[must_use]
    pub fn text(&self, name: &str) -> &str {
        self.props.get(name).and_then(Value::as_str).unwrap_or_default()
    }

    #[must_use]
    pub fn is_on(&self, name: &str) -> bool {
        self.props.get(name) == Some(&Value::Bool(true))
    }

    /// Every element in this one, in the order of the page, however deep it is.
    #[must_use]
    pub fn all(&self) -> Vec<&Self> {
        let mut all = Vec::new();
        for one in &self.inside {
            all.push(one);
            all.extend(one.all());
        }
        all
    }
}

/// Somebody who is signed in on the site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Visitor {
    pub id: String,
    pub name: String,
    pub email: String,
}

impl Came {
    /// The first value of a field.
    #[must_use]
    pub fn field(&self, name: &str) -> &str {
        self.fields
            .get(name)
            .and_then(|all| all.first())
            .map_or("", String::as_str)
    }
}

/// What a visitor or another server gets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    /// The status of HTTP.
    #[serde(default = "fine")]
    pub status: u16,
    /// Whether the visitor has the same [key](Came::key) the next time, for the next 14 days.
    #[serde(default)]
    pub remember: bool,
    #[serde(flatten)]
    pub what: What,
}

const fn fine() -> u16 {
    200
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    /// A small page in the look of the site.
    Page(Page),
    /// Only a text, not HTML.
    Text(String),
    Json(Value),
    /// Another page: one of this site, such as `/thanks`, or `https://` and a host that the plugin has `network:` for.
    Redirect(String),
}

/// A small page. All of it is text.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page {
    pub title: String,
    /// Paragraphs.
    #[serde(default)]
    pub text: Vec<String>,
    /// A list below them, such as what must be filled in.
    #[serde(default)]
    pub list: Vec<String>,
}

impl Answer {
    #[must_use]
    pub const fn new(status: u16, what: What) -> Self {
        Self {
            status,
            remember: false,
            what,
        }
    }

    /// Know this visitor again, by [`Came::key`]. Only with the permission `remember-visitors`, and only after a form.
    #[must_use]
    pub fn remember(self) -> Self {
        Self { remember: true, ..self }
    }

    #[must_use]
    pub fn page(title: impl Into<String>, text: impl Into<String>) -> Self {
        let page = Page {
            title: title.into(),
            text: vec![text.into()],
            list: Vec::new(),
        };
        Self::new(200, What::Page(page))
    }

    #[must_use]
    pub fn text(status: u16, text: impl Into<String>) -> Self {
        Self::new(status, What::Text(text.into()))
    }

    /// Send the visitor on. After a form, only to a page of the site: `/thank-you`. After a call, also to a host that the
    /// plugin may speak with.
    #[must_use]
    pub fn redirect(to: impl Into<String>) -> Self {
        Self::new(303, What::Redirect(to.into()))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn an_answer_is_one_thing() {
        let read = |json: Value| serde_json::from_value::<Answer>(json);
        assert_eq!(read(json!({ "text": "hi" })).unwrap(), Answer::text(200, "hi"));
        assert_eq!(
            read(json!({ "status": 303, "redirect": "/a" })).unwrap(),
            Answer::redirect("/a")
        );
        assert!(read(json!({ "html": "<b>" })).is_err());
        let page = serde_json::to_value(Answer::page("Thanks", "Bye")).unwrap();
        assert_eq!(page["page"]["text"], json!(["Bye"]));
    }

    #[test]
    fn everything_inside_is_found_in_order() {
        let one = |id: &str, inside| Inside {
            id: id.into(),
            inside,
            ..Inside::default()
        };
        let form = one("a", vec![one("b", vec![one("c", vec![])]), one("d", vec![])]);
        let ids: Vec<_> = form.all().into_iter().map(|one| one.id.as_str()).collect();
        assert_eq!(ids, ["b", "c", "d"]);
    }
}
