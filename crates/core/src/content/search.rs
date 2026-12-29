//! What a site says to search engines and to others that read it as programs do: whether they may show it, and what it's
//! about (record 0016). It's kept in one setting, like the [design](super::design).

use std::collections::BTreeMap;

use serde_json::{Map, Value as Json, json};

use crate::changeset::ChangeSetBuilder;
use crate::ports::{Clock, Rng, Storage};
use crate::query::Query;
use crate::record::{Kind, Record, Scalar};
use crate::{Error, LanguageTag, Result};

/// The name of the setting.
pub(crate) const SEARCH: &str = "search_engines";
/// What the Event log calls a change of it.
pub const CHANGE: &str = "change_search_engines";
/// The most characters of the description of a site.
pub const MOST: usize = 500;

/// What a site says to search engines.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SearchSettings {
    /// Whether they are asked to stay away, because the site isn't ready.
    pub hidden: bool,
    /// What the site is about, in each language that somebody wrote it in.
    pub descriptions: BTreeMap<String, String>,
}

impl SearchSettings {
    /// What the site is about, in a language. Empty when nobody has said.
    #[must_use]
    pub fn description(&self, tag: &LanguageTag) -> &str {
        self.descriptions.get(tag.as_str()).map_or("", String::as_str)
    }

    /// It as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({ "hidden": self.hidden, "descriptions": self.descriptions })
    }

    /// It with `changes`: `{ "hidden": true, "descriptions": { "en": "Bread since 1920." } }`. What isn't named stays, and a
    /// description that is empty or `null` goes. `languages` are the ones that the site has.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when something isn't right.
    pub fn changed(&self, changes: &Json, languages: &[LanguageTag]) -> Result<Self> {
        let wrong = |what: String| Err(Error::Invalid(what));
        let Some(changes) = changes.as_object() else {
            return wrong("the changes are an object with `hidden` and `descriptions`".into());
        };
        let mut after = self.clone();
        for (name, value) in changes {
            match (name.as_str(), value) {
                ("hidden", Json::Bool(hidden)) => after.hidden = *hidden,
                ("hidden", _) => return wrong("`hidden` is true or false".into()),
                ("descriptions", Json::Object(descriptions)) => after.describe(descriptions, languages)?,
                ("descriptions", _) => {
                    return wrong("`descriptions` is an object, with a text for each language".into());
                }
                _ => return wrong(format!("there is no `{name}` here, only `hidden` and `descriptions`")),
            }
        }
        Ok(after)
    }

    fn describe(&mut self, descriptions: &Map<String, Json>, languages: &[LanguageTag]) -> Result<()> {
        for (tag, text) in descriptions {
            let Some(tag) = languages.iter().find(|known| known.as_str() == tag) else {
                return Err(Error::Invalid(format!("this site has no language `{tag}`")));
            };
            let text = match text {
                Json::Null => "",
                Json::String(text) => text,
                _ => return Err(Error::Invalid(format!("the description in `{tag}` is a text"))),
            };
            // It's one line wherever it's shown.
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            if text.chars().count() > MOST {
                return Err(Error::Invalid(format!(
                    "the description in `{tag}` has at most {MOST} characters"
                )));
            }
            if text.is_empty() {
                self.descriptions.remove(tag.as_str());
            } else {
                self.descriptions.insert(tag.as_str().to_owned(), text);
            }
        }
        Ok(())
    }
}

/// What the row says. Whatever can't be read is as if nobody had said it.
pub(crate) fn read(row: &Record) -> SearchSettings {
    let Some(Scalar::Json(stored)) = row.get("value") else {
        return SearchSettings::default();
    };
    let descriptions = stored["descriptions"].as_object().into_iter().flatten();
    SearchSettings {
        hidden: stored["hidden"] == true,
        descriptions: descriptions
            .filter_map(|(tag, text)| Some((tag.clone(), text.as_str()?.to_owned())))
            .collect(),
    }
}

/// What the site says, with its row if somebody has changed it.
///
/// # Errors
///
/// Returns an error when storage fails.
pub async fn load<S: Storage>(storage: &S) -> Result<(SearchSettings, Option<Record>)> {
    let query = Query::new(Kind::Option)
        .column_eq("name", Scalar::Text(SEARCH.into()))
        .limit(1);
    let row = storage.query(&query).await?.records.pop();
    Ok((row.as_ref().map(read).unwrap_or_default(), row))
}

/// Write `after` over it as it was read.
///
/// # Errors
///
/// Returns an error when the changeset can't take it.
pub(crate) fn save<C: Clock, R: Rng>(
    builder: &mut ChangeSetBuilder<'_, C, R>,
    before: Option<&Record>,
    after: &SearchSettings,
) -> Result<()> {
    super::design::save_setting(builder, before, (SEARCH, CHANGE), after.to_json())
}

#[cfg(test)]
mod tests {
    use serde_json::{Value as Json, json};

    use super::{MOST, SearchSettings};
    use crate::LanguageTag;

    #[test]
    fn only_what_is_named_changes() {
        let languages: Vec<LanguageTag> = ["en", "nb"].map(|tag| tag.parse().unwrap()).into();
        let start = SearchSettings::default();
        let changed = |from: &SearchSettings, changes: Json| from.changed(&changes, &languages);
        let one = changed(
            &start,
            json!({ "descriptions": { "en": " Good\n bread. ", "nb": "Brød." } }),
        )
        .unwrap();
        assert_eq!((one.description(&languages[0]), one.hidden), ("Good bread.", false));
        let two = changed(&one, json!({ "hidden": true, "descriptions": { "nb": null } })).unwrap();
        assert_eq!(
            two.to_json(),
            json!({ "hidden": true, "descriptions": { "en": "Good bread." } })
        );
        for wrong in [
            json!([]),
            json!({ "hidden": "yes" }),
            json!({ "shown": true }),
            json!({ "descriptions": "Bread" }),
            json!({ "descriptions": { "de": "Brot" } }),
            json!({ "descriptions": { "en": 5 } }),
            json!({ "descriptions": { "en": "x".repeat(MOST + 1) } }),
        ] {
            assert!(changed(&one, wrong.clone()).is_err(), "{wrong}");
        }
    }
}
