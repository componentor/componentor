//! The places for menus. Each has a row for what was chosen, and one more for each language that has its own.

use std::fmt;
use std::str::FromStr;

use super::super::{Reader, optional_id};
use crate::record::{Kind, Record, Scalar};
use crate::{Error, Id, LanguageTag, Result};

/// What a place shows when nobody has chosen anything for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Usual {
    /// The published pages that are under no other, at most this many.
    Pages(u32),
    /// Nothing.
    Nothing,
}

/// A place on the public pages that a menu can be in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Location {
    /// Its name in the database, the API and the texts of the dashboard.
    pub name: &'static str,
    /// What it shows when nobody has chosen.
    pub usual: Usual,
}

/// The places of the built-in look. A theme will declare its own.
pub const LOCATIONS: [Location; 2] = [
    Location {
        name: "header",
        usual: Usual::Pages(8),
    },
    Location {
        name: "footer",
        usual: Usual::Nothing,
    },
];

/// The location with this name, if the site has it now.
#[must_use]
pub fn location(name: &str) -> Option<&'static Location> {
    LOCATIONS.iter().find(|location| location.name == name)
}

/// What was chosen for a location.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shows {
    /// This menu, once it's published.
    Menu(Id),
    /// Nothing at all.
    Nothing,
    /// The usual: for a language what every language has, and for every language what the location shows by itself.
    Usual,
}

impl fmt::Display for Shows {
    /// As it's asked for and answered: the id of a menu, `nothing` or `usual`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Menu(menu) => menu.fmt(f),
            Self::Nothing => f.write_str("nothing"),
            Self::Usual => f.write_str("usual"),
        }
    }
}

impl FromStr for Shows {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        match text {
            "nothing" => Ok(Self::Nothing),
            "usual" => Ok(Self::Usual),
            id => id
                .parse()
                .map(Self::Menu)
                .map_err(|_| Error::Invalid("`shows` must be the id of a menu, `nothing` or `usual`".into())),
        }
    }
}

/// The row of a location, for one language or for all that have none of their own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    /// The row's id.
    pub id: Id,
    /// The name of the location. It can be one that the site doesn't have at the moment.
    pub location: String,
    /// The language. `None` for every language without a row of its own.
    pub language: Option<LanguageTag>,
    /// What was chosen.
    pub shows: Shows,
}

impl Placement {
    /// It as a new record.
    #[must_use]
    pub fn to_record(&self) -> Record {
        self.write_into(Record::new(Kind::MenuLocation, self.id))
    }

    /// It over its record.
    #[must_use]
    pub fn write_into(&self, record: Record) -> Record {
        let (shows, menu) = match self.shows {
            Shows::Menu(menu) => ("menu", Some(menu)),
            Shows::Nothing => ("nothing", None),
            Shows::Usual => ("usual", None),
        };
        let language = self.language.as_ref().map(LanguageTag::as_str).unwrap_or_default();
        record
            .with("location", Scalar::Text(self.location.clone()))
            .with("language", Scalar::Text(language.to_owned()))
            .with("shows", Scalar::Text(shows.into()))
            .with("menu_id", optional_id(menu))
    }

    /// Read it from its record.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`](crate::Error::Invalid) when the record isn't one.
    pub fn from_record(record: &Record) -> Result<Self> {
        let read = Reader::new(record, Kind::MenuLocation)?;
        let language = read.text("language")?;
        Ok(Self {
            id: record.id,
            location: read.text("location")?,
            language: (!language.is_empty()).then(|| language.parse()).transpose()?,
            shows: match read.text("shows")?.as_str() {
                "menu" => Shows::Menu(read.id("menu_id")?),
                "nothing" => Shows::Nothing,
                "usual" => Shows::Usual,
                _ => return Err(read.wrong("shows")),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Placement, Shows};
    use crate::Id;

    #[test]
    fn what_was_chosen_round_trips_through_its_record() {
        let id = Id::from_bytes([1; 16]);
        for shows in [Shows::Menu(id), Shows::Nothing, Shows::Usual] {
            for language in [None, Some("nb".parse().unwrap())] {
                let placement = Placement {
                    id,
                    location: "header".into(),
                    language,
                    shows,
                };
                assert_eq!(Placement::from_record(&placement.to_record()).unwrap(), placement);
            }
        }
    }
}
