//! What is published on the site, such as the newest posts, and what the plugin writes.
//!
//! ```no_run
//! use componentor_plugin_sdk::entries::newest;
//!
//! # fn show() -> Result<(), componentor_plugin_sdk::Error> {
//! for entry in newest("post").language("nb").limit(3).get()?.entries {
//!     let title = entry.title;
//! }
//! # Ok(()) }
//! ```
//!
//! It needs the permission `read-published:post`, or with another type of entries in the place of `post`.
//!
//! With the permission `write-entries:product`, a plugin can also read and write entries that aren't published, while somebody
//! uses it:
//!
//! ```no_run
//! use componentor_plugin_sdk::entries::{self, edit};
//!
//! # fn act(id: &str) -> Result<(), componentor_plugin_sdk::Error> {
//! let products = entries::of("product");
//! let bread = products.get(id)?;
//! let bread = products.edit(&bread, vec![edit::field("price", 4900)])?;
//! products.publish(&bread)?;
//! # Ok(()) }
//! ```

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{Error, ask};

/// Which entries to get. The newest come first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename = "published")]
pub struct Newest {
    #[serde(rename = "type")]
    ty: String,
    language: Option<String>,
    limit: Option<u32>,
    after: Option<String>,
}

/// One of them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listed {
    pub id: String,
    pub title: String,
    /// Such as `/post/our-bread`.
    pub address: String,
    pub language: String,
    /// In milliseconds since 1970.
    pub published_at: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct List {
    pub entries: Vec<Listed>,
    /// Give this to [`Newest::after`] to get those that are older.
    pub older: Option<String>,
}

/// The newest entries of a type, such as `post`.
pub fn newest(ty: impl Into<String>) -> Newest {
    Newest {
        ty: ty.into(),
        language: None,
        limit: None,
        after: None,
    }
}

impl Newest {
    /// Such as `nb`. It's the main language of the site otherwise.
    #[must_use]
    pub fn language(mut self, language: impl Into<String>) -> Self {
        self.language = Some(language.into());
        self
    }

    /// 20 otherwise, and at most 50.
    #[must_use]
    pub const fn limit(mut self, limit: u32) -> Self {
        self.limit = Some(limit);
        self
    }

    /// Go on where [`List::older`] says.
    #[must_use]
    pub fn after(mut self, after: impl Into<String>) -> Self {
        self.after = Some(after.into());
        self
    }

    /// # Errors
    ///
    /// When the plugin may not, or `after` isn't a place in the list.
    pub fn get(&self) -> Result<List, Error> {
        ask(self)
    }
}

/// An entry, as whoever uses the plugin sees it: with what is written and not published yet.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Written {
    pub id: String,
    /// The id that all its languages have in common.
    pub group: String,
    #[serde(rename = "type")]
    pub ty: String,
    pub language: String,
    /// What was seen. A change says it, so that nobody writes over what somebody else has just written.
    pub version: String,
    /// Such as `publish`, `draft` or `trash`.
    pub status: String,
    /// Whether visitors see something else than this.
    pub has_changes: bool,
    pub title: String,
    pub slug: String,
    pub parent: Option<String>,
    /// In milliseconds since 1970.
    pub published_at: Option<i64>,
    /// The values of its fields, without the page. Not in a list.
    #[serde(default)]
    pub fields: Map<String, Value>,
    /// What whoever uses the plugin may do with it, such as `edit` and `publish`, in the words of the API. Not in a list. Ask with
    /// [`Written::may`].
    #[serde(default)]
    pub allowed: Vec<String>,
}

impl Written {
    /// Whether whoever uses the plugin may do this with the entry as it is now: `read`, `edit`, `publish`, `unpublish`, `trash` and
    /// the others that the API has in `allowed`. The site checks what it does itself. Ask before you change something in your own
    /// tables that belongs to the entry.
    #[must_use]
    pub fn may(&self, action: &str) -> bool {
        self.allowed.iter().any(|one| one == action)
    }
}

/// Some of them, and where the next ones begin.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Found {
    pub entries: Vec<Written>,
    pub next: Option<String>,
}

