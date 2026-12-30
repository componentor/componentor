//! Terms: the categories, tags and other terms of a taxonomy, and the entries that have them (record 0002,
//! decision 4).
//!
//! A term has a version per language, just as a post has (record 0004, decision 6), and the same code
//! keeps them in step.

use serde_json::{Map, Value as Json};

use super::entry::{self, Entry};
use super::translation::Source;
use super::{MayEdit, Post, Reader, all, optional_id, tag, taxonomy};
use crate::changeset::conflict;
use crate::ports::{Clock, Rng, Storage};
use crate::query::{Filter, Target};
use crate::record::{FIELDS, Kind, Record, Scalar};
use crate::schema::Location;
use crate::{ChangeSetBuilder, Error, Guard, Id, LanguageTag, Query, Result};

/// One category, tag or other term.
#[derive(Debug, Clone, PartialEq)]
pub struct Term {
    /// The row's id.
    pub id: Id,
    /// The name of its taxonomy, such as `category`. It never changes.
    pub taxonomy: String,
    /// The name.
    pub name: String,
    /// The term's part of its address. Unique among the terms with the same parent and language.
    pub slug: String,
    /// The term it's under, in a hierarchical taxonomy.
    pub parent_id: Option<Id>,
    /// What it's about. May be empty.
    pub description: String,
    /// Its place among its siblings.
    pub position: i64,
    /// The values of its fields.
    pub fields: Map<String, Json>,
    /// The language it's in.
    pub language: LanguageTag,
    /// Shared by every language version of the same term.
    pub translation_group: Id,
}

/// Whether the site has any.
///
/// # Errors
///
/// Returns an error when storage fails.
pub async fn is_there<S: Storage>(storage: &S) -> Result<bool> {
    let any = Query::new(Kind::Term).limit(1);
    Ok(!storage.rows(&any, &[]).await?.is_empty())
}

impl Term {
    /// A term in a group of its own.
    #[must_use]
    pub fn new(id: Id, language: &LanguageTag, taxonomy: &str, name: &str, slug: &str) -> Self {
        Self {
            id,
            taxonomy: taxonomy.to_owned(),
            name: name.to_owned(),
            slug: slug.to_owned(),
            parent_id: None,
            description: String::new(),
            position: 0,
            fields: Map::new(),
            language: language.clone(),
            translation_group: id,
        }
    }

    /// The term as a new record.
    #[must_use]
    pub fn to_record(&self) -> Record {
        self.write_into(Record::new(Kind::Term, self.id))
    }

    /// Write this term's values into `record`, keeping its version, times and clocks.
    #[must_use]
    pub fn write_into(&self, record: Record) -> Record {
        record
            .with("taxonomy", Scalar::Text(self.taxonomy.clone()))
            .with("name", Scalar::Text(self.name.clone()))
            .with("slug", Scalar::Text(self.slug.clone()))
            .with("parent_id", optional_id(self.parent_id))
            .with("description", Scalar::Text(self.description.clone()))
            .with("position", Scalar::Int(self.position))
            .with(FIELDS, Scalar::Json(Json::Object(self.fields.clone())))
            .with("language", tag(&self.language))
            .with("translation_group", Scalar::Id(self.translation_group))
    }

    /// Read a term from its record.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when the record isn't a valid term.
    pub fn from_record(record: &Record) -> Result<Self> {
        let read = Reader::new(record, Kind::Term)?;
        Ok(Self {
            id: record.id,
            taxonomy: read.text("taxonomy")?,
            name: read.text("name")?,
            slug: read.text("slug")?,
            parent_id: read.optional_id("parent_id"),
            description: read.text("description")?,
            position: read.int("position")?,
            fields: record.fields().cloned().unwrap_or_default(),
            language: read.tag("language")?,
            translation_group: read.id("translation_group")?,
        })
    }
}

impl Entry for Term {
    const KIND: Kind = Kind::Term;

    fn from_record(record: &Record) -> Result<Self> {
        Self::from_record(record)
    }

    fn write_into(&self, record: Record) -> Record {
        self.write_into(record)
    }

    fn id(&self) -> Id {
        self.id
    }

    fn home(&self) -> Location {
        Location::Taxonomy(self.taxonomy.clone())
    }

    fn language(&self) -> &LanguageTag {
        &self.language
    }

    fn group(&self) -> Id {
        self.translation_group
    }

    fn parent(&self) -> Option<Id> {
        self.parent_id
    }

