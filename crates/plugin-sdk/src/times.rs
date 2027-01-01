//! What the plugin does by itself at a set time.
//!
//! ```json
//! "times": {
//!   "carts": { "function": "forget_carts", "every": 60 },
//!   "nightly": { "function": "renew", "at": "03:30" }
//! }
//! ```
//!
//! `every` is in minutes, from 5 to 30 days. `at` is a time of day on the world's clock (UTC), and then it's once a day, or as many
//! whole days apart as `every` says.
//!
//! ```
//! use componentor_plugin_sdk::times::Due;
//! use componentor_plugin_sdk::{Error, plugin};
//!
//! fn forget_carts(due: Due) -> Result<(), Error> {
//!     let a_day_ago = due.at - 24 * 60 * 60 * 1000;
//!     Ok(())
//! }
//!
//! plugin! { "forget_carts" => forget_carts }
//! ```
//!
//! - **It has the limits of the background:** 10 minutes, of which 60 seconds of its own.
//! - **It can come late,** and once is enough for the times that a site was away. So look at what there is to do, and not at the
//!   clock.
//! - **It can happen twice,** such as when the server stops in the middle. Do nothing that can't be done twice, or write down
//!   what is done in the same step, as [`crate::tables::once`] does.
//! - **When it fails,** the site writes down why, and it's tried at the next time.

use serde::{Deserialize, Serialize};

/// What is due.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Due {
    /// Its name in `times`.
    pub name: String,
    /// When it should be, in milliseconds since 1970. It can be later by now.
    pub at: i64,
}
