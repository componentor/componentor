//! What people and AI tools can do with content. The dashboard, the API and the AI tools all call this, so
//! they share one set of rules (record 0001, decision 48, and record 0006).
//!
//! [`Content`] has one function for each operation. Each one:
//!
//! 1. asks [`Access`] whether the caller may do it
//! 2. works out the entry as it will be
//! 3. writes everything in one changeset, with who did it and through which tool
//!
//! Everyone edits the working copy (record 0005, decision 9). An entry's [`Version`] names both the entry
//! and its working copy, and an edit says which version it started from.
//!
//! | Module | What it does |
//! |---|---|
//! | `body` | what a working copy says, and what differs between two |
//! | `input` | reads what callers send |
//! | `entry` | loads an entry, and writes it back |
//! | `past` | an entry as it was at any version |
//! | `library` | [`Library`]: the same for pictures (record 0009) |
//! | `icons` | [`Icons`]: the same for icon sets (record 0014) |
//! | `matches` | where a search is found |
//! | `menus` | [`Menus`]: the same for menus (record 0013) |
//! | `types` | [`Types`]: making content types and their fields (record 0015) |
//! | `design` | [`Designs`]: the design of the site (record 0005) |
//! | `front_page` | [`FrontPages`]: what the front page shows (record 0017) |
//! | `pointing` | what a field can point at (record 0015) |
//! | `objections` | who else has a say before something is written |
//! | `search` | [`SearchEngines`]: what the site says to search engines (record 0016) |
//! | `saving` | a save that is done once, however often it's sent |
//! | `edit`, `lifecycle`, `undo`, `marks`, `news`, `find`, `history`, `site` | the operations |

mod body;
mod choices;
mod design;
mod edit;
mod entry;
mod find;
mod front_page;
mod history;
pub mod icons;
mod input;
pub mod library;
mod lifecycle;
mod marks;
mod matches;
pub mod menus;
mod news;
mod objections;
mod past;
mod pointing;
mod saving;
mod search;
mod site;
mod states;
pub mod types;
mod undo;
mod uses;

pub use body::{Clash, Overtaken, Part};
pub use choices::{Choice, Choices};
pub use design::{DesignView, Designs, FontRemoved, NewFont};
pub use edit::{Changes, EditedEntry, MAX_EDITS};
pub use entry::{EntryView, Preview, Version};
pub use find::{Find, Found, FoundEntry, Sort};
pub use front_page::{FrontPageView, FrontPages, ShownPage, published_pages};
pub use history::HistoryItem;
pub use icons::Icons;
pub use input::{EntryEdit, NewEntry, NewType, RowEdit};
pub use library::Library;
pub use marks::{KEEP, Mark, Marks, Place, Unmarked};
pub use matches::{Found as FoundIn, FoundPlace};
pub use menus::Menus;
pub use news::{Called, News};
pub use objections::{Live, Objection, Planned, Proposal};
pub use past::{MOST_BEHIND, MOST_BEHIND_FOR_AI};
pub use pointing::{Pointed, Wanted};
pub use saving::Save;
pub use search::{SearchEngines, SearchView};
pub use site::{SiteView, TypeView};
pub use types::Types;
pub use undo::{QUIET_MINUTES, UndoneSession};
pub use uses::{EntryUse, Uses};

use std::sync::Arc;

use crate::access::{Access, Caller};
use crate::changeset::Beside;
use crate::page::{Effort, Elements};
use crate::ports::{Clock, Rng, Storage};
use crate::{Error, Hlc, Result};

/// How often an operation starts over because someone else wrote at the same moment. Each time, someone
/// else got through.
const ATTEMPTS: u32 = 20;

/// What the operations need from the program they run in, besides storage.
pub trait Host: Clock + Rng {
    /// The next value of this device's [`HlcClock`](crate::HlcClock), higher than `after`.
    ///
    /// # Errors
    ///
    /// Returns an error when the clock can't go on.
    fn tick(&self, after: Option<Hlc>) -> Result<Hlc>;

    /// Where changes are made, such as `server` or a device's name.
    fn origin(&self) -> &str;

    /// The elements that the site has right now. Whoever starts something takes them once and keeps them to the end, so
    /// nothing is done with two sets (record 0001, decision 86).
    fn elements(&self) -> Elements {
        Elements::built_in()
    }