    fn fields(&self) -> &Map<String, Json> {
        &self.fields
    }

    fn fields_mut(&mut self) -> &mut Map<String, Json> {
        &mut self.fields
    }

    /// A term has no drafts.
    fn is_complete(&self) -> bool {
        true
    }

    fn is_trashed(&self) -> bool {
        false
    }
}

/// The term with `id`, with the record it came from (needed to update it), or `None`.
///
/// # Errors
///
/// Returns an error when storage fails or the stored row isn't a valid term.
pub async fn load<S: Storage>(storage: &S, id: Id) -> Result<Option<(Term, Record)>> {
    entry::load(storage, id).await
}

/// Every language version in `group`, with their records.
///
/// # Errors
///
/// Returns an error when storage fails or a stored row isn't a valid term.
pub async fn versions<S: Storage>(storage: &S, group: Id) -> Result<Vec<(Term, Record)>> {
    entry::versions(storage, group).await
}

/// A term for `original` in another language, for [`create`]. It has no name yet, and sits under the
/// parent's version in that language, if there is one.
///
/// # Errors
///
/// Returns an error when storage fails or a stored row isn't a valid term.
pub async fn translation_of<S: Storage>(storage: &S, original: &Term, id: Id, language: &LanguageTag) -> Result<Term> {
    let mut term = Term::new(id, language, &original.taxonomy, "", "");
    term.translation_group = original.translation_group;
    term.position = original.position;
    term.parent_id = entry::parent_in::<Term, S>(storage, original.parent_id, language).await?;
    Ok(term)
}

/// Create `term`, and return it as it will be stored. In a group with other versions it gets their values
/// of the fields that are the same in every language. `source` says what it was translated from, if it
/// was.
///
/// A second version in the same language, or a taken slug, fails with [`Error::Duplicate`] when the
/// changeset is applied.
///
/// # Errors
///
/// Returns [`Error::Fields`] when field values don't fit. Returns [`Error::Invalid`] when the term isn't
/// valid, or the site doesn't have its taxonomy, its language or its parent. Returns
/// [`Error::NotAllowed`] when `may` doesn't include the language.
pub async fn create<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    may: &MayEdit,
    term: Term,
    source: Option<&Source<'_>>,
) -> Result<Term> {
    check(storage, builder, None, &term).await?;
    entry::create(storage, builder, may, term, source).await
}

/// Save `after` over `before`, the term as read. A changed field that is the same in every language
/// changes in every version, in the same changeset. `source` says what was translated, if anything.
///
/// # Errors
///
/// Returns [`Error::NotAllowed`] when `may` doesn't include the term's language, or every version's
/// language if a shared field changes. Returns [`Error::Fields`] when field values don't fit. Returns
/// [`Error::Invalid`] when the term isn't valid, moves to another group or taxonomy or under itself, or
/// gets another language than its parent, what is under it or the posts that have it.
pub async fn save<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    may: &MayEdit,
    before: &Record,
    after: &Term,
    source: Option<&Source<'_>>,
) -> Result<Term> {
    let old = Term::from_record(before)?;
    if after.taxonomy != old.taxonomy {
        return Err(Error::Invalid("a term can't move to another taxonomy".into()));
    }
    check(storage, builder, Some(&old), after).await?;
    entry::save(storage, builder, may, before, after, source).await
}

/// Delete a term, and take it off every entry that has it. Other language versions stay.
///
/// # Errors
///
/// Returns [`Error::NotAllowed`] when `may` doesn't include the term's language, [`Error::Invalid`] when
/// other terms are under it, or an error when storage fails.
pub async fn delete<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    may: &MayEdit,
    before: &Record,
) -> Result<()> {
    entry::delete::<Term, S, C, R>(storage, builder, may, before).await?;
    let entries = Query::new(Kind::TermRelationship).column_eq("term_id", Scalar::Id(before.id));
    for row in all(storage, entries.clone()).await? {
        builder.delete(&row)?;
    }
    builder.require(Guard::new(entries, vec![], conflict(Kind::Term, before.id)))?;
    Ok(())
}

