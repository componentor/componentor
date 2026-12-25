//! Field groups: the fields people, plugins and AI tools define, and where they apply (record 0001,
//! decision 22, and record 0002, decisions 4 and 9).
//!
//! Changing a definition never changes a value. A value whose field is gone, or holds something else
//! now, stays until someone changes it (see [`schema`](crate::schema)). Converting values, such as for a
//! new name, belongs to managed schema changes (record 0002, decision 8), which come later.

use serde_json::Value as Json;

use super::{Reader, all};
use crate::changeset::conflict;
use crate::ports::{Clock, Rng, Storage};
use crate::query::{Comparison, Filter, Target};
use crate::record::{Kind, Record, Scalar};
use crate::schema::{CONTENT, Field, FieldType, Location};
use crate::{ChangeSetBuilder, Error, Guard, Id, Query, Result};

/// The most field groups on a site. Every save reads them, and checks that they are still the same.
pub const MAX_GROUPS: usize = 500;

/// Some fields that belong together, and which entries have them.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldGroup {
    /// The row's id.
    pub id: Id,
    /// Its name in exports and code, such as `recipe_details`. It never changes.
    pub name: String,
    /// The name people see.
    pub title: String,
    /// Which entries have the fields: those at any of these. Nothing, when there are none.
    pub locations: Vec<Location>,
    /// The fields, in order.
    pub fields: Vec<Field>,
    /// Who made it, such as `admin`, `core` or a plugin.
    pub source: String,
    /// Goes up by one when the fields or locations change.
    pub schema_version: i64,
    /// The hash of its exported file, once it has one.
    pub sync_hash: Option<String>,
}

impl FieldGroup {
    /// A group without fields, made in the admin.
    #[must_use]
    pub fn new(id: Id, name: &str, title: &str) -> Self {
        Self {
            id,
            name: name.to_owned(),
            title: title.to_owned(),
            locations: Vec::new(),
            fields: Vec::new(),
            source: "admin".into(),
            schema_version: 1,
            sync_hash: None,
        }
    }

    /// The group as a new record.
    #[must_use]
    pub fn to_record(&self) -> Record {
        self.write_into(Record::new(Kind::FieldGroup, self.id))
    }

    /// Write this group's values into `record`, keeping its version, times and clocks.
    #[must_use]
    pub fn write_into(&self, record: Record) -> Record {
        record
            .with("name", Scalar::Text(self.name.clone()))
            .with("title", Scalar::Text(self.title.clone()))
            .with(
                "locations",
                Scalar::Json(self.locations.iter().map(Location::to_json).collect()),
            )
            .with("definitions", Scalar::Json(self.definitions()))
            .with("source", Scalar::Text(self.source.clone()))
            .with("schema_version", Scalar::Int(self.schema_version))
            .with("sync_hash", self.sync_hash.clone().map_or(Scalar::Null, Scalar::Text))
    }

    /// Read a group from its record. What a newer version added to it is passed over.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when the record isn't a valid field group.
    pub fn from_record(record: &Record) -> Result<Self> {
        let read = Reader::new(record, Kind::FieldGroup)?;
        let name = read.text("name")?;
        let fields = Field::read_stored(&read.json("definitions")?)
            .map_err(|error| Error::Invalid(format!("the field group `{name}`: {error}")))?;
        Ok(Self {
            id: record.id,
            title: read.text("title")?,
            locations: read_locations(&read.json("locations")?),
            fields,
            source: read.text("source")?,
            schema_version: read.int("schema_version")?,
            sync_hash: match record.get("sync_hash") {
                Some(Scalar::Text(hash)) => Some(hash.clone()),
                _ => None,
            },
            name,
        })
    }

    fn definitions(&self) -> Json {
        self.fields.iter().map(Field::to_json).collect()
    }

    /// Check what the types can't, by reading the definitions as if someone just wrote them.
    fn check(&mut self) -> Result<()> {
        if !super::is_name(&self.name, 64) {
            return Err(Error::Invalid(format!(
                "`{}` can't be a field group's name: use lowercase letters, digits, hyphens and underscores, starting \
                 with a letter",
                self.name
            )));
        }
        if self.title.trim().is_empty() {
            return Err(Error::Invalid("a field group needs a title".into()));
        }
        self.locations.sort();
        self.locations.dedup();
        let wrong = |error| Error::Invalid(format!("the field group `{}`: {error}", self.name));
        self.fields = Field::read_new(&self.definitions()).map_err(wrong)?;
        if let Some(content) = self.fields.iter().find(|field| field.name == CONTENT) {
            for location in &self.locations {
                let of_post = matches!(location, Location::PostType(_));
                if of_post != (content.ty == FieldType::Page) {
                    return Err(Error::Invalid(format!(
                        "the field group `{}`: `{CONTENT}` of {location} {} be of the type `page`",
                        self.name,
                        if of_post { "must" } else { "can't" }
                    )));
                }
            }
        }
        Ok(())
    }
}

/// The locations in a stored list. Ones that a newer version added are for entries this one doesn't have.
pub(super) fn read_locations(json: &Json) -> Vec<Location> {
    let list = json.as_array().map(Vec::as_slice).unwrap_or_default();
    list.iter()
        .filter_map(|location| Location::from_json(location).ok())
        .collect()
}

/// Every field group's record.
pub(super) async fn all_records<S: Storage>(storage: &S) -> Result<Vec<Record>> {
    all(storage, Query::new(Kind::FieldGroup)).await
}