    /// Who objects to what somebody wants to do. It isn't done then. Nothing is held while this is worked out, and it's asked
    /// again when somebody else was faster.
    ///
    /// # Errors
    ///
    /// Returns an error when it can't be found out. It isn't done then either.
    #[allow(async_fn_in_trait)] // As the ports.
    async fn objections(&self, _proposal: &Proposal<'_>) -> Result<Vec<Objection>> {
        Ok(Vec::new())
    }

    /// Whether somebody else keeps something about the live entries of this type.
    ///
    /// # Errors
    ///
    /// Returns an error when it can't be found out. Then nothing that is live changes.
    #[allow(async_fn_in_trait)] // As the ports.
    async fn is_kept_beside(&self, _post_type: &str) -> Result<bool> {
        Ok(false)
    }

    /// What they keep about these from now on. It's written together with the entries.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Stopped`] when they object, or can't say it. Nothing is written then.
    #[allow(async_fn_in_trait)] // As the ports.
    async fn beside(&self, _live: &Live<'_>) -> Result<Vec<Beside>> {
        Ok(Vec::new())
    }
}

/// The operations on posts, pages and every other post type.
#[derive(Debug)]
pub struct Content<'a, S, H> {
    storage: &'a S,
    host: &'a H,
    /// The elements that there were when this began.
    elements: Elements,
    /// What is left of the work of comparing texts, for everything that is asked of this.
    effort: Arc<Effort>,
}

impl<'a, S: Storage, H: Host> Content<'a, S, H> {
    /// The operations on the content in `storage`, for one request: however much it asks for, comparing texts takes only
    /// so much work.
    #[must_use]
    pub fn new(storage: &'a S, host: &'a H) -> Self {
        Self::within(storage, host, host.elements(), Arc::default())
    }

    /// The same, for a request that makes several of these. They share the elements that there were when it began, and what
    /// may be spent.
    #[must_use]
    pub const fn within(storage: &'a S, host: &'a H, elements: Elements, effort: Arc<Effort>) -> Self {
        Self {
            storage,
            host,
            elements,
            effort,
        }
    }

    async fn access(&self, caller: &Caller) -> Result<Access> {
        Access::load(self.storage, caller).await
    }
}

/// Run `$attempt` again while someone else keeps writing the same rows first.
macro_rules! until_written {
    ($attempt:expr) => {{
        let mut tried = 1;
        loop {
            match $attempt.await {
                Err($crate::Error::Conflict { .. }) if tried < $crate::operations::ATTEMPTS => tried += 1,
                result => break result,
            }
        }
    }};
}
use until_written;

/// Check a slug that someone typed. An empty one is none.
fn check_slug(slug: &str) -> Result<()> {
    let fits = |character: char| {
        character == '-' || (character.is_alphanumeric() && character.to_lowercase().eq(std::iter::once(character)))
    };
    if slug.chars().count() > 200 || !slug.chars().all(fits) || slug.starts_with('-') || slug.ends_with('-') {
        return Err(Error::Invalid(format!(
            "{:?} can't be the last part of an address: use at most 200 lowercase letters, digits and hyphens, with a \
             letter or digit first and last",
            slug.chars().take(60).collect::<String>()
        )));
    }
    Ok(())
}

/// A slug made from a title: `Our bread!` becomes `our-bread`. Letters of every language stay.
#[must_use]
pub fn slug_from(title: &str) -> String {
    let mut slug = String::new();
    for character in title.chars().flat_map(char::to_lowercase) {
        if character.is_alphanumeric() {
            slug.push(character);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let short: String = slug.chars().take(80).collect();
    short.trim_end_matches('-').to_owned()
}

#[cfg(test)]
mod tests {
    use super::{check_slug, slug_from};

    #[test]
    fn a_title_becomes_a_slug_that_fits() {
        for (title, slug) in [
            ("Our bread!", "our-bread"),
            ("  Blåbærsyltetøy & rømme ", "blåbærsyltetøy-rømme"),
            ("ÅPENT 10–16", "åpent-10-16"),
            ("🫐", ""),
            ("パン", "パン"),
            ("İstanbul", "i-stanbul"),
        ] {
            assert_eq!(slug_from(title), slug, "{title}");
            check_slug(slug).unwrap();
        }
        check_slug(&slug_from(&"word ".repeat(100))).unwrap();
        for bad in ["Bread", "a b", "a/b", "-a", "a-", "a?b", "../a", &"a".repeat(201)] {
            assert!(check_slug(bad).is_err(), "{bad}");
        }
    }
}