/// What is a term's own: its name, its taxonomy, and a parent in that taxonomy.
async fn check<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    before: Option<&Term>,
    after: &Term,
) -> Result<()> {
    if after.name.trim().is_empty() {
        return Err(Error::Invalid("a term needs a name".into()));
    }
    if before.is_some_and(|before| before.language != after.language) {
        check_entries(storage, builder, after).await?;
    }
    let moves = before.is_none_or(|before| before.parent_id != after.parent_id);
    if before.is_some() && !moves {
        return Ok(());
    }
    let taxonomy = taxonomy::require(storage, builder, &after.taxonomy).await?;
    let Some(parent) = after.parent_id else {
        return Ok(());
    };
    if !taxonomy.hierarchical {
        return Err(Error::Invalid(format!(
            "a term of `{}` can't be under another",
            taxonomy.name
        )));
    }
    // Whether it exists, and isn't under this one, is checked for every kind of entry. A term's taxonomy
    // never changes, so this can't become untrue.
    match load(storage, parent).await? {
        Some((parent, _)) if parent.taxonomy != after.taxonomy => Err(Error::Invalid(format!(
            "the parent is a term of `{}`, and this is one of `{}`",
            parent.taxonomy, after.taxonomy
        ))),
        _ => Ok(()),
    }
}

/// The entries that have a term are in its language, so one that changes language can't leave any behind.
async fn check_entries<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    after: &Term,
) -> Result<()> {
    let language = &after.language;
    let left = entry::in_another_language(Kind::Post, language).filter(Filter::HasTerm(vec![after.id]));
    if !storage.query(&left.clone().limit(1)).await?.records.is_empty() {
        return Err(Error::Invalid(format!(
            "the term `{}` can't be in `{language}` while posts in another language have it. Take it off them first",
            after.name
        )));
    }
    builder.require(Guard::new(left, vec![], conflict(Kind::Term, after.id)))?;
    Ok(())
}

/// The terms of a post are in its language, so one that changes language can't keep any in the old one.
pub(super) async fn check_language<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    before: &Record,
    after: &Post,
) -> Result<()> {
    let language = &after.language;
    if Post::from_record(before)?.language == *language {
        return Ok(());
    }
    let rows = relationships(storage, Kind::Post, after.id).await?;
    let ids = rows.iter().filter_map(|row| match row.get("term_id") {
        Some(Scalar::Id(id)) => Some(*id),
        _ => None,
    });
    let mut kept = Vec::new();
    let mut others = Vec::new();
    for record in by_id(storage, ids).await? {
        let term = Term::from_record(&record)?;
        if term.language == *language {
            kept.push(term.id);
        } else {
            others.push(format!("`{}`", term.name));
        }
    }
    if !others.is_empty() {
        let more = others.len().saturating_sub(5);
        others.truncate(5);
        let more = if more > 0 {
            format!(" and {more} more")
        } else {
            String::new()
        };
        return Err(Error::Invalid(format!(
            "this post can't be in `{language}` while it has terms in another language: {}{more}. Take them off first",
            others.join(", ")
        )));
    }
    let refused = conflict(Kind::Post, after.id);
    for id in kept {
        builder.require(entry::speaks(Kind::Term, id, language, refused.clone()))?;
    }
    let rows = rows.iter().map(|row| row.id).collect();
    builder.require(Guard::new(relationships_of(Kind::Post, after.id), rows, refused))?;
    Ok(())
}

/// The terms of an entry, in the order it has them, with their taxonomy's order first.
///
/// # Errors
///
/// Returns an error when storage fails or a stored row isn't valid.
pub async fn of<S: Storage>(storage: &S, kind: Kind, id: Id) -> Result<Vec<Term>> {
    let mut rows = Vec::new();
    for record in relationships(storage, kind, id).await? {
        let read = Reader::new(&record, Kind::TermRelationship)?;
        rows.push((read.int("position")?, read.id("term_id")?));
    }
    let mut terms = Vec::with_capacity(rows.len());
    for record in by_id(storage, rows.iter().map(|(_, id)| *id)).await? {
        let term = Term::from_record(&record)?;
        let position = rows
            .iter()
            .find(|(_, id)| *id == term.id)
            .map(|(position, _)| *position);
        terms.push((term.taxonomy.clone(), position, term));
    }
    terms.sort_by(|one, other| (&one.0, one.1, one.2.id).cmp(&(&other.0, other.1, other.2.id)));
    Ok(terms.into_iter().map(|(_, _, term)| term).collect())
}

async fn relationships<S: Storage>(storage: &S, kind: Kind, id: Id) -> Result<Vec<Record>> {
    all(storage, relationships_of(kind, id)).await
}

