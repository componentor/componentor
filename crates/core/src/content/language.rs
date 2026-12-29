//! The languages of a site (record 0004, decisions 4 and 5).
//!
//! One of them is the main language. Which one is a site option, [`MAIN`], so changing it moves no
//! content. A site with one language never has to name it: [`main`] knows.

use std::collections::BTreeSet;

use serde_json::Value as Json;

use super::{Post, PostStatus, Reader, all, tag as text_of};
use crate::ports::{Clock, Rng, Storage};
use crate::record::{Kind, Record, Scalar};
use crate::{ChangeSetBuilder, Comparison, Error, Filter, Guard, Id, LanguageTag, Query, Result, Target};

/// The option that holds the tag of the site's main language.
pub const MAIN: &str = "main_language";

/// A language of the site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Language {
    /// The row's id.
    pub id: Id,
    /// The tag, which content refers to. It never changes.
    pub tag: LanguageTag,
    /// The name people see, such as `Norsk`.
    pub name: String,
    /// Its part in addresses, such as `no` in `/no/kontakt`. It can differ from the tag.
    pub path: String,
    /// How an AI should sound when it translates into this language. Empty for no wishes.
    pub tone: String,
    /// The language to use for what isn't translated into this one.
    pub fallback: Option<LanguageTag>,
    /// Its place in lists of languages.
    pub position: i64,
    /// Whether visitors can see it.
    pub visible: bool,
}

impl Language {
    /// A language that visitors can't see yet, whose part in addresses is its tag.
    #[must_use]
    pub fn new(id: Id, tag: LanguageTag, name: &str) -> Self {
        Self {
            id,
            name: name.to_owned(),
            path: tag.as_str().to_ascii_lowercase(),
            tag,
            tone: String::new(),
            fallback: None,
            position: 0,
            visible: false,
        }
    }

    /// The language as a new record.
    #[must_use]
    pub fn to_record(&self) -> Record {
        self.write_into(Record::new(Kind::Language, self.id))
    }

    /// Write this language's values into `record`, keeping its version, times and clocks.
    #[must_use]
    pub fn write_into(&self, record: Record) -> Record {
        record
            .with("tag", text_of(&self.tag))
            .with("name", Scalar::Text(self.name.clone()))
            .with("path", Scalar::Text(self.path.clone()))
            .with("tone", Scalar::Text(self.tone.clone()))
            .with("fallback", self.fallback.as_ref().map_or(Scalar::Null, text_of))
            .with("position", Scalar::Int(self.position))
            .with("visible", Scalar::Bool(self.visible))
    }

    /// Read a language from its record.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when the record isn't a valid language.
    pub fn from_record(record: &Record) -> Result<Self> {
        let read = Reader::new(record, Kind::Language)?;
        Ok(Self {
            id: record.id,
            tag: read.tag("tag")?,
            name: read.text("name")?,
            path: read.text("path")?,
            tone: read.text("tone")?,
            fallback: match record.get("fallback") {
                Some(Scalar::Null) => None,
                _ => Some(read.tag("fallback")?),
            },
            position: read.int("position")?,
            visible: read.bool("visible")?,
        })
    }

    fn check(&self) -> Result<()> {
        let path = self.path.as_bytes();
        let fits = |byte: &u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-';
        if path.is_empty() || !path.iter().all(fits) || path.starts_with(b"-") || path.ends_with(b"-") {
            return Err(Error::Invalid(format!(
                "`{}` can't be the part of an address: use lowercase letters, digits and hyphens",
                self.path
            )));
        }
        if self.name.trim().is_empty() {
            return Err(Error::Invalid("a language needs a name".into()));
        }
        if self.fallback.as_ref() == Some(&self.tag) {
            return Err(Error::Invalid(format!("`{}` can't be its own fallback", self.tag)));
        }
        Ok(())
    }
}

/// The languages whose content someone may edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MayEdit {
    /// Every language, also ones added later.
    EveryLanguage,
    /// Only these.
    Only(BTreeSet<LanguageTag>),
}

impl MayEdit {
    /// Whether it includes `language`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotAllowed`] when it doesn't.
    pub fn check(&self, language: &LanguageTag) -> Result<()> {
        match self {
            Self::Only(languages) if !languages.contains(language) => Err(Error::NotAllowed(format!(
                "this needs permission to edit content in `{language}`"
            ))),
            _ => Ok(()),
        }
    }
}

