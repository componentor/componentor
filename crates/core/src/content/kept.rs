//! What people have kept of the changes that AI tools made to a post (record 0006, decision 17).
//!
//! Which changes there are, and what they did, is in the history. This only says how far in the history someone
//! has said yes: for the whole post, and for single places in it. What AI tools did after that is marked.

use std::collections::BTreeMap;

use serde_json::Value as Json;

use super::Reader;
use crate::changeset::conflict;
use crate::ports::{Clock, Rng, Storage};
use crate::record::{Kind, Record, Scalar};
use crate::{ChangeSetBuilder, Guard, Hlc, Id, Query, Result};

/// How far everything in a post is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    /// The id of the post.
    pub id: Id,
    /// The last change up to which everything is kept.
    pub until: Option<Hlc>,
    /// The last change that is kept in each of these places.
    pub places: BTreeMap<String, Hlc>,
}

impl Kept {
    /// Nothing is kept yet.
    #[must_use]
    pub const fn nothing(id: Id) -> Self {
        Self {
            id,
            until: None,
            places: BTreeMap::new(),
        }
    }

    /// Whether what the change at `hlc` did in `place` is kept.
    #[must_use]
    pub fn has(&self, place: &str, hlc: Hlc) -> bool {
        self.until.max(self.places.get(place).copied()) >= Some(hlc)
    }

    /// Keep everything up to the change at `hlc`.
    pub fn keep_all(&mut self, hlc: Hlc) {
        self.until = self.until.max(Some(hlc));
        self.places.retain(|_, kept| *kept > hlc);
    }

    /// Keep what was done in `place` up to the change at `hlc`.
    pub fn keep(&mut self, place: String, hlc: Hlc) {
        if !self.has(&place, hlc) {
            self.places.insert(place, hlc);
        }
    }

    /// Read a row.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`](crate::Error::Invalid) when it doesn't hold one.
    pub fn from_record(record: &Record) -> Result<Self> {
        let read = Reader::new(record, Kind::Kept)?;
        let until = match read.text("everything_until")?.as_str() {
            "" => None,
            until => Some(until.parse()?),
        };
        let Json::Object(places) = read.json("places")? else {
            return Err(read.wrong("places"));
        };
        let places = places.into_iter().map(|(place, hlc)| {
            let hlc = hlc.as_str().ok_or_else(|| read.wrong("places"))?;
            Ok((place, hlc.parse()?))
        });
        Ok(Self {
            id: record.id,
            until,
            places: places.collect::<Result<_>>()?,
        })
    }

    fn write_into(&self, record: Record) -> Record {
        let until = self.until.map(|hlc| hlc.to_string()).unwrap_or_default();
        let places = self.places.iter();
        let places = places.map(|(place, hlc)| (place.clone(), hlc.to_string().into()));
        record
            .with("everything_until", Scalar::Text(until))
            .with("places", Scalar::Json(Json::Object(places.collect())))
    }
}

/// What is kept in the post `id`, with its row if it has one.
///
/// # Errors
///
/// Returns an error when storage fails.
pub async fn load<S: Storage>(storage: &S, id: Id) -> Result<(Kept, Option<Record>)> {
    match storage.load(Kind::Kept, id).await? {
        None => Ok((Kept::nothing(id), None)),
        Some(record) => Ok((Kept::from_record(&record)?, Some(record))),
    }
}

/// Write `kept` over `before`, or as a new row.
pub(crate) fn put<C: Clock, R: Rng>(
    builder: &mut ChangeSetBuilder<'_, C, R>,
    before: Option<&Record>,
    kept: &Kept,
) -> Result<()> {
    match before {
        Some(before) => builder.update(before, kept.write_into(before.clone()))?,
        None => builder.insert(kept.write_into(Record::new(Kind::Kept, kept.id)))?,
    };
    Ok(())
}

/// Delete what is known about the post `id`, which is being deleted.
pub(super) async fn forget<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    id: Id,
) -> Result<()> {
    if let Some(record) = storage.load(Kind::Kept, id).await? {
        builder.delete(&record)?;
    }
    // One that someone writes meanwhile would be left behind.
    let query = Query::new(Kind::Kept).column_eq("id", Scalar::Id(id));
    builder.require(Guard::new(query, vec![], conflict(Kind::Post, id)))?;
    Ok(())
}
