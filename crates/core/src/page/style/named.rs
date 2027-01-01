//! Styles that a site gives a name, such as "Primary button" (record 0005, decision 20). An element that is `named` after
//! one has its look, and follows it when it changes.
//!
//! ```json
//! {"primary-button": {"name": "Primary button", "for": "core/button", "style": {"base": {"radius": "radius.full"}}}}
//! ```
//!
//! They are kept with the [design](crate::design) of the site, so a page gets both at the same moment. What somebody has
//! chosen for the element itself counts before the named style, and that before what the element has from the start.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value as Json, json};

use super::{ALL, HIDDEN, Property, Screens, Takes, check_among, own_tokens};
use crate::design::is_name;
use crate::page::element::one_line;
use crate::page::own_icons::icons_in;
use crate::schema::describe;
use crate::{Error, Result};

/// The most that a site has.
const MOST: usize = 100;
/// The most characters of what people call one.
pub(super) const MAX_NAME: usize = 60;

/// One of them.
#[derive(Debug, Clone, PartialEq)]
pub struct NamedStyle {
    /// What people call it.
    pub name: String,
    /// The type of the elements that it's for, such as `core/button`.
    pub element: String,
    pub(super) style: Map<String, Json>,
}

impl NamedStyle {
    fn to_json(&self) -> Json {
        let mut style = Json::Object(self.style.clone());
        style.sort_all_objects();
        json!({ "for": self.element, "name": self.name, "style": style })
    }

    /// What it says, as the style of an element does.
    pub(in crate::page) const fn style(&self) -> &Map<String, Json> {
        &self.style
    }

    /// The tokens in it that not every design has.
    pub(crate) fn own_tokens(&self) -> impl Iterator<Item = &str> {
        own_tokens(&self.style)
    }
}

/// The named styles of a site, by their short names, and how wide the windows are that all its styles change on. Whoever shows
/// an element has both.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NamedStyles(BTreeMap<String, NamedStyle>, Screens);

/// Those of a site that has none.
pub(in crate::page) static NONE: NamedStyles = NamedStyles(BTreeMap::new(), Screens::USUAL);

impl NamedStyles {
    /// Below which widths a window is a tablet and a phone.
    #[must_use]
    pub const fn screens(&self) -> Screens {
        self.1
    }

    pub(crate) const fn set_screens(&mut self, screens: Screens) {
        self.1 = screens;
    }

    /// The one with this short name.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&NamedStyle> {
        self.0.get(name)
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// All of them, by their short names.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &NamedStyle)> {
        self.0.iter().map(|(name, style)| (name.as_str(), style))
    }

    /// As they are stored, and as a change takes them.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let all = self.0.iter();
        all.map(|(name, style)| (name.clone(), style.to_json()))
            .collect::<Map<_, _>>()
            .into()
    }

    /// The look of this one for an element of the type `ty`. One that is gone, or is for others, says nothing.
    pub(in crate::page) fn look_of(&self, name: Option<&Json>, ty: &str) -> Option<&Map<String, Json>> {
        let style = self.get(name?.as_str()?)?;
        (style.element == ty).then_some(&style.style)
    }

    /// Change one: what `json` says of it, and the rest stays. `null` takes it away.
    pub(crate) fn change(&mut self, short: &str, json: &Json) -> Result<()> {
        let invalid = |message: String| Err(Error::Invalid(message));
        if !is_name(short) {
            return invalid(format!(
                "{:?} can't be the short name of a style: it's at most 30 lowercase letters, digits and hyphens",
                short.chars().take(60).collect::<String>()
            ));
        }
        if json.is_null() {
            self.0.remove(short);
            return Ok(());
        }
        let Some(says) = json.as_object() else {
            return invalid(format!("the style `{short}` must be an object, not {}", describe(json)));
        };
        crate::page::only_keys(says, &["name", "for", "style"], &format!("the style `{short}`"))?;
        let before = self.0.get(short);
        let text = |key: &str, was: Option<&str>| match says.get(key) {
            None => was.map(str::to_owned),
            Some(text) => text.as_str().map(|text| one_line(text).trim().to_owned()),
        };
        let name = text("name", before.map(|before| before.name.as_str()));
        let Some(name) = name.filter(|name| !name.is_empty() && name.chars().count() <= MAX_NAME) else {
            return invalid(format!(
                "the style `{short}` needs a `name` for people, of at most {MAX_NAME} characters"
            ));
        };
        let element = text("for", before.map(|before| before.element.as_str()));
        let Some(element) = element.filter(|ty| ty.len() <= 64 && ty.split_once('/').is_some()) else {
            return invalid(format!(
                "the style `{short}` needs `for`: the type of the elements it's for, such as `core/button`"
            ));
        };
        let style = match says.get("style") {
            None => before.map(|before| before.style.clone()).unwrap_or_default(),
            Some(Json::Object(style)) => {
                // A picture belongs to the page that it's on, and so does an icon of the site's own.
                let is_look = |property: &&'static Property| {
                    property.name != HIDDEN && !matches!(property.takes, Takes::Picture | Takes::Video)
                };
                let takes: Vec<&'static Property> = ALL.iter().filter(is_look).collect();
                if icons_in(style).next().is_some() {
                    return invalid(format!(
                        "the style `{short}` can only have an icon that every site has, not one of its own"
                    ));
                }
                check_among(&takes, "named style", style.clone())?
            }
            Some(other) => {
                return invalid(format!(
                    "the `style` of `{short}` must be an object, not {}",
                    describe(other)
                ));
            }
        };
        self.0.insert(short.to_owned(), NamedStyle { name, element, style });
        if self.0.len() > MOST {
            return invalid(format!("a site has at most {MOST} named styles"));
        }
        Ok(())
    }

    /// The tokens in those that aren't the same in `before`, when not every design has them.
    pub(crate) fn new_tokens<'a>(&'a self, before: &'a Self) -> BTreeSet<&'a str> {
        let new = self.0.iter().filter(|(name, style)| before.0.get(*name) != Some(style));
        new.flat_map(|(_, style)| style.own_tokens()).collect()
    }
}
