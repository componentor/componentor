//! Every test of this crate that can share a program with the others. Each program holds a copy of
//! Laravel, so one for each file would take gigabytes.
//!
//! `budget.rs` has a program of its own, because it runs after all the others.

mod beside;
mod both_ways;
mod commands;
mod copies;
mod failures;
mod removed;
mod set_aside;
mod support;
