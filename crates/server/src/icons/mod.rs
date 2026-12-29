//! Icons that people bring, from files to what is stored (record 0014, decisions 3 to 7).
//!
//! | Module | What it does |
//! |---|---|
//! | `zip` | the files in a ZIP file, with limits |
//! | `read` | one SVG file, as the parts that an icon has |
//! | `bring` | everything that came together: which are icons, and why the others aren't |
//!
//! **Nobody ever gets what was sent.** An SVG file goes through the same strict reader as the drawings in the media library,
//! which writes it anew. An icon is then taken from that copy, from a list that is shorter still. What is stored is what it's
//! made of, and the text for a page is made from that each time.
//!
//! A picture is read in a program of its own, and an icon isn't: a file is so small that nothing in it can take much
//! memory, and there can be a thousand of them.

mod bring;
mod read;
mod zip;

pub use bring::{Brought, File, MOST_BYTES, MOST_FILES, Reason, bring_in_turn};
pub use read::{LARGEST, Why, read};
