//! Every test of this crate, in one program: each program holds a copy of Laravel.
//!
//! They use an app of nothing but this crate and a few small pages. Each real app tests its own pages.

mod copies;
mod sessions;
mod support;
