//! The library of pictures in the dashboard (record 0009, build step 2).
//!
//! | Module | What it does |
//! |---|---|
//! | `list` | the library and the trash, and what is done to several at once |
//! | `picture` | one picture |
//! | `act` | what is done to one picture |
//! | `upload` | files from browsers without scripts. The others use the API, and show how it goes |
//! | `view` | what the templates show of a picture |

mod act;
mod list;
mod picture;
mod typed;
mod upload;
mod view;

use componentor_core::Id;
use laravel::prelude::*;

use crate::people::Person;

pub const LIBRARY: &str = "/dashboard/media";
pub const TRASH: &str = "/dashboard/media/trash";

pub fn routes(route: &mut Router) {
    route.get(LIBRARY, list::show);
    route.post(LIBRARY, act::trash_several);
    upload::routes(route);
    route.get(TRASH, list::trash);
    route.post("/dashboard/media/trash/empty", act::empty_trash);
    route.get("/dashboard/media/{id}", picture::show);
    route.post("/dashboard/media/{id}/{action}", act::act);
}

/// Whether the menu has the library: for everyone who writes, as the core decides it.
pub fn may_open(person: &Person) -> bool {
    let writes = ["edit_posts", "edit_pages", "upload_files"];
    writes.iter().any(|capability| person.access.has(capability))
}

pub use upload::up_to;
pub use view::{Shot, Used};

pub fn page_of(picture: Id) -> String {
    format!("{LIBRARY}/{picture}")
}
