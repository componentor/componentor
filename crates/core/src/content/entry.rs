//! What posts and terms have in common: each language version is an entry of its own, linked to the
//! others by its translation group (record 0004, decisions 6 and 9), and an entry can be under another.
//!
//! [`post`](super::post) and [`term`](super::term) add what is their own.

use std::collections::BTreeSet;

use serde_json::{Map, Value as Json};

use super::fields::{self, Values};
use super::translation::{self, Source};
use super::{MayEdit, all, language, relation};
use crate::changeset::{conflict, same_place, takes_its_slug};
use crate::ports::{Clock, Rng, Storage};
use crate::query::{Comparison, Filter, Target};
use crate::record::{Kind, Record, Scalar};
use crate::schema::{Location, Moment};
use crate::{ChangeSetBuilder, Error, Guard, Id, LanguageTag, Operation, Query, Result};

/// A post or a term.
pub(super) trait Entry: Sized {
    const KIND: Kind;

    fn from_record(record: &Record) -> Result<Self>;
    fn write_into(&self, record: Record) -> Record;

    fn id(&self) -> Id;
    /// Its post type or taxonomy, which all its versions share.
    fn home(&self) -> Location;
    fn language(&self) -> &LanguageTag;
    fn group(&self) -> Id;
    fn parent(&self) -> Option<Id>;
    fn fields(&self) -> &Map<String, Json>;
    fn fields_mut(&mut self) -> &mut Map<String, Json>;

    /// Whether its required fields matter, because visitors can see it.
    fn is_complete(&self) -> bool;
    /// Whether it's in the trash, which is the only place for an entry whose language is gone.
    fn is_trashed(&self) -> bool;
}

/// The entry with `id`, with the record it came from, or `None`.
pub(super) async fn load<E: Entry, S: Storage>(storage: &S, id: Id) -> Result<Option<(E, Record)>> {
    match storage.load(E::KIND, id).await? {
        Some(record) => Ok(Some((E::from_record(&record)?, record))),
        None => Ok(None),
    }
}

/// Every language version in `group`, with their records.
pub(super) async fn versions<E: Entry, S: Storage>(storage: &S, group: Id) -> Result<Vec<(E, Record)>> {
    let records = all(storage, in_group(E::KIND, group)).await?;
    records
        .into_iter()
        .map(|record| Ok((E::from_record(&record)?, record)))
        .collect()
}

fn in_group(kind: Kind, group: Id) -> Query {
    Query::new(kind).column_eq("translation_group", Scalar::Id(group))
}

/// The version of the entry `parent` in another language, for a translation of what is under it.
pub(super) async fn parent_in<E: Entry, S: Storage>(
    storage: &S,
    parent: Option<Id>,
    language: &LanguageTag,
) -> Result<Option<Id>> {
    let Some(parent) = parent else {
        return Ok(None);
    };
    let Some((parent, _)) = load::<E, S>(storage, parent).await? else {
        return Ok(None);
    };
    let parents = versions::<E, S>(storage, parent.group()).await?;
    let same = parents.iter().find(|(parent, _)| parent.language() == language);
    Ok(same.map(|(parent, _)| parent.id()))
}

/// Create `entry`. In a group with other versions it gets their values of the fields that are the same
/// in every language. Returns it as it will be stored.
pub(super) async fn create<E: Entry, S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    may: &MayEdit,
    mut entry: E,
    source: Option<&Source<'_>>,
) -> Result<E> {
    may.check(entry.language())?;
    language::require(storage, builder, entry.language()).await?;
    let schema = fields::load(storage, builder, &entry.home(), entry.id()).await?;
    let mut was = Map::new();
    let others = versions::<E, S>(storage, entry.group()).await?;
    if others
        .iter()
        .any(|(other, _)| other.language() == entry.language() && other.is_trashed())
    {
        return Err(Error::Invalid(format!(
            "its version in `{}` is in the trash. Restore that one, or delete it for good first",
            entry.language()
        )));
    }
    if let Some((other, record)) = others.first() {
        same_home(other, &entry)?;
        for name in schema.shared() {
            let value = other.fields().get(name).cloned();
            if let Some(value) = &value {
                was.insert(name.to_owned(), value.clone());
            }
            // An empty one is empty here too, whatever the default is.
            entry.fields_mut().insert(name.to_owned(), value.unwrap_or(Json::Null));
        }
        // Whoever changes a shared field changes this version too, so its values can't be old.
        builder.require(Guard::unchanged(record))?;
    } else {
        builder.require(only_versions::<E>(entry.group(), vec![entry.id()], entry.id()))?;
    }
    check_parent(storage, builder, None, &entry).await?;
    let values = Values {
        was: &was,
        moment: Moment {
            new: true,
            complete: entry.is_complete(),
            was_complete: false,
        },
    };
    let record = entry.write_into(Record::new(E::KIND, entry.id()));
    let record = fields::insert(storage, builder, &schema, &entry.home(), &values, record).await?;
    translation::follow(storage, builder, None, &record, source).await?;
    E::from_record(&record)
}

