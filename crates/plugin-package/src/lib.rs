//! The package of a plugin (record 0018, Decisions 18, 19, 44 and 45).
//!
//! | Module | What it does |
//! |---|---|
//! | `manifest` | `plugin.json`: what the plugin is, what it does and what it wants to do |
//! | `settings` | what the owner can choose for it |
//! | `tables` | what it can keep |
//! | `parts` | the elements, addresses, pages and tools that it brings |
//! | `types` | the content types that it brings, with their fields |
//! | `elements` | reads those elements, and checks them against the rest |
//! | `permission` | everything that a plugin can be allowed |
//! | `package` | reads a folder or an archive, and says who has signed it |
//! | `making` | signs a package, for tests and for `componentor-plugin` |
//!
//! A package is a folder with `plugin.json`, `plugin.wasm` and whatever else the plugin brings:
//!
//! ```text
//! garden-notes/
//!   plugin.json
//!   plugin.wasm
//!   signature       who made it. Only in development can it be missing
//!   README.md
//!   elements/newest/ element.json, template.html …
//! ```
//!
//! An archive is the same folder in a `.tar.gz`. Nothing here runs anything, and nothing is written to a disk.

pub mod elements;
mod in_order;
#[cfg(feature = "sign")]
pub mod making;
mod manifest;
mod package;
mod parts;
mod permission;
mod settings;
mod tables;
mod types;

pub use componentor_plugin_sdk::hooks::Hook;
pub use in_order::InOrder;
pub use manifest::{Function, Hooked, Manifest, Text, is_slug};
pub use package::{CODE, MANIFEST, MOST_BYTES, MOST_FILES, Package, SIGNATURE, SignedBy};
pub use parts::{
    Address, AdminPage, Brought, Does, Heard, Input, InputKind, OwnPage, Resource, Takes, Time, Tool, tool_name,
};
pub use permission::Permission;
pub use settings::{Setting, SettingKind, WrongValue};
pub use tables::{Column, ColumnKind, Table};
pub use types::{ContentType, Panel, Section};

/// Why something isn't a package that can be used here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wrong {
    /// It can't be read as a folder or an archive with a plugin.
    NotAPackage(String),
    /// It has too much in it.
    TooLarge,
    /// Something in `plugin.json` isn't right.
    Manifest(String),
    /// It uses something that this version doesn't know.
    Newer(String),
    /// Its signature isn't one on these files.
    Signature,
}

impl Wrong {
    /// The end of the name of its text.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::NotAPackage(_) => "no-package",
            Self::TooLarge => "too-large",
            Self::Manifest(_) => "manifest",
            Self::Newer(_) => "newer",
            Self::Signature => "signature",
        }
    }

    /// What exactly, for whoever made the plugin.
    #[must_use]
    pub fn detail(&self) -> &str {
        match self {
            Self::NotAPackage(detail) | Self::Manifest(detail) | Self::Newer(detail) => detail,
            Self::TooLarge | Self::Signature => "",
        }
    }
}

impl std::fmt::Display for Wrong {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAPackage(why) => write!(f, "this isn't a plugin: {why}"),
            Self::TooLarge => f.write_str("the plugin is too large"),
            Self::Manifest(why) => write!(f, "`plugin.json` isn't right: {why}"),
            Self::Newer(what) => write!(f, "the plugin is made for a newer version of Componentor: {what}"),
            Self::Signature => f.write_str("the signature isn't one on these files. Somebody has changed them"),
        }
    }
}

impl std::error::Error for Wrong {}