/// The field group with `id`, with its record, or `None`.
///
/// # Errors
///
/// Returns an error when storage fails or the stored row isn't a valid field group.
pub async fn load<S: Storage>(storage: &S, id: Id) -> Result<Option<(FieldGroup, Record)>> {
    match storage.load(Kind::FieldGroup, id).await? {
        Some(record) => Ok(Some((FieldGroup::from_record(&record)?, record))),
        None => Ok(None),
    }
}

/// Every field group of the site.
///
/// # Errors
///
/// Returns an error when storage fails or a stored row isn't a valid field group.
pub async fn list<S: Storage>(storage: &S) -> Result<Vec<FieldGroup>> {
    all_records(storage)
        .await?
        .iter()
        .map(FieldGroup::from_record)
        .collect()
}

/// Create a field group. A second one with the same name fails with [`Error::Duplicate`] when the
/// changeset is applied.
///
/// Entries in the same changeset are still checked against the fields from before it, so they belong in
/// the next one.
///
/// # Errors
///
/// Returns [`Error::Invalid`] when a definition is wrong, or an entry would have two fields with the same
/// name.
pub async fn create<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    mut group: FieldGroup,
) -> Result<()> {
    group.check()?;
    group.schema_version = 1;
    check_others(storage, builder, &group).await?;
    builder.insert(group.to_record())?;
    Ok(())
}

/// Save `after` over `before`, the group as read. No value of any entry changes.
///
/// # Errors
///
/// Returns [`Error::Invalid`] when a definition is wrong, an entry would have two fields with the same
/// name, the group's name would change, or a newer version of the program wrote something in it that
/// saving would lose.
pub async fn save<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    before: &Record,
    after: &FieldGroup,
) -> Result<()> {
    let old = FieldGroup::from_record(before)?;
    if old.write_into(before.clone()) != *before {
        return Err(Error::Invalid(format!(
            "a newer version of Componentor changed the field group `{}`. Upgrade to change it",
            old.name
        )));
    }
    if after.name != old.name {
        return Err(Error::Invalid(format!(
            "exports and code know the field group as `{}`, so its name can't change",
            old.name
        )));
    }
    let mut after = after.clone();
    after.check()?;
    let changes = after.fields != old.fields || after.locations != old.locations;
    after.schema_version = old.schema_version + i64::from(changes);
    if changes {
        check_others(storage, builder, &after).await?;
    }
    builder.update(before, after.write_into(before.clone()))?;
    Ok(())
}

/// Delete a field group. The values of its fields stay in the entries, and come back into use if fields
/// with their names are defined again.
///
/// # Errors
///
/// Returns [`Error::Invalid`] when `before` can't be deleted.
pub fn delete<C: Clock, R: Rng>(builder: &mut ChangeSetBuilder<'_, C, R>, before: &Record) -> Result<()> {
    builder.delete(before)?;
    Ok(())
}

/// No entry may have two fields with the same name, also when two people save groups at once.
async fn check_others<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    group: &FieldGroup,
) -> Result<()> {
    let others = Query::new(Kind::FieldGroup).filter(Filter::Compare {
        target: Target::Column("id".into()),
        comparison: Comparison::Ne,
        value: Scalar::Id(group.id),
    });
    let records = all(storage, others.clone()).await?;
    if records.len() >= MAX_GROUPS {
        return Err(Error::Invalid(format!("a site has at most {MAX_GROUPS} field groups")));
    }
    for record in &records {
        let other = FieldGroup::from_record(record)?;
        let Some(place) = group.locations.iter().find(|place| other.locations.contains(place)) else {
            continue;
        };
        let twice = |field: &&Field| other.fields.iter().any(|known| known.name == field.name);
        if let Some(field) = group.fields.iter().find(twice) {
            return Err(Error::Invalid(format!(
                "{place} has a field `{}` already, from the field group `{}`",
                field.name, other.name
            )));
        }
    }
    builder.require(Guard::still(others, &records, conflict(Kind::FieldGroup, group.id)))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::FieldGroup;
    use crate::Id;
    use crate::record::Scalar;
    use crate::schema::{Field, Location};

    fn group() -> FieldGroup {
        let mut group = FieldGroup::new(Id::from_bytes([1; 16]), "recipe_details", "Details");
        group.locations = vec![Location::PostType("recipe".into())];
        group.fields = Field::read_new(&json!([{ "name": "price", "type": "number", "min": 0 }])).unwrap();
        group
    }

    #[test]
    fn a_group_round_trips_through_its_record() {
        let mut group = group();
        assert_eq!(FieldGroup::from_record(&group.to_record()).unwrap(), group);
        group.sync_hash = Some("abc".into());
        let record = group.to_record();
        record.validate().unwrap();
        assert_eq!(FieldGroup::from_record(&record).unwrap(), group);
        assert!(FieldGroup::from_record(&record.with("definitions", Scalar::Json(json!({})))).is_err());
    }

    #[test]
    fn a_group_needs_a_name_a_title_and_fields_that_make_sense() {
        group().check().unwrap();
        for (name, title) in [("", "x"), ("Recipe", "x"), ("a b", "x"), ("a", " ")] {
            let mut group = group();
            (group.name, group.title) = (name.into(), title.into());
            assert!(group.check().is_err(), "{name:?} {title:?}");
        }
        let mut twice = group();
        twice.fields.extend(group().fields);
        let error = twice.check().unwrap_err().to_string();
        assert_eq!(error, "the field group `recipe_details`: two fields are called `price`");
    }
}