/// The language with `tag` and its record, or `None` when the site doesn't have it.
///
/// # Errors
///
/// Returns an error when storage fails or the stored row isn't a valid language.
pub async fn find<S: Storage>(storage: &S, tag: &LanguageTag) -> Result<Option<(Language, Record)>> {
    let query = Query::new(Kind::Language).column_eq("tag", text_of(tag)).limit(1);
    let found = storage.query(&query).await?.records.pop();
    found
        .map(|record| Ok((Language::from_record(&record)?, record)))
        .transpose()
}

/// The site's languages, in their order.
///
/// # Errors
///
/// Returns an error when storage fails or a stored row isn't a valid language.
pub async fn list<S: Storage>(storage: &S) -> Result<Vec<Language>> {
    let records = all(storage, Query::new(Kind::Language).order_by("position", false)).await?;
    records.iter().map(Language::from_record).collect()
}

/// The site's main language.
///
/// # Errors
///
/// Returns [`Error::Invalid`] when the site has none yet, or an error when storage fails.
pub async fn main<S: Storage>(storage: &S) -> Result<LanguageTag> {
    Ok(main_option(storage).await?.0)
}

async fn main_option<S: Storage>(storage: &S) -> Result<(LanguageTag, Record)> {
    let option = read_main(storage).await?;
    let tag = main_in(option.as_ref())?;
    let option = option.ok_or_else(|| Error::Invalid("the site has no main language yet".into()))?;
    Ok((tag, option))
}

/// The main language that the setting says, if it's there.
pub(super) fn main_in(option: Option<&Record>) -> Result<LanguageTag> {
    let option = option.ok_or_else(|| Error::Invalid("the site has no main language yet".into()))?;
    let Some(Scalar::Json(Json::String(tag))) = option.get("value") else {
        return Err(Error::Invalid(format!("the option `{MAIN}` must be a language tag")));
    };
    tag.parse()
}

async fn read_main<S: Storage>(storage: &S) -> Result<Option<Record>> {
    let query = Query::new(Kind::Option)
        .column_eq("name", Scalar::Text(MAIN.into()))
        .limit(1);
    Ok(storage.query(&query).await?.records.pop())
}

/// Give a new site its first language. It becomes the main one, and visitors see it.
///
/// # Errors
///
/// Returns [`Error::Invalid`] when the site has a main language already or `language` isn't valid. If
/// two people do it at once, the second changeset fails with [`Error::Duplicate`].
pub async fn start<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    mut language: Language,
) -> Result<()> {
    if read_main(storage).await?.is_some() {
        return Err(Error::Invalid("the site has a main language already".into()));
    }
    language.visible = true;
    let option = Record::new(Kind::Option, builder.new_id()?)
        .with("name", Scalar::Text(MAIN.into()))
        .with("value", Scalar::Json(Json::String(language.tag.to_string())))
        .with("autoload", Scalar::Bool(true))
        .with("secret", Scalar::Bool(false))
        .with("source", Scalar::Text("core".into()));
    builder.insert(option)?;
    add(storage, builder, &language).await
}

/// Add a language. A second one with the same tag or the same part in addresses fails with
/// [`Error::Duplicate`] when the changeset is applied.
///
/// # Errors
///
/// Returns [`Error::Invalid`] when the language isn't valid or its fallback isn't on the site.
pub async fn add<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    language: &Language,
) -> Result<()> {
    language.check()?;
    if let Some(fallback) = &language.fallback {
        require(storage, builder, fallback).await?;
    }
    builder.insert(language.to_record())?;
    Ok(())
}

/// Change a language, such as to show it to visitors or hide it. Its content stays as it is.
///
/// # Errors
///
/// Returns [`Error::Invalid`] when the language isn't valid, its fallback isn't on the site, its tag
/// would change, or the main language would be hidden.
pub async fn save<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    before: &Record,
    after: &Language,
) -> Result<()> {
    let old = Language::from_record(before)?;
    after.check()?;
    if after.tag != old.tag {
        return Err(Error::Invalid(format!(
            "content refers to the language as `{}`, so its tag can't change",
            old.tag
        )));
    }
    if after.fallback != old.fallback
        && let Some(fallback) = &after.fallback
    {
        require(storage, builder, fallback).await?;
    }
    if old.visible && !after.visible {
        not_main(storage, builder, &old.tag).await?;
    }
    builder.update(before, after.write_into(before.clone()))?;
    Ok(())
}

/// Make another language the main one. No content changes.
///
/// # Errors
///
/// Returns [`Error::Invalid`] when the site doesn't have the language or visitors can't see it.
pub async fn set_main<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    tag: &LanguageTag,
) -> Result<()> {
    let (_, option) = main_option(storage).await?;
    let (language, record) = find(storage, tag).await?.ok_or_else(|| missing(tag))?;
    if !language.visible {
        return Err(Error::Invalid(format!(
            "visitors can't see `{tag}` yet. Turn it on before it becomes the main language"
        )));
    }
    builder.require(Guard::unchanged(&record))?;
    let after = option
        .clone()
        .with("value", Scalar::Json(Json::String(tag.to_string())));
    builder.update(&option, after)?;
    Ok(())
}

