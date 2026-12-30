//! What is published on the site, such as the newest posts.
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

use serde::{Deserialize, Serialize};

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
