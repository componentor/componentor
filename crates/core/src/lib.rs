//! Componentor's portable core.
//!
//! This crate holds the domain: content, schemas, permissions, rendering and sync. It builds
//! unchanged for the native server, the browser (`wasm32` and `wasm64`), the desktop app and
//! the iOS and Android apps (Decision 10 in `docs/decisions/0001-foundation.md`).
//!
//! The core never touches the outside world directly. Everything it needs from a platform comes
//! through a [port](ports), and each platform supplies an adapter for each port (Decision 11).
//!
//! Piece 2 (the core kernel, `docs/decisions/0002-core-data-model.md`) starts here: [ids](Id),
//! [clocks](Hlc), [records](Record) of the fixed site tables, [queries](Query) and
//! [changesets](ChangeSet), written through the [`Storage`](ports::Storage) port.
#![forbid(unsafe_code)]

pub mod access;
pub mod changeset;
pub mod content;
pub mod css;
pub mod design;
pub mod error;
pub mod files;
pub mod hlc;
pub mod icons;
pub mod id;
pub mod language;
pub mod operations;
pub mod page;
pub mod ports;
pub mod query;
pub mod record;
pub mod schema;
pub mod time;
pub mod visitors;

pub use changeset::{
    Actor, ActorKind, ChangeEvent, ChangeSet, ChangeSetBuilder, Guard, Holder, Left, Move, Operation, Place, Revision,
    RevisionInfo, Saved, Write,
};
pub use error::{Error, Result};
pub use hlc::{Hlc, HlcClock, NodeId};
pub use id::Id;
pub use language::LanguageTag;
pub use query::{Comparison, Cursor, Filter, Page, Query, Row, SortKey, Target};
pub use record::{Column, ColumnType, Kind, Record, Scalar};
pub use time::Timestamp;

/// The version of this crate, as Cargo knows it.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
