//! Taxonomies: the ways a site sorts its entries, such as categories and tags (record 0002, decision 4).
//! They are data, whether they come from code or the admin.

use serde_json::{Value as Json, json};

use super::{Reader, all, field_group};
use crate::changeset::conflict;
use crate::ports::{Clock, Rng, Storage};
use crate::record::{Kind, Record, Scalar};
use crate::schema::Location;
use crate::{ChangeSetBuilder, Error, Guard, Id, Query, Result};

/// One way to sort entries.
#[derive(Debug, Clone, PartialEq)]
pub struct Taxonomy {
    /// The row's id.
    pub id: Id,
    /// Its name in addresses and code, such as `category`. Terms refer to it, so it never changes.
    pub name: String,
    /// The names people see, such as `{"singular": "Category", "plural": "Categories"}`.
    pub labels: Json,
    /// Whether a term can be under another.
    pub hierarchical: bool,
    /// Which entries can have its terms. Post types for now.
    pub applies_to: Vec<Location>,
    /// Other settings.
    pub settings: Json,
    /// Who made it, such as `admin`, `core` or a plugin.
    pub source: String,
}

impl Taxonomy {
    /// A taxonomy for no entries yet, made in the admin.
    #[must_use]
    pub fn new(id: Id, name: &str, plural: &str) -> Self {
        Self {
            id,
            name: name.to_owned(),
            labels: json!({ "plural": plural }),
            hierarchical: false,
            applies_to: Vec::new(),
            settings: json!({}),
            source: "admin".into(),
        }
    }

    /// The taxonomy as a new record.
    #[must_use]
    pub fn to_record(&self) -> Record {
        self.write_into(Record::new(Kind::Taxonomy, self.id))
    }

    /// Write this taxonomy's values into `record`, keeping its version, times and clocks.
    #[must_use]
    pub fn write_into(&self, record: Record) -> Record {
        let applies_to = self.applies_to.iter().map(Location::to_json).collect();
        record
            .with("name", Scalar::Text(self.name.clone()))
            .with("labels", Scalar::Json(self.labels.clone()))
            .with("hierarchical", Scalar::Bool(self.hierarchical))
            .with("applies_to", Scalar::Json(applies_to))
            .with("settings", Scalar::Json(self.settings.clone()))
            .with("source", Scalar::Text(self.source.clone()))
    }

    /// Read a taxonomy from its record.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when the record isn't a valid taxonomy.
    pub fn from_record(record: &Record) -> Result<Self> {
        let read = Reader::new(record, Kind::Taxonomy)?;
        Ok(Self {
            id: record.id,
            name: read.text("name")?,
            labels: read.json("labels")?,
            hierarchical: read.bool("hierarchical")?,
            applies_to: field_group::read_locations(&read.json("applies_to")?),
            settings: read.json("settings")?,
            source: read.text("source")?,
        })
    }

    fn check(&self) -> Result<()> {
        if !super::is_name(&self.name, 32) {
            return Err(Error::Invalid(format!(
                "`{}` can't be a taxonomy's name: use at most 32 lowercase letters, digits, hyphens and underscores, \
                 starting with a letter",
                self.name
            )));
        }
        if !self.labels.is_object() || !self.settings.is_object() {
            return Err(Error::Invalid(
                "the labels and settings of a taxonomy must be objects".into(),
            ));
        }
        let other = |place: &&Location| !matches!(place, Location::PostType(_));
        if let Some(place) = self.applies_to.iter().find(other) {
            return Err(Error::Invalid(format!(
                "a taxonomy can only be for post types yet, not for {place}"
            )));
        }
        Ok(())
    }
}

/// Every taxonomy of the site, by name.
///
/// # Errors
///
/// Returns an error when storage fails or a stored row isn't valid.
pub async fn list<S: Storage>(storage: &S) -> Result<Vec<Taxonomy>> {
    let records = all(storage, Query::new(Kind::Taxonomy).order_by("name", false)).await?;
    records.iter().map(Taxonomy::from_record).collect()
}

/// The taxonomy called `name` with its record, or `None`.
///
/// # Errors
///
/// Returns an error when storage fails or the stored row isn't a valid taxonomy.
pub async fn find<S: Storage>(storage: &S, name: &str) -> Result<Option<(Taxonomy, Record)>> {
    let query = Query::new(Kind::Taxonomy).column_eq("name", Scalar::Text(name.to_owned()));
    let found = storage.query(&query.limit(1)).await?.records.pop();
    found
        .map(|record| Ok((Taxonomy::from_record(&record)?, record)))
        .transpose()
}

/// Create a taxonomy. A second one with the same name fails with [`Error::Duplicate`] when the changeset
/// is applied.
///
/// # Errors
///
/// Returns [`Error::Invalid`] when the taxonomy isn't valid.
pub fn create<C: Clock, R: Rng>(builder: &mut ChangeSetBuilder<'_, C, R>, taxonomy: &Taxonomy) -> Result<()> {
    taxonomy.check()?;
    builder.insert(taxonomy.to_record())?;
    Ok(())
}

/// Change a taxonomy. Its terms and the entries that have them stay as they are, also when it's no longer
/// for those entries or no longer hierarchical. New ones follow the new settings.
///
/// # Errors
///
/// Returns [`Error::Invalid`] when the taxonomy isn't valid, or its name would change.
pub fn save<C: Clock, R: Rng>(
    builder: &mut ChangeSetBuilder<'_, C, R>,
    before: &Record,
    after: &Taxonomy,
) -> Result<()> {
    let old = Taxonomy::from_record(before)?;
    after.check()?;
    if after.name != old.name {
        return Err(Error::Invalid(format!(
            "terms refer to the taxonomy as `{}`, so its name can't change",
            old.name
        )));
    }
    builder.update(before, after.write_into(before.clone()))?;
    Ok(())
}

/// Delete a taxonomy that has no terms.
///
/// # Errors
///
/// Returns [`Error::Invalid`] when it has terms, or an error when storage fails.
pub async fn delete<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    before: &Record,
) -> Result<()> {
    let taxonomy = Taxonomy::from_record(before)?;
    let terms = Query::new(Kind::Term).column_eq("taxonomy", Scalar::Text(taxonomy.name.clone()));
    if !storage.query(&terms.clone().limit(1)).await?.records.is_empty() {
        return Err(Error::Invalid(format!(
            "the taxonomy `{}` has terms. Delete them first",
            taxonomy.name
        )));
    }
    builder.require(Guard::new(terms, vec![], conflict(Kind::Taxonomy, taxonomy.id)))?;
    builder.delete(before)?;
    Ok(())
}

/// The taxonomy called `name`. The changeset may only be written while it's as it was read.
pub(super) async fn require<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    name: &str,
) -> Result<Taxonomy> {
    let found = find(storage, name).await?;
    let (taxonomy, record) =
        found.ok_or_else(|| Error::Invalid(format!("the site doesn't have the taxonomy `{name}`")))?;
    builder.require(Guard::unchanged(&record))?;
    Ok(taxonomy)
}