/// Save `after` over `before`, the entry as read. A changed field that is the same in every language
/// changes in every version, in the same changeset. Returns it as it will be stored.
///
/// An entry that leaves the trash gets a free slug if its own is taken by then.
pub(super) async fn save<E: Entry, S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    may: &MayEdit,
    before: &Record,
    after: &E,
    source: Option<&Source<'_>>,
) -> Result<E> {
    let old = E::from_record(before)?;
    may.check(old.language())?;
    if after.group() != old.group() {
        return Err(Error::Invalid(format!(
            "a {} can't move to another translation group",
            E::KIND
        )));
    }
    may.check(after.language())?;
    // Deleting a language leaves its posts in the trash, and only there.
    if after.language() != old.language() || (old.is_trashed() && !after.is_trashed()) {
        language::require(storage, builder, after.language()).await?;
    }
    if after.language() != old.language() {
        check_children(storage, builder, after).await?;
    }
    let mut others = versions::<E, S>(storage, old.group()).await?;
    others.retain(|(other, _)| other.id() != old.id());
    if after.home() != old.home() {
        if let Some((other, _)) = others.first() {
            same_home(other, after)?;
        }
        // A version that is added meanwhile would have the old type.
        builder.require(only_versions::<E>(old.group(), vec![old.id()], old.id()))?;
    }
    check_parent(storage, builder, Some(&old), after).await?;

    let home = after.home();
    let schema = fields::load(storage, builder, &home, old.id()).await?;
    let values = Values {
        was: old.fields(),
        moment: Moment {
            new: false,
            complete: after.is_complete(),
            // Another post type has other fields, so they all matter again.
            was_complete: old.is_complete() && old.home() == home,
        },
    };
    let mut record = after.write_into(before.clone());
    // Only the slug it had. One that was just chosen is refused when it's taken, as always.
    if old.is_trashed() && !after.is_trashed() && record.get("slug") == before.get("slug") {
        record = with_a_free_slug(storage, taken_in(builder, &record), record).await?;
    }
    let record = fields::update(storage, builder, &schema, &home, &values, before, record).await?;
    let saved = E::from_record(&record)?;

    let changed: Vec<&str> = schema
        .shared()
        .filter(|name| old.fields().get(*name) != saved.fields().get(*name))
        .collect();
    if !changed.is_empty() {
        let mut ids = vec![old.id()];
        for (mut other, record) in others {
            may.check(other.language())?;
            let mut was = other.fields().clone();
            for name in &changed {
                match saved.fields().get(*name) {
                    Some(value) => {
                        // It passed the check already, so here it counts as known.
                        was.insert((*name).to_owned(), value.clone());
                        other.fields_mut().insert((*name).to_owned(), value.clone());
                    }
                    None => drop(other.fields_mut().remove(*name)),
                }
            }
            let values = Values {
                was: &was,
                moment: Moment {
                    new: false,
                    complete: other.is_complete(),
                    was_complete: other.is_complete(),
                },
            };
            let after = other.write_into(record.clone());
            fields::update(storage, builder, &schema, &home, &values, &record, after).await?;
            ids.push(other.id());
        }
        // A version that is added meanwhile would keep the old values.
        builder.require(only_versions::<E>(old.group(), ids, old.id()))?;
    }
    translation::follow(storage, builder, Some(before), &record, source).await?;
    Ok(saved)
}

