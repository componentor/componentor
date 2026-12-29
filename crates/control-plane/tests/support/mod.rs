//! What the tests share.
#![allow(dead_code, unused_imports, reason = "each test file uses its own part")]

pub mod apple;
pub mod authenticator;
pub mod copies;
pub mod hosting;
pub mod mailbox;
pub mod organizations;
pub mod providers;
pub mod staff;
pub mod stand_in;

pub use componentor_accounts::testing::pages::*;

pub const COOKIE: &str = "componentor_session";
