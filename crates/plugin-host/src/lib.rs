//! Runs plugins (record 0018).
//!
//! A plugin is WebAssembly. Here it runs in a program of its own: the server starts itself again with only that to do.
//! The program has no files, no connections and no settings. All it can do is ask the site.
//!
//! - [`limits`] says what a call may take, and [`health`] when a plugin fails too often.
//! - `outside` is the server's side: [`Host`] starts plugins, and [`Plugin`] is one to call.
//! - `inside` is what the two programs do: one compiles a plugin and ends, and one runs it.
//!
//! **In a browser,** plugins will run in the browser's own engine, in a worker (Decision 3). That half isn't here yet.
//! What is in [`limits`] and [`health`] is for both.

pub mod health;
pub mod limits;

#[cfg(unix)]
mod inside;
#[cfg(unix)]
mod outside;
#[cfg(unix)]
mod wire;

#[cfg(unix)]
pub use inside::{COMPILE, OTHER_VERSION, RUN, run_if_asked};
#[cfg(unix)]
pub use outside::{CannotStart, Failed, Host, Launch, Plugin, Settings, Site, Sum, program};
#[cfg(unix)]
pub use wire::{Wall, WallName, Why};

/// For the programs that the tests start.
#[cfg(all(unix, feature = "testing"))]
#[doc(hidden)]
pub mod testing {
    pub use crate::inside::walls;
    pub use crate::wire::{Frame, Kind, Start};
}
