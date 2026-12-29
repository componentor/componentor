//! Menus: trees of links, and where each shows (record 0013).
//!
//! A menu has two trees. People work on one of them, and visitors get the other until somebody publishes. An item that
//! points to an entry means it in every language, so it holds the entry's translation group.
//!
//! | Module | What it does |
//! |---|---|
//! | `tree` | reads, checks and moves items |
//! | `extras` | what an item can have besides a name and a place to lead to |
//! | `merge` | puts the changes of two people together, and takes one back |
//! | `location` | the places for menus, and what was chosen for each |

mod extras;
mod location;
mod merge;
mod tree;

pub use extras::{Extras, ExtrasEdit, MAX_ABOUT, Opens, SeenBy, Viewer};
pub(crate) use extras::{Texts, put_over, texts_to_json};
pub use location::{LOCATIONS, Location, Placement, Shows, Usual, location};
pub use merge::{Summary, compare, merge};
pub use tree::{
    ANYWHERE, Goes, MAX_ITEMS, MAX_LEVELS, MAX_NAME, MenuItem, Place, Step, Where, check, entries, places, put, put_at,
    step, take,
};
pub(crate) use tree::{copied, items_from_json, items_to_json};
pub use tree::{tidy_address, tidy_name};

use super::Reader;
use crate::record::{Kind, Record, Scalar};
use crate::{Error, Id, Result, Timestamp};

/// The most characters that the name of a menu has.
const LONGEST_NAME: usize = 100;

/// A menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Menu {
    /// Its id.
    pub id: Id,
    /// What people who work on the site call it. Visitors never see it.
    pub name: String,
    /// The draft: what people work on.
    pub items: Vec<MenuItem>,
    /// What visitors get.
    pub live: Vec<MenuItem>,
    /// When it was published last. `None` when it never was.
    pub published_at: Option<Timestamp>,
    /// Since when it's in the trash.
    pub trashed_at: Option<Timestamp>,
}

impl Menu {
    /// Whether visitors can see it, if a location has it.
    #[must_use]
    pub const fn is_live(&self) -> bool {
        self.published_at.is_some() && self.trashed_at.is_none()
    }

    /// Whether the draft says something else than what visitors get.
    #[must_use]
    pub fn has_changes(&self) -> bool {
        self.published_at.is_none() || self.items != self.live
    }

    /// The menu as a new record.
    #[must_use]
    pub fn to_record(&self) -> Record {
        self.write_into(Record::new(Kind::Menu, self.id))
    }

    /// The menu over its record.
    #[must_use]
    pub fn write_into(&self, record: Record) -> Record {
        let time = |at: Option<Timestamp>| at.map_or(Scalar::Null, Scalar::Timestamp);
        record
            .with("name", Scalar::Text(self.name.clone()))
            .with("items", Scalar::Json(items_to_json(&self.items)))
            .with("live", Scalar::Json(items_to_json(&self.live)))
            .with("published_at", time(self.published_at))
            .with("trashed_at", time(self.trashed_at))
    }

    /// Read a menu from its record.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when the record isn't a valid menu.
    pub fn from_record(record: &Record) -> Result<Self> {
        let read = Reader::new(record, Kind::Menu)?;
        Ok(Self {
            id: record.id,
            name: read.text("name")?,
            items: items_from_json(&read.json("items")?)?,
            live: items_from_json(&read.json("live")?)?,
            published_at: read.optional_time("published_at"),
            trashed_at: read.optional_time("trashed_at"),
        })
    }
}

/// `name`, as a person wrote it, when it can be a menu's.
pub(crate) fn check_menu_name(name: &str) -> Result<String> {
    let name = tidy_name(name);
    if name.is_empty() || name.chars().count() > LONGEST_NAME {
        return Err(Error::Invalid(format!(
            "the name of a menu has 1 to {LONGEST_NAME} characters"
        )));
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::{Extras, Goes, Menu, MenuItem, Opens, SeenBy, check_menu_name};
    use crate::{Id, Timestamp};

    #[test]
    fn a_menu_round_trips_through_its_record() {
        let item = MenuItem {
            id: Id::from_bytes([2; 16]),
            to: Goes::Entry(Id::from_bytes([3; 16])),
            names: [("nb".parse().unwrap(), "Brød".to_owned())].into(),
            extras: Extras {
                about: [("nb".parse().unwrap(), "Bakt i dag".to_owned())].into(),
                picture: Some(Id::from_bytes([5; 16])),
                icon: Some("bread".into()),
                icon_only: true,
                new_tab: true,
                opens: Opens::Panel,
                seen_by: SeenBy::Roles(["editor".to_owned()].into()),
            },
            items: vec![MenuItem {
                id: Id::from_bytes([4; 16]),
                to: Goes::Address("https://e.com".into()),
                names: [("en".parse().unwrap(), "Elsewhere".to_owned())].into(),
                extras: Extras::default(),
                items: Vec::new(),
            }],
        };
        let mut menu = Menu {
            id: Id::from_bytes([1; 16]),
            name: "Main".into(),
            items: vec![item],
            live: Vec::new(),
            published_at: None,
            trashed_at: None,
        };
        assert_eq!(Menu::from_record(&menu.to_record()).unwrap(), menu);
        assert!(menu.has_changes() && !menu.is_live());
        menu.live = menu.items.clone();
        menu.published_at = Some(Timestamp::from_unix_millis(5));
        assert_eq!(Menu::from_record(&menu.to_record()).unwrap(), menu);
        assert!(!menu.has_changes() && menu.is_live());
    }

    #[test]
    fn a_menu_has_a_name() {
        assert_eq!(check_menu_name(" Main\nmenu ").unwrap(), "Main menu");
        assert!(check_menu_name(" \u{202E} ").is_err());
        assert!(check_menu_name(&"a".repeat(101)).is_err());
    }
}
