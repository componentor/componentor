//! Every test of this crate that can share a program with the others. Each program holds a copy of
//! Laravel, so one for each file would take gigabytes.
//!
//! `logs.rs` has a program of its own, and says why.
//!
//! `#[laravel::test]` builds the application from a crate named `app`, so this gives the library that
//! name.
extern crate componentor_control_plane as app;

mod apple;
mod apple_copies;
mod apple_leaving;
mod apple_notices;
mod bans;
mod bans_copies;
mod dashboard;
mod database;
mod deleted;
mod disconnecting;
mod emails;
mod emails_copies;
mod fair_names;
mod fair_names_copies;
mod guide;
mod hosting;
mod hosting_copies;
mod hosting_staff;
mod installations;
mod installations_copies;
mod invitations;
mod leaving;
mod migrations;
mod nobody_wants_to_own;
mod notices;
mod organizations;
mod organizations_copies;
mod organizations_staff;
mod other_browsers;
mod passkeys;
mod recovery_codes;
mod safety_period;
mod search_engines;
mod sessions;
mod sign_in;
mod sign_in_copies;
mod site;
mod site_names;
mod site_names_copies;
mod staff;
mod stand_in;
mod two_factor;
mod unused;
mod your_data;
mod your_data_copies;

#[path = "../support/mod.rs"]
mod support;
