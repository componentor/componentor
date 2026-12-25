//! Where each translated part came from (record 0004, decision 10).
//!
//! A part is a column or a field of an entry, such as `title` or `fields.content`, or the `text` of a
//! [`TextTranslation`](super::TextTranslation). Rich text and builder pages will add a paragraph's or
//! an element's own ID after the field, once the core has them.

use std::collections::BTreeSet;
use std::str::FromStr;

use serde_json::Value as Json;

use super::{Reader, all, optional_id};
use crate::ports::{Clock, Rng, Storage};
use crate::record::{Kind, Record, Scalar};
use crate::{Actor, ActorKind, ChangeSetBuilder, Error, Guard, Id, Query, Result};

/// Who wrote a translated text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Author {
    /// A person, so an AI may not overwrite it without asking.
    Person,
    /// An AI.
    Ai,
}

impl Author {
    /// The stored name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Ai => "ai",
        }
    }
}

impl From<&Actor> for Author {
    /// Anything but an AI tool counts as a person, which protects the text.
    fn from(actor: &Actor) -> Self {
        match actor.kind {
            ActorKind::McpClient => Self::Ai,
            _ => Self::Person,
        }
    }
}

impl FromStr for Author {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        [Self::Person, Self::Ai]
            .into_iter()
            .find(|author| author.as_str() == text)
            .ok_or_else(|| Error::Invalid(format!("`{text}` is not an author")))
    }
}

/// Where one translated part came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Translation {
    /// The row's id.
    pub id: Id,
    /// The kind of the translated row.
    pub entity_kind: Kind,
    /// The translated row's id.
    pub entity_id: Id,
    /// The part of it.
    pub part: String,
    /// The original's id. Another language version of the entry, or what a text belongs to.
    pub original_id: Id,
    /// The original's version that it was made from.
    pub original_version: u64,
    /// Who wrote it.
    pub written_by: Author,
    /// The user who approved it as it is now.
    pub approved_by: Option<Id>,
}

impl Translation {
    /// The translation as a new record.
    #[must_use]
    pub fn to_record(&self) -> Record {
        self.write_into(Record::new(Kind::Translation, self.id))
    }

    fn write_into(&self, record: Record) -> Record {
        let version = i64::try_from(self.original_version).unwrap_or(i64::MAX);
        record
            .with("entity_kind", Scalar::Text(self.entity_kind.as_str().into()))
            .with("entity_id", Scalar::Id(self.entity_id))
            .with("part", Scalar::Text(self.part.clone()))
            .with("original_id", Scalar::Id(self.original_id))
            .with("original_version", Scalar::Int(version))
            .with("written_by", Scalar::Text(self.written_by.as_str().into()))
            .with("approved_by", optional_id(self.approved_by))
    }

    /// Read a translation from its record.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when the record isn't a valid translation.
    pub fn from_record(record: &Record) -> Result<Self> {
        let read = Reader::new(record, Kind::Translation)?;
        Ok(Self {
            id: record.id,
            entity_kind: read.text("entity_kind")?.parse()?,
            entity_id: read.id("entity_id")?,
            part: read.text("part")?,
            original_id: read.id("original_id")?,
            original_version: u64::try_from(read.int("original_version")?)
                .map_err(|_| read.wrong("original_version"))?,
            written_by: read.text("written_by")?.parse()?,
            approved_by: read.optional_id("approved_by"),
        })
    }
}

/// What a save translates, and from what.
#[derive(Debug, Clone)]
pub struct Source<'a> {
    /// The original, as the translator read it.
    pub original: &'a Record,
    /// The parts that now match it, whether their text changed or not.
    pub parts: &'a [&'a str],
    /// Who wrote them.
    pub written_by: Author,
    /// The user who approved them, if anyone has.
    pub approved_by: Option<Id>,
}

/// The translated parts of the row of `kind` with `id`.
///
/// # Errors
///
/// Returns an error when storage fails or a stored row isn't a valid translation.
pub async fn of<S: Storage>(storage: &S, kind: Kind, id: Id) -> Result<Vec<Translation>> {
    let records = records(storage, kind, id).await?;
    records.iter().map(Translation::from_record).collect()
}

async fn records<S: Storage>(storage: &S, kind: Kind, id: Id) -> Result<Vec<Record>> {
    let query = Query::new(Kind::Translation)
        .column_eq("entity_kind", Scalar::Text(kind.as_str().into()))
        .column_eq("entity_id", Scalar::Id(id));
    all(storage, query).await
}

