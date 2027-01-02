//! The check of the settings of an element.

use serde_json::{Map, Value as Json};

use super::{Definition, Kind, Setting, Video, one_line};
use crate::content::icon_set::own_icon;
use crate::content::menu::{LOCATIONS, location};
use crate::design::rounded;
use crate::icons;
use crate::page::text::{Text, check_href};
use crate::page::value::is_field;
use crate::schema::describe;
use crate::{Error, Id, Result};

impl Definition {
    /// The settings in the form to store.
    pub fn check(&self, mut props: Map<String, Json>) -> Result<Map<String, Json>> {
        for setting in self.settings.iter().filter(|setting| setting.name != "text") {
            setting.check(&self.name, &mut props)?;
            if setting.since.is_some() && props.get(&setting.name).is_some_and(|value| setting.is_usual(value)) {
                props.remove(&setting.name);
            }
        }
        if let Some(name) = props.keys().find(|name| !self.has(name)) {
            let mut names: Vec<_> = self.settings.iter().map(|setting| setting.name.as_str()).collect();
            // Those that everyone means last.
            names.retain(|name| *name != "text");
            if self.has_text() {
                names.push("text");
            }
            if self.has_marks() {
                names.push("marks");
            }
            let has = if names.is_empty() {
                "It has none".into()
            } else {
                format!("It has `{}`", names.join("`, `"))
            };
            return Err(Error::Invalid(format!(
                "a `{}` has no setting `{}`. {has}",
                self.name,
                name.chars().take(60).collect::<String>()
            )));
        }
        if self.has_text() {
            self.check_text(Text::from_props(&props)?)?.into_props(&mut props);
        }
        Ok(props)
    }

    /// The text in the form to store. One that takes no marks is on one line, as on a button.
    pub fn check_text(&self, text: Text) -> Result<Text> {
        let Some(Kind::Text { most }) = self.setting("text").map(|setting| &setting.kind) else {
            return Ok(text);
        };
        if !text.marks().is_empty() {
            return Err(Error::Invalid(format!(
                "the text of a `{}` has no marks. All of it looks the same",
                self.name
            )));
        }
        let text = one_line(text.as_str());
        if text.chars().count() > *most {
            return Err(too_long("text", &self.name, *most));
        }
        Ok(Text::plain(text))
    }

    fn has(&self, name: &str) -> bool {
        self.setting(name).is_some() || (name == "marks" && self.has_marks())
    }
}

fn too_long(name: &str, element: &str, most: usize) -> Error {
    Error::Invalid(format!(
        "`{name}` of a `{element}` must be text of at most {most} characters"
    ))
}

impl Setting {
    /// Whether `value` is the same as when nobody says anything. One that came in a later version isn't stored then, so the
    /// element stays one that older programs know.
    fn is_usual(&self, value: &Json) -> bool {
        match &self.kind {
            Kind::Select(choices) => *value == choices[0],
            _ => *value == false || *value == "",
        }
    }

