//! The componentor.com control plane (record 0001, Decision 33; record 0003, Decision 8): accounts,
//! organizations, site names, and later billing, the marketplace and site creation.
//!
//! It's a Laravel for Rust app of its own, with its own database, separate from the CMS that every
//! self-hoster runs. So far it serves the public website, componentor.com.

mod app;
pub mod appeals;
pub mod bans;
pub mod changes;
pub mod config;
pub mod data;
pub mod deleted;
pub mod details;
#[cfg(test)]
mod discovery;
pub mod emails;
pub mod fair_names;
pub mod guide;
pub mod hosting;
pub mod http;
pub mod installations;
pub mod leaving;
pub mod legal;
#[path = "../database/migrations/mod.rs"]
pub mod migrations;
pub mod no_way_in;
pub mod notices;
pub mod organizations;
pub mod passkeys;
pub mod people;
mod providers;
pub mod rate_limits;
pub mod roles;
pub mod routes;
pub mod safety;
pub mod second_step;
#[path = "../database/seeders/mod.rs"]
pub mod seeders;
pub mod sign_in;
pub mod site_names;
pub mod staff;
pub mod terms;
pub mod testing;
pub mod unused;
pub mod words;

pub use componentor_accounts::{audit, session};

pub use app::{configure, configure_with, create};
