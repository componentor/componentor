//! Database migrations that go both ways (record 0001, Decision 82).
//!
//! Laravel for Rust runs migrations forward only, without a lock. This crate runs ours instead, on
//! Laravel's connections and schema builder:
//!
//! - **A [`Sequence`]** lists an app's migrations in order, under the release each belongs to.
//! - **A migration** is a function that describes its changes to a [`Step`]. Each change knows its
//!   own way back, and one that can't know it doesn't compile without it.
//! - **A [`Migrator`]** runs a sequence forward or back to a release, under a lock, and can say what
//!   it would do first.
//! - **The [`Migrations`] provider** gives an app the commands `migrate`, `migrate:back` and
//!   `migrate:status`, and stops a program that is too old for its database.
//!
//! `docs/migrations.md` in the repository is the guide for authors.
//!
//! A database can hold several sequences, each with its own name and progress, so that plugins can
//! have their own later.

mod aside;
mod commands;
mod copies;
mod deep_json;
mod kept;
mod lock;
mod migrator;
mod missing_database;
mod operation;
mod records;
mod release;
mod sequence;
pub mod testing;

pub use aside::is_aside;
pub use commands::{Migrations, catch_up, is_behind, run};
pub use copies::{KeepCopy, Working};
pub use kept::was_deleted;
pub use migrator::{Direction, Migrator, Plan, Planned, SetAside, State, Status};
pub use operation::{Added, Job, Step};
pub use release::Release;
pub use sequence::{Migration, Releases, Sequence};