/// Delete a language: its entries go to the trash, and it's no longer anyone's fallback. The entries
/// keep their language, so they fit again if it's added back. So do the texts of other things.
///
/// # Errors
///
/// Returns [`Error::Invalid`] for the main language, and [`Error::NotAllowed`] when `may` doesn't
/// include the language.
pub async fn delete<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    may: &MayEdit,
    before: &Record,
) -> Result<()> {
    let language = Language::from_record(before)?;
    may.check(&language.tag)?;
    not_main(storage, builder, &language.tag).await?;

    let entries = Query::new(Kind::Post)
        .column_eq("language", text_of(&language.tag))
        .filter(Filter::Compare {
            target: Target::Column("status".into()),
            comparison: Comparison::Ne,
            value: Scalar::Text(PostStatus::Trash.as_str().into()),
        });
    for record in all(storage, entries.clone()).await? {
        let mut post = Post::from_record(&record)?;
        post.status = PostStatus::Trash;
        builder.update(&record, post.write_into(record.clone()))?;
    }
    let followers = Query::new(Kind::Language).column_eq("fallback", text_of(&language.tag));
    for record in all(storage, followers.clone()).await? {
        builder.update(&record, record.clone().with("fallback", Scalar::Null))?;
    }
    let changed = crate::changeset::conflict(Kind::Language, language.id);
    builder.require(Guard::new(entries, vec![], changed.clone()))?;
    builder.require(Guard::new(followers, vec![], changed))?;
    builder.delete(before)?;
    Ok(())
}

/// The changeset may only be written while the site has the language `tag`.
pub(crate) async fn require<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    tag: &LanguageTag,
) -> Result<()> {
    let (language, _) = find(storage, tag).await?.ok_or_else(|| missing(tag))?;
    builder.require(Guard::exists(Kind::Language, language.id))?;
    Ok(())
}

/// The changeset may only be written while `tag` isn't the main language.
async fn not_main<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    tag: &LanguageTag,
) -> Result<()> {
    let (main, option) = main_option(storage).await?;
    if main == *tag {
        return Err(Error::Invalid(format!(
            "`{tag}` is the main language. Choose another main language first"
        )));
    }
    builder.require(Guard::unchanged(&option))?;
    Ok(())
}

fn missing(tag: &LanguageTag) -> Error {
    Error::Invalid(format!(
        "the site doesn't have the language `{tag}`. Nobody can add one yet, not in the dashboard either. Use one that \
         it has"
    ))
}

#[cfg(test)]
mod tests {
    use super::{Language, MayEdit};
    use crate::{Error, Id};

    fn language() -> Language {
        Language::new(Id::from_bytes([1; 16]), "pt-BR".parse().unwrap(), "Português")
    }

    #[test]
    fn a_new_language_is_hidden_and_its_address_is_its_tag() {
        let language = language();
        assert!(!language.visible);
        assert_eq!(language.path, "pt-br");
        language.check().unwrap();
    }

    #[test]
    fn a_language_round_trips_through_its_record() {
        let mut language = language();
        assert_eq!(Language::from_record(&language.to_record()).unwrap(), language);
        language.fallback = Some("en".parse().unwrap());
        language.position = 3;
        language.visible = true;
        language.tone = "Warm".into();
        assert_eq!(Language::from_record(&language.to_record()).unwrap(), language);
    }

    #[test]
    fn a_language_that_cannot_work_is_refused() {
        for path in ["", "-no", "no-", "NO", "n/o", "ø", "a b"] {
            let language = Language {
                path: path.into(),
                ..language()
            };
            assert!(language.check().is_err(), "{path:?}");
        }
        let nameless = Language {
            name: " ".into(),
            ..language()
        };
        assert!(nameless.check().is_err());
        let own_fallback = Language {
            fallback: Some("pt-BR".parse().unwrap()),
            ..language()
        };
        assert!(own_fallback.check().is_err());
    }

    #[test]
    fn permission_is_per_language() {
        let (nb, de) = ("nb".parse().unwrap(), "de".parse().unwrap());
        MayEdit::EveryLanguage.check(&de).unwrap();
        let only = MayEdit::Only([nb].into());
        only.check(&"nb".parse().unwrap()).unwrap();
        assert!(matches!(only.check(&de), Err(Error::NotAllowed(_))));
    }
}
