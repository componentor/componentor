//! What an element is when somebody puts in a new one. Its texts are in the language of the page that it's on, so whoever
//! builds has nothing to translate.
//!
//! A text is one for all languages, or one for each: `{ "en": "Your name", "nb": "Navnet ditt" }`. English must be there.
//! It's what the other languages get.

use serde_json::{Map, Value as Json, json};

use super::{Elements, LANGUAGES, closest};
use crate::page::Page;
use crate::ports::Rng;
use crate::{Error, Result};

type Read<T> = std::result::Result<T, String>;

/// The example of an element, in each of [`LANGUAGES`].
pub(super) fn read(json: &Json) -> Read<[Json; LANGUAGES.len()]> {
    let all: Vec<_> = LANGUAGES.iter().map(|tag| element(json, tag)).collect::<Read<_>>()?;
    all.try_into().map_err(|_| "a language is missing".to_owned())
}

/// Only what a setting or a plugin gives can have languages. Everywhere else, an object is what it is.
fn element(json: &Json, tag: &str) -> Read<Json> {
    let Json::Object(members) = json else {
        return Ok(json.clone());
    };
    let member = |(name, value): (&String, &Json)| {
        let value = match (name.as_str(), value) {
            ("props" | "given", Json::Object(values)) => each(values, tag)?,
            ("slots", Json::Object(slots)) => {
                let slot = |(name, inside): (&String, &Json)| {
                    let inside = match inside {
                        Json::Array(all) => all.iter().map(|one| element(one, tag)).collect::<Read<_>>()?,
                        other => other.clone(),
                    };
                    Ok((name.clone(), inside))
                };
                Json::Object(slots.iter().map(slot).collect::<Read<_>>()?)
            }
            _ => value.clone(),
        };
        Ok((name.clone(), value))
    };
    Ok(Json::Object(members.iter().map(member).collect::<Read<_>>()?))
}

fn each(values: &Map<String, Json>, tag: &str) -> Read<Json> {
    let value = |(name, value): (&String, &Json)| {
        let value = match value {
            // A list that a plugin gives, with the same in each.
            Json::Array(all) => {
                let one = |one: &Json| one.as_object().map_or_else(|| Ok(one.clone()), |one| each(one, tag));
                all.iter().map(one).collect::<Read<_>>()?
            }
            Json::Object(all) if all.contains_key("en") => all.get(tag).unwrap_or(&all["en"]).clone(),
            Json::Object(all) if LANGUAGES.iter().any(|one| all.contains_key(*one)) => {
                return Err(format!("`{name}` in its `example` isn't in English, as `en`"));
            }
            other => other.clone(),
        };
        Ok((name.clone(), value))
    };
    Ok(Json::Object(values.iter().map(value).collect::<Read<_>>()?))
}

impl Elements {
    /// A new element of this type as somebody would write it in a page as text, with what it begins with in the language
    /// of the page.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotFound`] for a type that the set hasn't got, and [`Error::Invalid`] when its example isn't one
    /// that can be on a page.
    pub fn example_as_text(&self, ty: &str, language: &str, rng: &impl Rng) -> Result<String> {
        let mut json = self.newest(ty).ok_or(Error::NotFound)?.example[closest(language)].clone();
        json["type"] = ty.into();
        json.as_object_mut().map(|json| json.remove("given"));
        // Some can only be in another one. That is around it while it's read, and not in the text.
        let (mut depth, mut holder) = (0, self.newest(ty));
        while let Some(outer) = holder.and_then(|one| one.only_in.first()).filter(|_| depth < 8) {
            json = json!({ "type": outer, "slots": { "default": [json] } });
            holder = self.newest(outer);
            depth += 1;
        }
        let page = Page::from_new_json(&json!({ "root": [json] }), self, rng)?;
        let (text, lines) = page.to_text_and_lines();
        let own = lines.get(depth).ok_or(Error::NotFound)?;
        let lines = text.lines().skip(own.first - 1).take(own.last - own.first + 1);
        let lines: Vec<_> = lines.map(|line| line.get(depth * 2..).unwrap_or_default()).collect();
        Ok(lines.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_the_same_in_all_languages_or_has_one_for_each() {
        let example = json!({
            "props": { "title": { "en": "Hello", "nb": "Hei" }, "look": "calm", "en": "a setting", "text": { "text": "x", "marks": [] } },
            "slots": { "default": [{ "type": "core/paragraph", "props": { "text": { "en": "Only English" } } }] },
            "given": { "items": [{ "name": { "en": "Rye", "nb": "Rug" } }], "is_new": true },
        });
        let [en, nb] = read(&example).unwrap();
        assert_eq!(
            (&en["props"]["title"], &nb["props"]["title"]),
            (&json!("Hello"), &json!("Hei"))
        );
        assert_eq!(
            (&en["given"]["items"][0], &nb["given"]["items"][0]),
            (&json!({ "name": "Rye" }), &json!({ "name": "Rug" }))
        );
        for one in [&en, &nb] {
            assert_eq!(one["slots"]["default"][0]["props"]["text"], "Only English");
            assert_eq!(one["props"]["en"], "a setting");
            assert_eq!(one["props"]["text"], example["props"]["text"]);
            assert_eq!(one["given"]["is_new"], true);
        }
        let wrong = read(&json!({ "props": { "title": { "nb": "Hei" } } })).unwrap_err();
        assert!(wrong.contains("title") && wrong.contains("English"), "{wrong}");
        assert_eq!(read(&Json::Null).unwrap(), [Json::Null, Json::Null]);
    }
}
