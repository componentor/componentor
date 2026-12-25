//! What the entries of the site point at: with their relation fields (record 0002, decision 4), and the pictures that they
//! use (record 0009, decision 25).
//!
//! The values themselves are in the entries' fields. This is an index of them, written in the same
//! changeset, which answers what points at an entry. The answer is the same when that entry is in the
//! trash or deleted, because the index belongs to the entry that points.

use std::collections::BTreeMap;

use serde_json::Map;

use super::{Reader, all};
use crate::ports::{Clock, Rng, Storage};
use crate::record::{Kind, Record, Scalar};
use crate::schema::{Field, FieldType, Fields};
use crate::{ChangeSetBuilder, Id, Query, Result};

/// One entry that points at another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relation {
    /// The row's id.
    pub id: Id,
    /// The kind of the entry that points.
    pub from_kind: Kind,
    /// The entry that points.
    pub from_id: Id,
    /// The field it points with, with the fields and layouts that one is inside, such as
    /// `ingredients.product`.
    pub field: String,
    /// The kind of the entry it points at.
    pub to_kind: Kind,
    /// The entry it points at, which may be deleted.
    pub to_id: Id,
    /// Its place among what the field points at. A field that points at it twice counts once.
    pub position: i64,
}

impl Relation {
    /// The relation as a new record.
    #[must_use]
    pub fn to_record(&self) -> Record {
        Record::new(Kind::Relation, self.id)
            .with("from_kind", Scalar::Text(self.from_kind.as_str().into()))
            .with("from_id", Scalar::Id(self.from_id))
            .with("field", Scalar::Text(self.field.clone()))
            .with("to_kind", Scalar::Text(self.to_kind.as_str().into()))
            .with("to_id", Scalar::Id(self.to_id))
            .with("position", Scalar::Int(self.position))
    }

    /// Read a relation from its record.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`](crate::Error::Invalid) when the record isn't a valid relation.
    pub fn from_record(record: &Record) -> Result<Self> {
        let read = Reader::new(record, Kind::Relation)?;
        Ok(Self {
            id: record.id,
            from_kind: read.text("from_kind")?.parse()?,
            from_id: read.id("from_id")?,
            field: read.text("field")?,
            to_kind: read.text("to_kind")?.parse()?,
            to_id: read.id("to_id")?,
            position: read.int("position")?,
        })
    }
}

/// Every field that points at the entry of `kind` with `id`, whether that entry is still there or not.
///
/// # Errors
///
/// Returns an error when storage fails or a stored row isn't a valid relation.
pub async fn pointing_at<S: Storage>(storage: &S, kind: Kind, id: Id) -> Result<Vec<Relation>> {
    let query = Query::new(Kind::Relation)
        .column_eq("to_kind", Scalar::Text(kind.as_str().into()))
        .column_eq("to_id", Scalar::Id(id));
    all(storage, query).await?.iter().map(Relation::from_record).collect()
}

/// Everything that the fields of the entry of `kind` with `id` point at.
///
/// # Errors
///
/// Returns an error when storage fails or a stored row isn't a valid relation.
pub async fn pointing_from<S: Storage>(storage: &S, kind: Kind, id: Id) -> Result<Vec<Relation>> {
    records(storage, kind, id)
        .await?
        .iter()
        .map(Relation::from_record)
        .collect()
}

async fn records<S: Storage>(storage: &S, kind: Kind, id: Id) -> Result<Vec<Record>> {
    let query = Query::new(Kind::Relation)
        .column_eq("from_kind", Scalar::Text(kind.as_str().into()))
        .column_eq("from_id", Scalar::Id(id));
    all(storage, query).await
}

/// Bring the index in line with the fields of `after`.
///
/// What an entry pointed at with a field that is no longer defined stays, as long as the value does.
pub(super) async fn index<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    schema: &Fields,
    before: Option<&Record>,
    after: &Record,
) -> Result<()> {
    let empty = Map::new();
    let (kind, id) = (after.kind, after.id);
    let now = after.fields().unwrap_or(&empty);
    let was = before.and_then(Record::fields).unwrap_or(&empty);

    let mut wanted: BTreeMap<(String, Id), (Kind, i64)> = BTreeMap::new();
    let mut counts: BTreeMap<String, i64> = BTreeMap::new();
    for pointer in schema.pointers(now) {
        let count = counts.entry(pointer.field.clone()).or_default();
        wanted.entry((pointer.field, pointer.id)).or_insert_with(|| {
            *count += 1;
            (pointer.to, *count - 1)
        });
    }
    let is_defined = |name: &str| {
        let ty = schema.get(name).map(|field: &Field| &field.ty);
        ty.is_some_and(|ty| !matches!(ty, FieldType::Newer(_)))
    };
    let may_have_rows = || {
        let mut others = was.iter().filter(|(name, _)| !is_defined(name));
        !schema.pointers(was).is_empty() || others.any(|(name, value)| now.get(name) != Some(value))
    };
    let known = if before.is_some() && (!wanted.is_empty() || may_have_rows()) {
        records(storage, kind, id).await?
    } else {
        Vec::new()
    };
    for row in known {
        let relation = Relation::from_record(&row)?;
        let name = relation.field.split('.').next().unwrap_or_default();
        if !is_defined(name) && was.get(name) == now.get(name) {
            continue;
        }
        match wanted.remove(&(relation.field, relation.to_id)) {
            Some((to, position)) => {
                let after = row
                    .clone()
                    .with("to_kind", Scalar::Text(to.as_str().into()))
                    .with("position", Scalar::Int(position));
                builder.update(&row, after)?;
            }
            None => drop(builder.delete(&row)?),
        }
    }
    for ((field, to_id), (to_kind, position)) in wanted {
        let relation = Relation {
            id: builder.new_id()?,
            from_kind: kind,
            from_id: id,
            field,
            to_kind,
            to_id,
            position,
        };
        builder.insert(relation.to_record())?;
    }
    Ok(())
}

/// Delete the index of what the fields of an entry point at. The entry itself is being deleted.
pub(super) async fn forget<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    kind: Kind,
    id: Id,
) -> Result<()> {
    for row in records(storage, kind, id).await? {
        builder.delete(&row)?;
    }
    Ok(())
}