/// `record` with its own slug if nobody has it, or else with the first number after it that is free:
/// `about` becomes `about-2`. The one that has the slug keeps it.
///
/// `taken` holds slugs that aren't stored yet and can't be used either.
pub(super) async fn with_a_free_slug<S: Storage>(
    storage: &S,
    mut taken: BTreeSet<String>,
    record: Record,
) -> Result<Record> {
    const AT_ONCE: u32 = 50;
    let (Some(Scalar::Text(slug)), Some(place), true) = (
        record.get("slug").cloned(),
        same_place(&record),
        takes_its_slug(&record),
    ) else {
        return Ok(record);
    };
    let longest = record
        .kind
        .column("slug")
        .and_then(|column| column.max_chars)
        .unwrap_or(usize::MAX);
    let mut first = 1;
    loop {
        let numbered: Vec<String> = (first..first + AT_ONCE)
            .map(|number| with_number(&slug, number, longest))
            .collect();
        let query = place.clone().filter(Filter::In {
            target: Target::Column("slug".into()),
            values: numbered.iter().cloned().map(Scalar::Text).collect(),
        });
        let found = all(storage, query).await?;
        taken.extend(found.iter().filter(|other| other.id != record.id).filter_map(slug_of));
        if let Some(free) = numbered.into_iter().find(|slug| !taken.contains(slug)) {
            return Ok(record.with("slug", Scalar::Text(free)));
        }
        first += AT_ONCE;
    }
}

/// The slugs that `builder` gives others in the same place as `record`.
fn taken_in<C: Clock, R: Rng>(builder: &ChangeSetBuilder<'_, C, R>, record: &Record) -> BTreeSet<String> {
    let place = same_place(record);
    builder
        .writes()
        .iter()
        .filter(|write| write.operation != Operation::Delete && write.record.id != record.id)
        .filter(|write| takes_its_slug(&write.record) && same_place(&write.record) == place)
        .filter_map(|write| slug_of(&write.record))
        .collect()
}

fn slug_of(record: &Record) -> Option<String> {
    match record.get("slug") {
        Some(Scalar::Text(slug)) => Some(slug.clone()),
        _ => None,
    }
}

/// `about`, `about-2`, `about-3`. A long slug loses its end, so that the number fits.
fn with_number(slug: &str, number: u32, longest: usize) -> String {
    if number < 2 {
        return slug.to_owned();
    }
    let number = format!("-{number}");
    let start: String = slug.chars().take(longest.saturating_sub(number.len())).collect();
    format!("{}{number}", start.trim_end_matches('-'))
}

/// Delete an entry for good, with where its parts came from and what its fields point at. Other language
/// versions stay, and so do the fields of others that point at it.
pub(super) async fn delete<E: Entry, S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    may: &MayEdit,
    before: &Record,
) -> Result<()> {
    let entry = E::from_record(before)?;
    may.check(entry.language())?;
    let under = Query::new(E::KIND).column_eq("parent_id", Scalar::Id(entry.id()));
    let count = all(storage, under.clone()).await?.len();
    if count > 0 {
        return Err(Error::Invalid(format!(
            "there {} under this {}. Move or delete {} first",
            if count == 1 {
                "is one".to_owned()
            } else {
                format!("are {count}")
            },
            E::KIND,
            if count == 1 { "it" } else { "them" },
        )));
    }
    builder.require(Guard::new(under, vec![], conflict(E::KIND, entry.id())))?;
    translation::forget(storage, builder, before).await?;
    relation::forget(storage, builder, E::KIND, entry.id()).await?;
    builder.delete(before)?;
    Ok(())
}

/// The versions in `group` must be exactly `ids`.
fn only_versions<E: Entry>(group: Id, ids: Vec<Id>, written: Id) -> Guard {
    Guard::new(in_group(E::KIND, group), ids, conflict(E::KIND, written))
}

fn same_home<E: Entry>(other: &E, entry: &E) -> Result<()> {
    if other.home() == entry.home() {
        Ok(())
    } else {
        Err(Error::Invalid(format!(
            "every language version belongs to {}, so this one can't belong to {}",
            other.home(),
            entry.home()
        )))
    }
}