fn relationships_of(kind: Kind, id: Id) -> Query {
    Query::new(Kind::TermRelationship)
        .column_eq("object_kind", Scalar::Text(kind.as_str().into()))
        .column_eq("object_id", Scalar::Id(id))
}

async fn by_id<S: Storage>(storage: &S, ids: impl Iterator<Item = Id>) -> Result<Vec<Record>> {
    let ids: Vec<Scalar> = ids.map(Scalar::Id).collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let query = Query::new(Kind::Term).filter(Filter::In {
        target: Target::Column("id".into()),
        values: ids,
    });
    all(storage, query).await
}

/// The most terms that one entry has.
pub const MAX_TERMS: usize = 500;

/// Give `post` exactly the terms `ids`, of every taxonomy, in this order. The post itself doesn't change.
///
/// If someone else changes the post's terms meanwhile, the changeset fails with [`Error::Conflict`].
///
/// # Errors
///
/// Returns [`Error::Invalid`] when a new term doesn't exist, has another language than the post, or its
/// taxonomy isn't for this post type, and [`Error::NotAllowed`] when `may` doesn't include the post's language.
pub async fn set<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    may: &MayEdit,
    post: &Record,
    ids: &[Id],
) -> Result<()> {
    let read = Post::from_record(post)?;
    may.check(&read.language)?;
    if ids.len() > MAX_TERMS {
        return Err(Error::Invalid(format!("an entry has at most {MAX_TERMS} terms")));
    }
    let known = relationships(storage, Kind::Post, read.id).await?;
    let row_of = |term: Id| known.iter().find(|row| row.get("term_id") == Some(&Scalar::Id(term)));

    let terms = by_id(storage, ids.iter().copied()).await?;
    let mut allowed: Vec<String> = Vec::new();
    let mut adds = false;
    let mut rows = Vec::with_capacity(ids.len());
    for (position, id) in ids.iter().enumerate() {
        if ids[..position].contains(id) {
            return Err(Error::Invalid(format!("the term {id} is there twice")));
        }
        let position = Scalar::Int(i64::try_from(position).unwrap_or(i64::MAX));
        if let Some(row) = row_of(*id) {
            builder.update(row, row.clone().with("position", position))?;
            rows.push(row.id);
            continue;
        }
        let term = terms.iter().find(|term| term.id == *id);
        let term = term.ok_or_else(|| Error::Invalid(format!("the term {id} doesn't exist")))?;
        let term = Term::from_record(term)?;
        if !allowed.contains(&term.taxonomy) {
            let taxonomy = taxonomy::require(storage, builder, &term.taxonomy).await?;
            if !taxonomy.applies_to.contains(&read.home()) {
                return Err(Error::Invalid(format!(
                    "`{}` is a term of `{}`, which isn't for {}",
                    term.name,
                    term.taxonomy,
                    read.home()
                )));
            }
            allowed.push(term.taxonomy);
        }
        if term.language != read.language {
            return Err(Error::Invalid(format!(
                "`{}` is in `{}`, and this post is in `{}`. Use the term's version in `{}`",
                term.name, term.language, read.language, read.language
            )));
        }
        let refused = conflict(Kind::Term, *id);
        builder.require(entry::speaks(Kind::Term, *id, &read.language, refused))?;
        adds = true;
        let row = Record::new(Kind::TermRelationship, builder.new_id()?)
            .with("term_id", Scalar::Id(*id))
            .with("object_kind", Scalar::Text(Kind::Post.as_str().into()))
            .with("object_id", Scalar::Id(read.id))
            .with("position", position);
        rows.push(row.id);
        builder.insert(row)?;
    }
    for row in known.iter().filter(|row| !rows.contains(&row.id)) {
        builder.delete(row)?;
    }
    // Terms from before the rule about languages can stay, and be put in another order.
    builder.require(if adds {
        entry::speaks(Kind::Post, read.id, &read.language, conflict(Kind::Post, read.id))
    } else {
        Guard::exists(Kind::Post, read.id)
    })?;
    builder.require(Guard::new(
        relationships_of(Kind::Post, read.id),
        rows,
        conflict(Kind::Post, read.id),
    ))?;
    Ok(())
}

/// Take every term off an entry, which is being deleted.
pub(super) async fn forget<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    kind: Kind,
    id: Id,
) -> Result<()> {
    for row in relationships(storage, kind, id).await? {
        builder.delete(&row)?;
    }
    builder.require(Guard::new(relationships_of(kind, id), vec![], conflict(kind, id)))?;
    Ok(())
}
