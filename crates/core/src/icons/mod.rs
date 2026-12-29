//! The icons that people choose for what visitors see, such as the items of a menu (record 0014).
//!
//! They belong to the site and not to where they are shown, so everything that has icons can use the same ones. The sets of
//! a site and the icons in them are [records](crate::content::icon_set). What is here is how they look.
//!
//! | Module | What it has |
//! |---|---|
//! | `ours` | the first set, which is part of the program. The elements of a page have it too. |
//! | `drawing` | what a drawing of somebody else is made of, and writing it for a page |

use std::borrow::Cow;

mod drawing;
mod ours;

pub use drawing::{Drawing, MOST_LETTERS, MOST_PARTS, NoIcon, Part, is_element, takes};
pub use ours::{Ours, find, ours};

/// An icon, as it's drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Icon<'a> {
    /// One of ours.
    Ours(&'static Ours),
    /// One that people brought.
    Own(Cow<'a, Drawing>),
}

impl Icon<'_> {
    /// It for a page, as the element `svg`. `ids` goes in front of the names inside a drawing, and is another one for each
    /// that is on the page.
    #[must_use]
    pub fn html(&self, ids: &str, class: &str) -> String {
        match self {
            Self::Ours(icon) => {
                let mut html = String::new();
                icon.write(&mut html, class);
                html
            }
            Self::Own(drawing) => drawing.html(ids, class),
        }
    }
}