/// Which ones to find. Those that were changed last come first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wanted {
    /// In the title or the address.
    pub search: Option<String>,
    /// All that aren't in the trash otherwise.
    pub status: Option<String>,
    pub language: Option<String>,
    /// 20 otherwise, and at most 100.
    pub limit: Option<u32>,
    /// Go on where [`Found::next`] says.
    pub after: Option<String>,
}

/// Something to write. What isn't there is empty, and the language is the main one of the site.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct New {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    pub fields: Map<String, Value>,
}

/// What is asked for, in the words of the question.
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Work {
    Find(Wanted),
    Get(String),
    Create(New),
    Edit(String, String, Vec<Value>),
    Publish(String, String),
    Unpublish(String),
    Trash(String),
}

impl Work {
    #[must_use]
    pub const fn changes_something(&self) -> bool {
        !matches!(self, Self::Find(_) | Self::Get(_))
    }
}

/// The entries of one type. It needs the permission `write-entries:<type>`, and somebody who uses the plugin: on one of its
/// pages in the dashboard, beside an entry, over the API or with an AI tool. It can do no more than that person may, and the
/// history says that they did it with the plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Of(String);

/// The entries of a type, such as `product`.
pub fn of(ty: impl Into<String>) -> Of {
    Of(ty.into())
}

#[derive(Serialize)]
struct Question<'a> {
    ask: &'static str,
    #[serde(rename = "type")]
    ty: &'a str,
    work: Work,
}

impl Of {
    fn ask<T: serde::de::DeserializeOwned>(&self, work: Work) -> Result<T, Error> {
        ask(&Question {
            ask: "entries",
            ty: &self.0,
            work,
        })
    }

    /// # Errors
    ///
    /// As all of these: when the plugin or the person may not, or it can't be done. The error is a sentence for people.
    pub fn find(&self, wanted: Wanted) -> Result<Found, Error> {
        self.ask(Work::Find(wanted))
    }

    /// # Errors
    ///
    /// Also when there's none with this id.
    pub fn get(&self, id: &str) -> Result<Written, Error> {
        self.ask(Work::Get(id.to_owned()))
    }

    /// Write a new one. It's a draft.
    ///
    /// # Errors
    ///
    /// As [`Of::find`].
    pub fn create(&self, new: New) -> Result<Written, Error> {
        self.ask(Work::Create(new))
    }

    /// Change it, as the API does: all of [these](edit), or none. Visitors see it when it's published.
    ///
    /// # Errors
    ///
    /// Also when somebody else has changed the same meanwhile.
    pub fn edit(&self, entry: &Written, edits: Vec<Value>) -> Result<Written, Error> {
        self.ask(Work::Edit(entry.id.clone(), entry.version.clone(), edits))
    }

    /// Show visitors what is written.
    ///
    /// # Errors
    ///
    /// Also when a plugin says no to it.
    pub fn publish(&self, entry: &Written) -> Result<Written, Error> {
        self.ask(Work::Publish(entry.id.clone(), entry.version.clone()))
    }

    /// Take it off the site. It's a draft then.
    ///
    /// # Errors
    ///
    /// As [`Of::find`].
    pub fn unpublish(&self, id: &str) -> Result<Written, Error> {
        self.ask(Work::Unpublish(id.to_owned()))
    }

    /// Put it in the trash.
    ///
    /// # Errors
    ///
    /// As [`Of::find`].
    pub fn trash(&self, id: &str) -> Result<Written, Error> {
        self.ask(Work::Trash(id.to_owned()))
    }
}

/// The changes that [`Of::edit`] takes. There are more in the documentation of the API.
pub mod edit {
    use serde_json::{Value, json};

    #[must_use]
    pub fn title(title: &str) -> Value {
        json!({ "do": "set_title", "title": title })
    }

    /// Another value of a field. `null` empties it.
    #[must_use]
    pub fn field(name: &str, value: impl Into<Value>) -> Value {
        json!({ "do": "set_field", "field": name, "value": value.into() })
    }
}
