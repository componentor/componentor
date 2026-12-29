//! The page Menus (record 0013, Decisions 17 to 19): where menus show, and each menu with its items.
//!
//! Everything is a plain form that comes back to its page. A script sends the same forms without leaving the page, and
//! adds dragging and the arrow keys.

mod act;
mod again;
mod choose;
mod history;
mod list;
mod more;
mod one;
mod pick;
mod preview;

use componentor_core::access::menus::EDIT;
use componentor_core::access::roles;
use componentor_core::operations::Menus;
use componentor_core::visitors::Visitors;
use componentor_core::{Id, LanguageTag, Result};
use laravel::prelude::*;

use super::content::Desk;
use super::visit::Visit;
use crate::api::ServerHost;
use crate::limits::Counted;
use crate::people::Person;

pub use one::home_in;
pub use preview::in_the_sites_look;

pub const PAGE: &str = "/dashboard/menus";

pub fn routes(route: &mut Router) {
    route.get(PAGE, list::show);
    route.post(PAGE, list::create);
    route.post("/dashboard/menus/place", list::place);
    route.get("/dashboard/menus/{id}", one::show);
    route.get("/dashboard/menus/{id}/pick", pick::show);
    route.get("/dashboard/menus/{id}/icon", choose::icon);
    route.get("/dashboard/menus/{id}/picture", choose::picture);
    route.get("/dashboard/menus/{id}/preview", preview::show);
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

/// Whether visitors see menus. Until the site has something for them, it only shows the page that every new site has.
async fn is_seen(desk: &Desk) -> Result<bool> {
    let visitors = Visitors::new(desk.storage(), desk.elements().clone()).await?;
    match visitors {
        Some(visitors) => visitors.has_anything().await,
        None => Ok(false),
    }
}

type Operations<'a> = Menus<'a, Counted, ServerHost>;
