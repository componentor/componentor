//! Drafts: the one shared working copy of a post, and the version it was made from (record 0005, decision 9).
//!
//! A draft has the id of its post, so there is one at most. When it's published or discarded it's deleted,
//! and the next one goes on with its version numbers. That gives the drafts of a post one history.

use serde_json::{Map, Value as Json};

use super::{Post, Reader, fields, optional_id, relation};
use crate::changeset::conflict;
use crate::ports::{Clock, Rng, Storage};
use crate::record::{FIELDS, Kind, Record, Scalar};
use crate::schema::Location;
use crate::{ChangeSetBuilder, Guard, Id, Query, Result};

/// The working copy of a post.
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    /// The id of the post.
    pub id: Id,
    /// The version of the post it was made from.
    pub base_version: u64,
    /// The title.
    pub title: String,
    /// The slug.
    pub slug: String,
    /// The parent.
    pub parent_id: Option<Id>,
    /// All field values, also the ones that are as they were.
    pub fields: Map<String, Json>,
}

impl Draft {
    fn write_into(&self, record: Record) -> Record {
        let base = i64::try_from(self.base_version).unwrap_or(i64::MAX);
        record
            .with("base_version", Scalar::Int(base))
            .with("title", Scalar::Text(self.title.clone()))
            .with("slug", Scalar::Text(self.slug.clone()))
            .with("parent_id", optional_id(self.parent_id))
            .with(FIELDS, Scalar::Json(Json::Object(self.fields.clone())))
    }

    /// Read a draft from its record.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`](crate::Error::Invalid) when the record isn't a valid draft.
    pub fn from_record(record: &Record) -> Result<Self> {
        let read = Reader::new(record, Kind::Draft)?;
        Ok(Self {
            id: record.id,
            base_version: u64::try_from(read.int("base_version")?).map_err(|_| read.wrong("base_version"))?,
            title: read.text("title")?,
            slug: read.text("slug")?,
            parent_id: read.optional_id("parent_id"),
            fields: record.fields().cloned().unwrap_or_default(),
        })
    }
}

/// Write `draft`, a working copy of `post`, over `before` or as a new row. `last` is the number of the last
/// revision of any draft of the post. `known` holds the field values that don't need a check.
///
/// # Errors
///
/// Returns [`Error::Fields`](crate::Error::Fields) when field values don't fit.
pub(crate) async fn put<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    post: &Post,
    before: Option<&Record>,
    last: u64,
    known: &Map<String, Json>,
    mut draft: Draft,
) -> Result<Draft> {
    let location = Location::PostType(post.post_type.clone());
    let (schema, values) = fields::check_draft(storage, builder, &location, post.id, known, &draft.fields).await?;
    draft.fields = values;
    let after = draft.write_into(before.cloned().unwrap_or_else(|| Record::new(Kind::Draft, post.id)));
    match before {
        Some(before) => builder.update(before, after.clone())?,
        None => builder.insert_after(after.clone(), last)?,
    };
    relation::index(storage, builder, &schema, before, &after).await?;
    Ok(draft)
}

/// Delete a draft, with the index of what it points at.
pub(crate) async fn delete<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    before: &Record,
) -> Result<()> {
    relation::forget(storage, builder, Kind::Draft, before.id).await?;
    builder.delete(before)?;
    Ok(())
}

/// Delete the draft of the post `id`, which is being deleted.
pub(super) async fn forget<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    id: Id,
) -> Result<()> {
    if let Some(record) = storage.load(Kind::Draft, id).await? {
        delete(storage, builder, &record).await?;
    }
    // One that someone starts meanwhile would be left behind.
    let query = Query::new(Kind::Draft).column_eq("id", Scalar::Id(id));
    builder.require(Guard::new(query, vec![], conflict(Kind::Post, id)))?;
    Ok(())
}
