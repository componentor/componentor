//! Signing in with Google, GitHub, Apple and others (record 0003, Decisions 16, 17 and 41).
//!
//! A [`Provider`] only says who someone is. Everything else is decided by `http::handlers::sign_in`
//! and `people`: sessions, connecting logins, limits and the log. So a new provider changes nothing
//! else, and can't let anyone in by itself (record 0001, Decision 75).

pub mod apple;
mod github;
mod kept;
mod provider;
mod providers;

pub use componentor_accounts::{IN_TIME, NewApp, NewCodes};
pub use github::GitHubDriver;
pub use kept::{Attempt, Half, NewLogin, ProvedLogin, Purpose};
pub use provider::{Answer, Identity, Permission, Proved, Provider, Providers, Refused, Secrets};
pub(crate) use provider::{LONGEST_NAME, many_lines, one_line, readable};
