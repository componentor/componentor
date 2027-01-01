//! The Componentor server: a Laravel for Rust app with the portable core built in (Decisions 7, 10
//! and 12). It follows the layout of the official Laravel for Rust starter.

mod address;
pub mod api;
mod app;
pub mod backup;
pub mod changes;
pub mod config;
pub mod connections;
pub mod contact;
#[cfg(unix)]
pub mod emails;
pub mod event_log;
pub mod files;
pub mod fonts;
mod hidden;
pub mod http;
pub mod icons;
pub mod languages;
pub mod limits;
pub mod live;
pub mod mcp;
pub mod media;
#[path = "../database/migrations/mod.rs"]
pub mod migrations;
pub mod outside;
pub mod people;
#[cfg(unix)]
pub mod plugins;
mod providers;
pub mod refusals;
pub mod routes;
#[path = "../database/seeders/mod.rs"]
pub mod seeders;
pub mod site;
pub mod start;
pub mod testing;
pub mod updates;

pub use app::{configure, create};