/// What is under an entry has its language, so an entry that changes language can't leave any behind. In
/// the trash counts too, because it can come back.
async fn check_children<E: Entry, S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    after: &E,
) -> Result<()> {
    let (kind, language) = (E::KIND, after.language());
    let left = in_another_language(kind, language).column_eq("parent_id", Scalar::Id(after.id()));
    let found = all(storage, left.clone()).await?;
    if !found.is_empty() {
        let mut trashed = 0;
        for record in &found {
            trashed += usize::from(E::from_record(record)?.is_trashed());
        }
        let trashed = match trashed {
            0 => String::new(),
            some => format!(", {some} of them in the trash"),
        };
        return Err(Error::Invalid(format!(
            "this {kind} can't be in `{language}` while something under it is in another language ({} in \
             all{trashed}). Give what is under it another parent first",
            found.len()
        )));
    }
    builder.require(Guard::new(left, vec![], conflict(kind, after.id())))?;
    Ok(())
}

/// The entries of `kind` that aren't in `language`.
pub(super) fn in_another_language(kind: Kind, language: &LanguageTag) -> Query {
    Query::new(kind).filter(Filter::Compare {
        target: Target::Column("language".into()),
        comparison: Comparison::Ne,
        value: super::tag(language),
    })
}

/// The entry of `kind` with `id` must exist when the changeset is written, in `language`.
pub(super) fn speaks(kind: Kind, id: Id, language: &LanguageTag, refused: Error) -> Guard {
    let query = Query::new(kind)
        .column_eq("id", Scalar::Id(id))
        .column_eq("language", super::tag(language));
    Guard::new(query, vec![id], refused)
}

/// A new parent must have the language of `after`, and so must the parent it has when it changes language.
/// A parent from before this rule stays until one of the two changes.
async fn check_parents_language<E: Entry, S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    before: Option<&E>,
    after: &E,
) -> Result<()> {
    let (kind, language) = (E::KIND, after.language());
    let Some(id) = after.parent() else {
        return Ok(());
    };
    if before.is_some_and(|before| before.parent() == Some(id) && before.language() == language) {
        return Ok(());
    }
    // Whether it exists is a question of its own, and one that is gone has no language.
    let Some((parent, _)) = load::<E, S>(storage, id).await? else {
        return Ok(());
    };
    if parent.language() != language {
        return Err(Error::Invalid(format!(
            "the parent is in `{}`, and this {kind} is in `{language}`. Choose a parent in `{language}`, or none",
            parent.language()
        )));
    }
    builder.require(speaks(kind, id, language, conflict(kind, after.id())))?;
    Ok(())
}

/// A new parent must be there, and `after` can't end up under itself. The changeset may only be written
/// while everything above it is where it was read, so two people who move entries at once can't make a
/// circle either.
async fn check_parent<E: Entry, S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    before: Option<&E>,
    after: &E,
) -> Result<()> {
    check_parents_language(storage, builder, before, after).await?;
    let (kind, id) = (E::KIND, after.id());
    let Some(parent) = after.parent() else {
        return Ok(());
    };
    if before.is_some_and(|before| before.parent() == Some(parent)) {
        return Ok(());
    }
    let mut seen = BTreeSet::from([id]);
    let mut next = Some(parent);
    while let Some(above) = next {
        if !seen.insert(above) {
            return Err(Error::Invalid(if above == id {
                format!("a {kind} can't be under itself")
            } else {
                format!("the {kind} {parent} is in a circle of parents. Give one of them another parent first")
            }));
        }
        let Some(record) = storage.load(kind, above).await? else {
            if above == parent {
                return Err(Error::Invalid(format!(
                    "the parent, the {kind} {parent}, doesn't exist"
                )));
            }
            // Something above it is gone, so there is nothing to be under.
            break;
        };
        next = E::from_record(&record)?.parent();
        let place = Query::new(kind).column_eq("id", Scalar::Id(above));
        let place = match next {
            Some(next) => place.column_eq("parent_id", Scalar::Id(next)),
            None => place.filter(crate::Filter::IsNull(crate::Target::Column("parent_id".into()))),
        };
        builder.require(Guard::new(place, vec![above], conflict(kind, id)))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::with_number;

    #[test]
    fn a_numbered_slug_fits_its_column() {
        assert_eq!(with_number("about", 1, 200), "about");
        assert_eq!(with_number("about", 2, 200), "about-2");
        assert_eq!(with_number("about", 12, 7), "abou-12");
        assert_eq!(with_number("om-oss", 2, 5), "om-2", "no two hyphens in a row");
        let long = "é".repeat(200);
        assert_eq!(with_number(&long, 100, 200).chars().count(), 200);
        assert_eq!(with_number(&long, 1, 200), long);
    }
}