/// Keep the rows of `after` true when it's saved: `source` says where its parts came from, and any
/// other translated part that changed is now written by whoever saves, with no approval.
pub(super) async fn follow<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    before: Option<&Record>,
    after: &Record,
    source: Option<&Source<'_>>,
) -> Result<()> {
    let known = if before.is_some() {
        records(storage, after.kind, after.id).await?
    } else {
        Vec::new()
    };
    let parts: BTreeSet<&str> = source
        .map(|source| source.parts.iter().copied().collect())
        .unwrap_or_default();
    if let Some(source) = source {
        check_source(after, source.original)?;
        for part in &parts {
            check_part(after, part)?;
            let written = |id| Translation {
                id,
                entity_kind: after.kind,
                entity_id: after.id,
                part: (*part).to_owned(),
                original_id: source.original.id,
                original_version: source.original.version,
                written_by: source.written_by,
                approved_by: source.approved_by,
            };
            let row = known
                .iter()
                .find(|record| record.get("part") == Some(&Scalar::Text((*part).to_owned())));
            match row {
                Some(row) => builder.update(row, written(row.id).write_into(row.clone()))?,
                None => {
                    let id = builder.new_id()?;
                    builder.insert(written(id).to_record())?
                }
            };
        }
    }
    let changed = before.map(|before| before.changed_names(after)).unwrap_or_default();
    for row in &known {
        let mut translation = Translation::from_record(row)?;
        if changed.contains(&translation.part) && !parts.contains(translation.part.as_str()) {
            translation.written_by = builder.actor().into();
            translation.approved_by = None;
            builder.update(row, translation.write_into(row.clone()))?;
        }
    }
    Ok(())
}

fn check_source(translated: &Record, original: &Record) -> Result<()> {
    let fits = match translated.kind {
        Kind::Post | Kind::Term => {
            original.kind == translated.kind
                && original.id != translated.id
                && original.get("translation_group") == translated.get("translation_group")
        }
        Kind::TextTranslation => {
            translated.get("entity_kind") == Some(&Scalar::Text(original.kind.as_str().into()))
                && translated.get("entity_id") == Some(&Scalar::Id(original.id))
        }
        _ => false,
    };
    if fits {
        Ok(())
    } else {
        Err(Error::Invalid(format!(
            "the {} {} is not a translation of the {} {}",
            translated.kind, translated.id, original.kind, original.id
        )))
    }
}

fn check_part(translated: &Record, part: &str) -> Result<()> {
    let translatable = match translated.kind {
        Kind::Post => part == "title" || part == "slug" || part.starts_with("fields."),
        Kind::Term => matches!(part, "name" | "slug" | "description") || part.starts_with("fields."),
        Kind::TextTranslation => part == "text",
        _ => false,
    };
    // One level: what is inside a field gets IDs of its own later.
    if translatable && part.split('.').count() <= 2 && translated.at(part).is_some() {
        Ok(())
    } else {
        Err(Error::Invalid(format!(
            "`{part}` is not a part of the {}",
            translated.kind
        )))
    }
}

/// Approve parts of `translated`, as it was read. If it changes before the changeset is written, the
/// changeset fails, because nobody has approved the new text.
///
/// # Errors
///
/// Returns [`Error::Invalid`] when one of `parts` isn't translated.
pub async fn approve<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    translated: &Record,
    parts: &[&str],
    user: Id,
) -> Result<()> {
    let known = records(storage, translated.kind, translated.id).await?;
    for part in parts {
        let row = known
            .iter()
            .find(|record| record.get("part") == Some(&Scalar::Text((*part).to_owned())))
            .ok_or_else(|| Error::Invalid(format!("`{part}` is not a translated part")))?;
        builder.update(row, row.clone().with("approved_by", Scalar::Id(user)))?;
    }
    builder.require(Guard::unchanged(translated))?;
    Ok(())
}

/// Delete the rows of `translated`, which is being deleted.
pub(super) async fn forget<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    translated: &Record,
) -> Result<()> {
    for row in records(storage, translated.kind, translated.id).await? {
        builder.delete(&row)?;
    }
    Ok(())
}

