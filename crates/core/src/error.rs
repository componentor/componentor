//! The core's error type.

use std::fmt;

use crate::access::Refusal;
use crate::operations::{Objection, Overtaken};
use crate::schema::Problem;

/// A failure reported by the core or by one of its ports.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// A port's adapter failed. The message comes from the adapter.
    Port {
        /// Which port failed, for example `"files"`.
        port: &'static str,
        /// What the adapter reported.
        message: String,
    },
    /// The requested item doesn't exist.
    NotFound,
    /// A write expected a version of a row that is no longer current, or inserted an id that is
    /// taken. Nothing was written; read the row again and retry (record 0002, decision 10).
    Conflict {
        /// The kind of the row, such as `post`.
        kind: &'static str,
        /// The row's id, as text.
        id: String,
    },
    /// Another row already has one of the row's unique values, such as an option's name. Nothing
    /// was written, and retrying won't help.
    Duplicate {
        /// The kind of the row, such as `option`.
        kind: &'static str,
        /// The id of the row that couldn't be written, as text.
        id: String,
    },
    /// Something else has the address already, or it's the program's own.
    SlugTaken {
        /// The slug that was asked for.
        slug: String,
        /// The first one like it that is free.
        free: String,
    },
    /// Whoever asked may not do this, such as edit a language they aren't given (record 0004,
    /// decision 9).
    NotAllowed(String),
    /// It would leave the site without an administrator, so nobody could run it (record 0006, decision 25).
    LastAdministrator,
    /// Whoever asked may not do this to that entry. Says why, and what they may do.
    Refused(Box<Refusal>),
    /// Someone else has changed the same parts since. Holds both, and nothing was changed.
    Overtaken(Box<Overtaken>),
    /// A plugin that has a say in it says no, or didn't answer. Nothing was changed.
    Stopped(Vec<Objection>),
    /// Values don't fit the fields they're for. Holds everything that is wrong.
    Fields(Vec<Problem>),
    /// The version that it was made from is too far behind. Nothing was done; read the entry again. Says how far.
    ReadAgain(String),
    /// Whoever asked has done as much as they may in a while. Nothing was done, and later it works again.
    TooMuch {
        /// How many seconds from now.
        wait: u64,
    },
    /// The pictures of the site would take more space than they may. Nothing was saved.
    NoRoom {
        /// The bytes that they would take.
        needed: u64,
        /// The most that they may take.
        most: u64,
    },
    /// The disk that everything is on is almost full. Nothing was saved.
    DiskFull,
    /// It has no address, and no title that one can be made from, so it can't be published.
    NeedsTitle,
    /// What it's under has no address yet, so it can't be published.
    AboveUnpublished,
    /// It's in the trash, and nothing else is done with it there.
    InTrash,
    /// The input breaks a rule of the core, such as a record missing a column.
    Invalid(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Port { port, message } => write!(f, "the {port} port failed: {message}"),
            Self::NotFound => f.write_str("not found"),
            Self::Conflict { kind, id } => {
                write!(f, "the {kind} {id} changed since it was read")
            }
            Self::Duplicate { kind, id } => {
                write!(f, "another {kind} already has a unique value of the {kind} {id}")
            }
            Self::SlugTaken { slug, free } => {
                write!(f, "something else already has the address `{slug}`. `{free}` is free")
            }
            Self::Stopped(objections) => {
                for (index, objection) in objections.iter().enumerate() {
                    write!(f, "{}{objection}", if index > 0 { ". " } else { "" })?;
                }
                Ok(())
            }
            Self::Fields(problems) => {
                for (index, problem) in problems.iter().enumerate() {
                    write!(f, "{}{problem}", if index > 0 { ". " } else { "" })?;
                }
                Ok(())
            }
            Self::LastAdministrator => f.write_str("a site needs an administrator, and this is the last one"),
            Self::Refused(refusal) => refusal.fmt(f),
            Self::Overtaken(overtaken) => overtaken.fmt(f),
            Self::TooMuch { wait } => write!(
                f,
                "this is more than one person may do in a while, all their tools together. Nothing was done. Wait \
                 {wait} seconds"
            ),
            Self::NoRoom { needed, most } => write!(
                f,
                "there is no room for it: the pictures would take {needed} bytes, and this site has {most}. Delete \
                 some for good first"
            ),
            Self::DiskFull => f.write_str(
                "there is no room left on the disk that the site is on, and nothing was saved. Delete pictures that \
                 nobody needs and empty the trash first",
            ),
            Self::NeedsTitle => f.write_str("give it a title, a heading or a slug first, so that it gets an address"),
            Self::AboveUnpublished => {
                f.write_str("what this is under has no address yet. Publish that first, or give it a slug")
            }
            Self::InTrash => f.write_str("this is in the trash. Restore it first"),
            Self::ReadAgain(message) | Self::Invalid(message) | Self::NotAllowed(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Error {}

/// The core's result type.
pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::Error;
    use crate::schema::Problem;

    /// Adapters and handlers pass these on to people, so each says which row or port it is about.
    #[test]
    fn every_message_says_what_it_is_about() {
        let (kind, id) = ("post", String::from("0193f0e2"));
        for (error, expected) in [
            (
                Error::Port {
                    port: "storage",
                    message: "disk full".into(),
                },
                "the storage port failed: disk full",
            ),
            (Error::NotFound, "not found"),
            (
                Error::Conflict { kind, id: id.clone() },
                "the post 0193f0e2 changed since it was read",
            ),
            (
                Error::Duplicate { kind, id },
                "another post already has a unique value of the post 0193f0e2",
            ),
            (Error::Invalid("no title".into()), "no title"),
            (
                Error::SlugTaken {
                    slug: "about".into(),
                    free: "about-2".into(),
                },
                "something else already has the address `about`. `about-2` is free",
            ),
            (
                Error::Fields(
                    ["price", "color"]
                        .map(|name| Problem {
                            field: name.into(),
                            label: "The label".into(),
                            message: "is required".into(),
                        })
                        .into(),
                ),
                "The label (`price`) is required. The label (`color`) is required",
            ),
            (Error::NotAllowed("not yours".into()), "not yours"),
            (
                Error::TooMuch { wait: 30 },
                "this is more than one person may do in a while, all their tools together. Nothing was done. Wait 30 \
                 seconds",
            ),
            (
                Error::NoRoom { needed: 11, most: 10 },
                "there is no room for it: the pictures would take 11 bytes, and this site has 10. Delete some for \
                 good first",
            ),
            (
                Error::DiskFull,
                "there is no room left on the disk that the site is on, and nothing was saved. Delete pictures that \
                 nobody needs and empty the trash first",
            ),
            (
                Error::NeedsTitle,
                "give it a title, a heading or a slug first, so that it gets an address",
            ),
            (
                Error::AboveUnpublished,
                "what this is under has no address yet. Publish that first, or give it a slug",
            ),
            (Error::InTrash, "this is in the trash. Restore it first"),
            (
                Error::LastAdministrator,
                "a site needs an administrator, and this is the last one",
            ),
        ] {
            assert_eq!(error.to_string(), expected);
        }
    }
}
