//! The page Content types (record 0015, decisions 34 to 40): what people can write besides posts and pages, and the form that
//! each has.
//!
//! The form is shown as it will look, with the same parts as where an entry is written. A script changes the draft as people
//! drag, press and type, a few edits at a time. Publishing, throwing the draft away and deleting are plain forms.

mod act;
mod chosen;
mod history;
mod kinds;
mod list;
pub mod on_site;
mod one;

use componentor_core::access::roles::MANAGE_OPTIONS;
use laravel::prelude::*;

use crate::people::Person;

pub const PAGE: &str = "/dashboard/types";

pub fn routes(route: &mut Router) {
    route.get(PAGE, list::show);
    route.post(PAGE, list::create);
    route.get("/dashboard/types/{name}", one::show);
    route.get("/dashboard/types/{name}/history", history::show);
    route.post("/dashboard/types/{name}/{action}", act::act);
}

pub fn page_of(name: &str) -> String {
    format!("{PAGE}/{name}")
}

/// Whether there's a page Content types for this person.
pub fn may_open(person: &Person) -> bool {
    person.access.has(MANAGE_OPTIONS)
}
