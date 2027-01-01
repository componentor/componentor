//! Who else has a say in what happens to an entry, such as a plugin (record 0018, Decisions 11 and 13). They're asked when
//! it's known exactly what would be written, and before any of it is.

use std::fmt;

use crate::Id;
use crate::content::{Post, PostStatus};
use crate::page::Page;

/// Something that others may object to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Planned {
    /// Visitors will see it, or see something else than now.
    Publish,
    /// It goes to the trash.
    Trash,
}

impl Planned {
    pub(super) fn of(before: &Post, after: &Post) -> Option<Self> {
        let trashed = after.status == PostStatus::Trash && before.status != PostStatus::Trash;
        match after.status.is_live() && after != before {
            true => Some(Self::Publish),
            false => trashed.then_some(Self::Trash),
        }
    }
}

/// What somebody wants to do.
#[derive(Debug, Clone, Copy)]
pub struct Proposal<'a> {
    pub planned: Planned,
    /// The entries as they will be, each with its page. There are several when a shared field changes what is published
    /// in other languages.
    pub entries: &'a [(&'a Post, &'a Page)],
    /// They aren't what the person is changing.
    pub other: bool,
    /// Who wants it, or for whom an AI tool does.
    pub person: Id,
}

/// What is live of an entry, in every language, when that changes.
#[derive(Debug, Clone, Copy)]
pub struct Live<'a> {
    /// The id that all its languages have in common.
    pub group: Id,
    pub post_type: &'a str,
    /// None when it wasn't live in any language.
    pub before: &'a [Post],
    /// None when it isn't any more.
    pub after: &'a [Post],
    /// Who changes it, or for whom an AI tool does.
    pub person: Id,
}

/// Why it's not done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Objection {
    /// The name of the plugin.
    pub from: String,
    /// In its own words. Nothing when it didn't answer, which is a no as well.
    pub why: Option<String>,
    /// The title of the entry it's about, when that isn't the one that somebody is changing.
    pub about: Option<String>,
}

impl fmt::Display for Objection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let from = &self.from;
        if let Some(about) = &self.about {
            write!(f, "about {about:?} in another language, ")?;
        }
        match &self.why {
            Some(why) => write!(f, "the plugin `{from}` says no, in its own words: {why:?}"),
            None => write!(f, "the plugin `{from}` must be asked first, and didn't answer"),
        }
    }
}