/// The parts of `translated` whose original now says something else than when they were made.
///
/// Nothing is out of date once its original is deleted. If the version it was made from is no longer
/// kept, the part counts as out of date, because nobody can tell.
///
/// # Errors
///
/// Returns an error when storage fails or a stored row isn't valid.
pub async fn out_of_date<S: Storage>(storage: &S, translated: &Record) -> Result<Vec<String>> {
    let kind = match translated.get("entity_kind") {
        Some(Scalar::Text(kind)) => kind.parse()?,
        _ => translated.kind,
    };
    let mut found = Vec::new();
    for translation in of(storage, translated.kind, translated.id).await? {
        let Some(now) = storage.load(kind, translation.original_id).await? else {
            continue;
        };
        if now.version == translation.original_version {
            continue;
        }
        let part = match translated.get("field") {
            Some(Scalar::Text(field)) => field,
            _ => &translation.part,
        };
        let revisions = storage.revisions(kind, translation.original_id).await?;
        let then = revisions
            .iter()
            .find(|revision| revision.number == translation.original_version)
            .map(|revision| Record::from_snapshot(&revision.snapshot))
            .transpose()?;
        if then.is_none_or(|then| differs(&then, &now, part)) {
            found.push(translation.part);
        }
    }
    found.sort();
    Ok(found)
}

/// Whether `part` says something else. A field that is missing and one that is `null` say the same.
fn differs(then: &Record, now: &Record, part: &str) -> bool {
    let value = |record: &Record| record.at(part).unwrap_or(Json::Null);
    value(then) != value(now)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Author, Translation, check_part, check_source, differs};
    use crate::content::Post;
    use crate::record::{Kind, Record, Scalar};
    use crate::{Actor, Id};

    fn id(number: u8) -> Id {
        Id::from_bytes([number; 16])
    }

    fn post(number: u8, group: u8) -> Record {
        let mut post = Post::draft(id(number), &"nb".parse().unwrap(), "page", "Om", "om");
        post.translation_group = id(group);
        post.fields.insert("content".into(), json!({ "p1": "Hei" }));
        post.to_record()
    }

    #[test]
    fn a_translation_round_trips_through_its_record() {
        let mut translation = Translation {
            id: id(1),
            entity_kind: Kind::Post,
            entity_id: id(2),
            part: "title".into(),
            original_id: id(3),
            original_version: 4,
            written_by: Author::Ai,
            approved_by: None,
        };
        assert_eq!(Translation::from_record(&translation.to_record()).unwrap(), translation);
        translation.approved_by = Some(id(5));
        translation.written_by = Author::Person;
        let record = translation.to_record();
        assert_eq!(Translation::from_record(&record).unwrap(), translation);

        for (column, value) in [
            ("original_version", Scalar::Int(-1)),
            ("written_by", Scalar::Text("robot".into())),
            ("entity_kind", Scalar::Text("spaceship".into())),
        ] {
            assert!(
                Translation::from_record(&record.clone().with(column, value)).is_err(),
                "{column}"
            );
        }
    }

    #[test]
    fn only_an_ai_tool_writes_as_an_ai() {
        let ai = Actor::ai("connection-1", id(1));
        assert_eq!(Author::from(&ai), Author::Ai);
        assert_eq!(Author::from(&Actor::user(id(1))), Author::Person);
        assert_eq!(Author::from(&Actor::system()), Author::Person);
    }

    #[test]
    fn the_original_is_another_version_of_the_same_entry() {
        check_source(&post(1, 9), &post(2, 9)).unwrap();
        assert!(check_source(&post(1, 9), &post(1, 9)).is_err(), "itself");
        assert!(check_source(&post(1, 9), &post(2, 8)).is_err(), "another entry");
        let role = Record::new(Kind::Role, id(3));
        assert!(check_source(&post(1, 9), &role).is_err());
        assert!(check_source(&role, &post(1, 9)).is_err());
    }

    #[test]
    fn a_part_is_a_translatable_value_that_is_there() {
        for part in ["title", "slug", "fields.content"] {
            check_part(&post(1, 1), part).unwrap();
        }
        for part in [
            "status",
            "language",
            "fields",
            "fields.",
            "fields.price",
            "fields.content.p1",
            "",
        ] {
            assert!(check_part(&post(1, 1), part).is_err(), "{part:?}");
        }
    }

    #[test]
    fn an_empty_field_says_the_same_as_none() {
        let then = post(1, 1);
        let mut now = then.clone();
        now.set(
            "fields",
            Scalar::Json(json!({ "content": { "p1": "Hei" }, "note": null })),
        );
        assert!(!differs(&then, &now, "fields.note"));
        now.set("fields", Scalar::Json(json!({ "content": { "p1": "Hallo" } })));
        assert!(differs(&then, &now, "fields.content"));
        assert!(!differs(&then, &now, "title"));
    }
}
