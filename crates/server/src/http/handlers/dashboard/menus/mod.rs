//! The page Menus (record 0013, Decisions 17 to 19): where menus show, and each menu with its items.
//!
//! Everything is a plain form that comes back to its page. A script sends the same forms without leaving the page, and
//! adds dragging and the arrow keys.

mod act;
mod add;
mod again;
mod history;
mod list;
mod one;

use componentor_core::access::menus::EDIT;
use componentor_core::access::roles;
use componentor_core::operations::Menus;
use componentor_core::{Id, LanguageTag};
use laravel::prelude::*;

use super::visit::Visit;
use crate::api::ServerHost;
use crate::limits::Counted;
use crate::people::Person;

pub use one::in_the_sites_look;

pub const PAGE: &str = "/dashboard/menus";

pub fn routes(route: &mut Router) {
    route.get(PAGE, list::show);
    route.post(PAGE, list::create);
    route.post("/dashboard/menus/place", list::place);
    route.get("/dashboard/menus/{id}", one::show);
    route.get("/dashboard/menus/{id}/preview", one::preview);
    route.get("/dashboard/menus/{id}/history", history::show);
    route.post("/dashboard/menus/{id}/{action}", act::act);
}

pub fn page_of(menu: Id) -> String {
    format!("{PAGE}/{menu}")
}

/// Whether there's a page Menus for this person.
pub fn may_open(person: &Person) -> bool {
    person.access.has(EDIT) && person.access.has(&roles::capability("edit", "page"))
}

/// What a place is called: ours for those of the built-in look.
pub fn name_of_place(visit: &Visit, place: &str) -> laravel::Result<String> {
    visit
        .text(&format!("menu-place-{place}"))
        .or_else(|_| Ok(place.to_owned()))
}

/// The languages of the site: tag and name, the main one first.
async fn languages() -> laravel::Result<Vec<(LanguageTag, String)>> {
    let storage = Counted::new();
    let main = componentor_core::content::language::main(&storage).await?;
    let all = componentor_core::content::language::list(&storage).await?;
    let mut all: Vec<_> = all.into_iter().map(|language| (language.tag, language.name)).collect();
    all.sort_by_key(|(tag, _)| *tag != main);
    Ok(all)
}

type Operations<'a> = Menus<'a, Counted, ServerHost>;
