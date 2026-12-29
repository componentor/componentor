//! The icon sets of the site (record 0014): what is in them, and bringing, renaming and deleting.
//!
//! | Module | What it does |
//! |---|---|
//! | `sets` | all sets, and one with its icons, for a page and for the builder |
//! | `bring` | files with icons, from these pages and from the window where an icon is chosen |
//! | `delete` | where something is used, and deleting it |

mod bring;
mod delete;
mod sets;

pub use sets::FOR_ONE;

use componentor_core::Id;
use componentor_core::content::OwnIcon;
use laravel::prelude::*;
use serde::Serialize;

use super::visit::Visit;

pub const PAGE: &str = "/dashboard/icons";

pub fn routes(route: &mut Router) {
    route.get(PAGE, sets::list);
    route.get("/dashboard/icons/found", sets::found);
    bring::routes(route);
    route.get("/dashboard/icons/{id}", sets::one);
    route.post("/dashboard/icons/{id}/rename", sets::rename);
    route.get("/dashboard/icons/{id}/delete", delete::ask);
    route.post("/dashboard/icons/{id}/delete", delete::delete);
}

/// The page of a set.
pub fn page_of(set: Id) -> String {
    format!("{PAGE}/{set}")
}

/// An icon on a page.
#[derive(Debug, Serialize)]
struct Shown {
    id: String,
    name: String,
    /// The element `svg`. Empty when what is stored can't be drawn.
    drawn: String,
}

impl Shown {
    fn new(icon: &OwnIcon) -> Self {
        let id = icon.id.to_string();
        Self {
            drawn: drawn(icon, &format!("i-{id}")),
            name: icon.name.clone(),
            id,
        }
    }
}

/// An icon of the site's own, for a page of the dashboard. `ids` is another one for each place that it's in.
pub fn drawn(icon: &OwnIcon, ids: &str) -> String {
    let html = |drawing: &componentor_core::icons::Drawing| drawing.html(ids, "icon");
    icon.drawing.as_ref().map(html).unwrap_or_default()
}

/// What the set is called that icons go into when nobody says where.
fn mine(visit: &Visit) -> laravel::Result<String> {
    visit.text("icons-mine")
}
