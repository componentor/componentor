//! The texts of things that aren't entries of their own, per language (record 0004, decision 7).
//!
//! The thing keeps its own text, and `text_translations` holds it in other languages. Today that is
//! the site's options, the fields of users, and the names of post types, taxonomies and fields. Other
//! kinds only need a line in [`has_texts`].

use serde_json::Value as Json;

use super::translation::{self, Source};
use super::{MayEdit, Reader, all, language, tag};
use crate::ports::{Clock, Rng, Storage};
use crate::record::{Kind, Record, Scalar};
use crate::{ChangeSetBuilder, Error, Guard, Id, LanguageTag, Query, Result};

/// The text of one field of one thing, in one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextTranslation {
    /// The row's id.
    pub id: Id,
    /// The kind of what it belongs to.
    pub entity_kind: Kind,
    /// The id of what it belongs to.
    pub entity_id: Id,
    /// Which text of it, such as `value`, `fields.bio` or `labels.plural`.
    pub field: String,
    /// The language.
    pub language: LanguageTag,
    /// The text.
    pub text: String,
}

impl TextTranslation {
    /// The text as a new record.
    #[must_use]
    pub fn to_record(&self) -> Record {
        Record::new(Kind::TextTranslation, self.id)
            .with("entity_kind", Scalar::Text(self.entity_kind.as_str().into()))
            .with("entity_id", Scalar::Id(self.entity_id))
            .with("field", Scalar::Text(self.field.clone()))
            .with("language", tag(&self.language))
            .with("text", Scalar::Text(self.text.clone()))
    }

    /// Read a text from its record.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when the record isn't a valid text.
    pub fn from_record(record: &Record) -> Result<Self> {
        let read = Reader::new(record, Kind::TextTranslation)?;
        Ok(Self {
            id: record.id,
            entity_kind: read.text("entity_kind")?.parse()?,
            entity_id: read.id("entity_id")?,
            field: read.text("field")?,
            language: read.tag("language")?,
            text: read.text("text")?,
        })
    }
}

/// Whether the texts of this kind are translated here. An entry has a version per language instead.
const fn has_texts(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Option | Kind::User | Kind::PostType | Kind::Taxonomy | Kind::FieldGroup
    )
}

/// The translated texts of the thing of `kind` with `id`, with their records.
///
/// # Errors
///
/// Returns an error when storage fails or a stored row isn't a valid text.
pub async fn of<S: Storage>(storage: &S, kind: Kind, id: Id) -> Result<Vec<(TextTranslation, Record)>> {
    let query = Query::new(Kind::TextTranslation)
        .column_eq("entity_kind", Scalar::Text(kind.as_str().into()))
        .column_eq("entity_id", Scalar::Id(id));
    let records = all(storage, query).await?;
    records
        .into_iter()
        .map(|record| Ok((TextTranslation::from_record(&record)?, record)))
        .collect()
}

/// Write the text `field` of `owner` in one language, and remember that it was made from `owner` as it
/// was read, by whoever makes the change. If two people write the first text at once, the second
/// changeset fails with [`Error::Duplicate`].
///
/// # Errors
///
/// Returns [`Error::Invalid`] when `owner` has no text there or it's secret, or the site doesn't have
/// the language. Returns [`Error::NotAllowed`] when `may` doesn't include the language.
pub async fn save<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    may: &MayEdit,
    owner: &Record,
    field: &str,
    language: &LanguageTag,
    text: &str,
) -> Result<()> {
    may.check(language)?;
    check_text(owner, field)?;
    language::require(storage, builder, language).await?;
    builder.require(Guard::exists(owner.kind, owner.id))?;

    let existing = of(storage, owner.kind, owner.id).await?;
    let before = existing
        .into_iter()
        .find(|(known, _)| known.field == field && known.language == *language)
        .map(|(_, record)| record);
    let after = match &before {
        Some(before) => {
            let after = before.clone().with("text", Scalar::Text(text.to_owned()));
            builder.update(before, after.clone())?;
            after
        }
        None => {
            let new = TextTranslation {
                id: builder.new_id()?,
                entity_kind: owner.kind,
                entity_id: owner.id,
                field: field.to_owned(),
                language: language.clone(),
                text: text.to_owned(),
            };
            builder.insert(new.to_record())?;
            new.to_record()
        }
    };
    let source = Source {
        original: owner,
        parts: &["text"],
        written_by: builder.actor().into(),
        approved_by: None,
    };
    translation::follow(storage, builder, before.as_ref(), &after, Some(&source)).await
}

/// Delete a text, and with it where it came from.
///
/// # Errors
///
/// Returns [`Error::NotAllowed`] when `may` doesn't include its language, or an error when storage
/// fails.
pub async fn delete<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    may: &MayEdit,
    before: &Record,
) -> Result<()> {
    may.check(&TextTranslation::from_record(before)?.language)?;
    translation::forget(storage, builder, before).await?;
    builder.delete(before)?;
    Ok(())
}

fn check_text(owner: &Record, field: &str) -> Result<()> {
    if !has_texts(owner.kind) {
        return Err(Error::Invalid(format!(
            "the texts of a {} aren't translated here",
            owner.kind
        )));
    }
    // A secret option never leaves the server, but a translated text does.
    if owner.get("secret") == Some(&Scalar::Bool(true)) {
        return Err(Error::Invalid("a secret option can't be translated".into()));
    }
    match owner.at(field) {
        Some(Json::String(_)) => Ok(()),
        _ => Err(Error::Invalid(format!(
            "the {} {} has no text `{field}`",
            owner.kind, owner.id
        ))),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{TextTranslation, check_text};
    use crate::Id;
    use crate::record::{Kind, Record, Scalar};

    const ID: Id = Id::from_bytes([1; 16]);

    #[test]
    fn a_text_round_trips_through_its_record() {
        let text = TextTranslation {
            id: ID,
            entity_kind: Kind::Option,
            entity_id: ID,
            field: "value".into(),
            language: "nb".parse().unwrap(),
            text: "Brød".into(),
        };
        assert_eq!(TextTranslation::from_record(&text.to_record()).unwrap(), text);
    }

    #[test]
    fn only_texts_that_are_there_are_translated() {
        let title = Record::new(Kind::Option, ID)
            .with("value", Scalar::Json(json!("Bread")))
            .with("secret", Scalar::Bool(false));
        check_text(&title, "value").unwrap();
        assert!(check_text(&title, "nope").is_err());
        assert!(check_text(&title.clone().with("value", Scalar::Json(json!(5))), "value").is_err());
        assert!(check_text(&title.with("secret", Scalar::Bool(true)), "value").is_err());

        let recipe = Record::new(Kind::PostType, ID).with("labels", Scalar::Json(json!({ "plural": "Recipes" })));
        check_text(&recipe, "labels.plural").unwrap();
        assert!(check_text(&recipe, "labels").is_err());

        let definitions = json!([{ "name": "seo", "fields": [{ "name": "text", "label": "Summary" }] }]);
        let group = Record::new(Kind::FieldGroup, ID).with("definitions", Scalar::Json(definitions));
        check_text(&group, "definitions.seo.fields.text.label").unwrap();

        let entry = Record::new(Kind::Post, ID).with("title", Scalar::Text("Bread".into()));
        assert!(
            check_text(&entry, "title").is_err(),
            "an entry has a version per language"
        );
    }
}
