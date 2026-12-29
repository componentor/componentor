//! The icon sets of a site, and the icons in them (record 0014).
//!
//! A set is for the whole site. What shows an icon has the icon's id, so it stays when somebody gives the icon another
//! drawing or the set another name.

use std::collections::{BTreeMap, BTreeSet};

use super::menu::tidy_name;
use super::{Reader, all_with_ids};
use crate::icons::{Drawing, find};
use crate::page::Icons;
use crate::ports::Storage;
use crate::record::{Kind, Record, Scalar};
use crate::{Error, Id, Result};

/// The most characters of a set's name and of an icon's.
pub const MAX_NAME: usize = 100;
/// How many icons one set has at most.
pub const MOST_ICONS: usize = 1_000;
/// How many sets a site has at most.
pub const MOST_SETS: usize = 50;

/// An icon set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconSet {
    /// Its id.
    pub id: Id,
    /// What people call it.
    pub name: String,
    /// How many icons it has. Every icon that comes or goes changes it, so two people can't do that at the same moment.
    pub count: usize,
}

/// An icon that people brought.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnIcon {
    /// Its id.
    pub id: Id,
    /// The set that it's in.
    pub set: Id,
    /// What it's called. No two in a set have the same name.
    pub name: String,
    /// What is drawn. `None` when what is stored isn't a drawing, which only a restore or an import can bring.
    pub drawing: Option<Drawing>,
}

impl IconSet {
    /// It as a new record.
    #[must_use]
    pub fn to_record(&self) -> Record {
        self.write_into(Record::new(Kind::IconSet, self.id))
    }

    /// It over its record.
    #[must_use]
    pub fn write_into(&self, record: Record) -> Record {
        record
            .with("name", Scalar::Text(self.name.clone()))
            .with("icons", Scalar::Int(i64::try_from(self.count).unwrap_or(i64::MAX)))
    }

    /// Read it from its record.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when the record isn't one.
    pub fn from_record(record: &Record) -> Result<Self> {
        let read = Reader::new(record, Kind::IconSet)?;
        Ok(Self {
            id: record.id,
            name: read.text("name")?,
            count: usize::try_from(read.int("icons")?).unwrap_or(0),
        })
    }
}

impl OwnIcon {
    /// It as a new record.
    #[must_use]
    pub fn to_record(&self) -> Record {
        self.write_into(Record::new(Kind::Icon, self.id))
    }

    /// It over its record.
    #[must_use]
    pub fn write_into(&self, record: Record) -> Record {
        let record = record
            .with("set_id", Scalar::Id(self.set))
            .with("name", Scalar::Text(self.name.clone()));
        match &self.drawing {
            Some(drawing) => record.with("drawing", Scalar::Json(drawing.to_json())),
            None => record,
        }
    }

    /// Read it from its record.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when the record isn't one.
    pub fn from_record(record: &Record) -> Result<Self> {
        let read = Reader::new(record, Kind::Icon)?;
        Ok(Self {
            id: record.id,
            set: read.id("set_id")?,
            name: read.text("name")?,
            drawing: Drawing::from_json(&read.json("drawing")?),
        })
    }
}

/// `name`, as a person wrote it, when it can be a set's or an icon's.
pub(crate) fn check_name(name: &str) -> Result<String> {
    let name = tidy_name(name);
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return Err(Error::Invalid(format!("the name has 1 to {MAX_NAME} characters")));
    }
    Ok(name)
}

/// What an icon is called after its file: `icons/arrow-left.svg` is `arrow left`. Empty when the file has no name.
#[must_use]
pub fn name_of_file(file: &str) -> String {
    let file = file.rsplit(['/', '\\']).next().unwrap_or_default();
    let name = match file.rsplit_once('.') {
        Some((name, end)) if end.eq_ignore_ascii_case("svg") => name,
        _ => file,
    };
    let name = tidy_name(&name.replace(['-', '_', '.'], " "));
    let name: String = name.chars().take(MAX_NAME).collect();
    name.trim_end().to_owned()
}

/// The id of an icon of the site's own, when `icon` names one and not one of ours.
#[must_use]
pub fn own_icon(icon: &str) -> Option<Id> {
    if find(icon).is_some() {
        return None;
    }
    icon.parse().ok()
}

/// The icons with these ids, for whoever shows something with them.
///
/// # Errors
///
/// Returns an error when storage fails or a stored row isn't a valid icon.
pub(crate) async fn shown_with<S: Storage>(storage: &S, ids: impl IntoIterator<Item = Id>) -> Result<Icons> {
    let ids: BTreeSet<Id> = ids.into_iter().collect();
    let there = icons_with_ids(storage, ids.iter().copied()).await?;
    Ok(Icons::new(ids, there))
}

/// The icons with these ids. Those that are gone are left out.
///
/// # Errors
///
/// Returns an error when storage fails or a stored row isn't a valid icon.
pub async fn icons_with_ids<S: Storage>(
    storage: &S,
    ids: impl IntoIterator<Item = Id>,
) -> Result<BTreeMap<Id, OwnIcon>> {
    let ids: BTreeSet<Id> = ids.into_iter().collect();
    if ids.is_empty() {
        return Ok(BTreeMap::new());
    }
    let records = all_with_ids(storage, Kind::Icon, ids).await?;
    let icons = records
        .iter()
        .map(|record| Ok((record.id, OwnIcon::from_record(record)?)));
    icons.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icons::Part;

    #[test]
    fn a_file_names_its_icon() {
        for (file, name) in [
            ("arrow-left.svg", "arrow left"),
            ("set/24px/Arrow_Left.SVG", "Arrow Left"),
            ("..\\..\\x.svg", "x"),
            ("Brød.svg", "Brød"),
            (".svg", ""),
            ("", ""),
            ("a.b.svg", "a b"),
        ] {
            assert_eq!(name_of_file(file), name, "{file}");
        }
        assert_eq!(name_of_file(&"å".repeat(300)).chars().count(), MAX_NAME);
    }

    #[test]
    fn icons_round_trip_through_their_records() {
        let id = |byte| Id::from_bytes([byte; 16]);
        let set = IconSet {
            id: id(1),
            name: "Ours".into(),
            count: 3,
        };
        assert_eq!(IconSet::from_record(&set.to_record()).unwrap(), set);
        let path = Part::new("path", [("d", "M0 0h9v9z".to_owned())], Vec::new()).unwrap();
        let icon = OwnIcon {
            id: id(2),
            set: id(1),
            name: "square".into(),
            drawing: Drawing::new("0 0 9 9", vec![path]).ok(),
        };
        assert!(icon.drawing.is_some());
        assert_eq!(OwnIcon::from_record(&icon.to_record()).unwrap(), icon);
        // Nothing of what isn't a drawing gets any further.
        let bad = serde_json::json!({ "seen": "0 0 9 9", "colors": false, "parts": [{ "script": {} }] });
        let record = icon.to_record().with("drawing", Scalar::Json(bad));
        assert_eq!(OwnIcon::from_record(&record).unwrap().drawing, None);
        assert_eq!(own_icon(&id(2).to_string()), Some(id(2)));
        assert_eq!((own_icon("cart"), own_icon("no-such")), (None, None));
    }
}