    /// Put the value in `props` in the form to store.
    fn check(&self, element: &str, props: &mut Map<String, Json>) -> Result<()> {
        let name = &self.name;
        let wrong = |must: &str, value: Option<&Json>| {
            Err(Error::Invalid(format!(
                "`{name}` of a `{element}` must be {must}, not {}",
                value.map_or_else(|| "missing".into(), short)
            )))
        };
        match &self.kind {
            Kind::Number { min, max } => {
                if !self.required && props.get(name).is_none_or(Json::is_null) {
                    props.remove(name);
                    return Ok(());
                }
                let value = props.get(name).and_then(Json::as_u64);
                if !value.is_some_and(|value| (*min..=*max).contains(&value)) {
                    return wrong(&format!("a whole number from {min} to {max}"), props.get(name));
                }
            }
            Kind::Amount { min, max } => {
                if !self.required && props.get(name).is_none_or(Json::is_null) {
                    props.remove(name);
                    return Ok(());
                }
                #[expect(clippy::cast_precision_loss, reason = "the limits are far below where that begins")]
                let limits = *min as f64..=*max as f64;
                let value = props.get(name).and_then(Json::as_f64);
                let Some(value) = value.filter(|value| limits.contains(value)) else {
                    return wrong(&format!("a number from {min} to {max}"), props.get(name));
                };
                // One and the same number is stored as one and the same text.
                let value = rounded(value);
                #[expect(clippy::cast_possible_truncation, reason = "it's between the limits")]
                let value = if value.fract() == 0.0 {
                    (value as i64).into()
                } else {
                    value.into()
                };
                props.insert(name.clone(), value);
            }
            Kind::TrueFalse => {
                let value = props.entry(name.clone()).or_insert(Json::Bool(false));
                if !value.is_boolean() {
                    return Err(Error::Invalid(format!(
                        "`{name}` of a `{element}` must be true or false, not {}",
                        describe(value)
                    )));
                }
            }
            Kind::Image => {
                if !self.required && props.get(name).is_none_or(Json::is_null) {
                    props.remove(name);
                    return Ok(());
                }
                let id = props.get(name).and_then(Json::as_str);
                let Some(id) = id.and_then(|id| id.parse::<Id>().ok()) else {
                    return wrong("the id of a picture", props.get(name));
                };
                props.insert(name.clone(), id.to_string().into());
            }
            Kind::RichText | Kind::Text { .. } => {
                let most = match self.kind {
                    Kind::Text { most } => most,
                    _ => crate::page::MAX_CHARS,
                };
                let value = props.entry(name.clone()).or_insert_with(|| "".into());
                let words = value.as_str().map(one_line);
                *value = words
                    .filter(|words| words.chars().count() <= most)
                    .ok_or_else(|| too_long(name, element, most))?
                    .into();
            }
            Kind::Select(choices) => {
                let value = props.entry(name.clone()).or_insert_with(|| choices[0].as_str().into());
                if !value
                    .as_str()
                    .is_some_and(|value| choices.iter().any(|one| one == value))
                {
                    return wrong(&format!("`{}`", choices.join("` or `")), Some(value));
                }
            }
            Kind::Link => {
                let value = props.entry(name.clone()).or_insert_with(|| "".into());
                let Some(href) = value.as_str() else {
                    return wrong("an address", Some(value));
                };
                if !href.is_empty() {
                    check_href(href)?;
                }
            }
            Kind::Icon => {
                let value = props.entry(name.clone()).or_insert_with(|| "".into());
                let icon = value.as_str().unwrap_or_default();
                if let Some(id) = own_icon(icon) {
                    // Whether it's there is asked where the page is stored, as for a picture.
                    *value = id.to_string().into();
                } else if !(icons::find(icon).is_some() || (value == "" && !self.required)) {
                    let names: Vec<_> = icons::ours().iter().map(|icon| icon.name.as_str()).collect();
                    let names = names.join("`, `");
                    return wrong(
                        &format!("the id of one of the site's own icons, or the name of an icon: `{names}`"),
                        Some(value),
                    );
                }
            }
            Kind::Menu => {
                let value = props.entry(name.clone()).or_insert_with(|| LOCATIONS[0].name.into());
                let known = value.as_str().and_then(|menu| {
                    let place = location(menu).map(|place| place.name.to_owned());
                    place.or_else(|| Some(menu.parse::<Id>().ok()?.to_string()))
                });
                let Some(known) = known else {
                    let places = LOCATIONS.map(|place| place.name).join("`, `");
                    return wrong(
                        &format!("the id of a menu, or the place of one: `{places}`"),
                        Some(value),
                    );
                };
                *value = known.into();
            }
            Kind::EntryType => {
                let value = props.entry(name.clone()).or_insert_with(|| "post".into());
                let is_name = |name: &str| {
                    let mut bytes = name.bytes();
                    name.len() <= 64
                        && bytes.next().is_some_and(|first| first.is_ascii_lowercase())
                        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"_-".contains(&byte))
                };
                if !value.as_str().is_some_and(is_name) {
                    return wrong("the name of a type, such as `post`", Some(value));
                }
            }
            Kind::EntryField { .. } => {
                let value = props.entry(name.clone()).or_insert_with(|| "".into());
                if !value.as_str().is_some_and(|field| field.is_empty() || is_field(field)) {
                    return wrong("the name of a field of the entry, such as `field.stops`", Some(value));
                }
            }
            Kind::Video => {
                let value = props.get(name).and_then(Json::as_str);
                if value.and_then(Video::read).is_none() {
                    return wrong("the address of a video at YouTube or Vimeo", props.get(name));
                }
            }
        }
        Ok(())
    }
}

/// A value in a message, without letting it fill the message.
fn short(value: &Json) -> String {
    let text: String = value.to_string().chars().take(40).collect();
    format!("`{text}`")
}
