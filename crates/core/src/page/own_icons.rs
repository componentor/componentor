//! The icons of the site's own that a page shows (record 0014).
//!
//! An element says which one it is by its id, as it does with a picture. How it's drawn is looked up when it's shown, so an
//! icon that gets another drawing has it everywhere at once. Our own are part of the program, and need no looking up.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value as Json, json};

use super::details::BULLET;
use super::element::Kind;
use super::style::WIDTHS;
use super::{Element, Page};
use crate::Id;
use crate::content::OwnIcon;
use crate::content::icon_set::own_icon;
use crate::icons::{self, Drawing, Icon};

/// The icons of the site's own that something uses, as they are now. Those that are gone are `None`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Icons(BTreeMap<Id, Option<OwnIcon>>);

/// For whoever shows a page and knows of no icons but ours.
pub(super) static NONE: Icons = Icons(BTreeMap::new());

impl Icons {
    /// What became of the icons `ids`, of which `there` are left.
    #[must_use]
    pub fn new(ids: impl IntoIterator<Item = Id>, there: BTreeMap<Id, OwnIcon>) -> Self {
        let mut icons: BTreeMap<_, _> = ids.into_iter().map(|id| (id, None)).collect();
        icons.extend(there.into_iter().map(|(id, icon)| (id, Some(icon))));
        Self(icons)
    }

    /// The icon with `id`.
    #[must_use]
    pub fn get(&self, id: Id) -> Option<&OwnIcon> {
        self.0.get(&id)?.as_ref()
    }

    /// The icon that an element names, if it can be drawn.
    #[must_use]
    pub fn find(&self, icon: &str) -> Option<Icon<'_>> {
        match icons::find(icon) {
            Some(ours) => Some(Icon::Ours(ours)),
            None => self
                .get(own_icon(icon)?)?
                .drawing
                .as_ref()
                .map(|drawing| Icon::Own(Cow::Borrowed(drawing))),
        }
    }

    /// Read what [`to_json`](Self::to_json) wrote, for a program that shows pages without the database.
    #[must_use]
    pub fn from_json(json: &Json) -> Self {
        let one = |json: &Json| {
            let id: Id = json["id"].as_str()?.parse().ok()?;
            let icon = json["drawing"].is_object().then(|| OwnIcon {
                id,
                set: json["set"].as_str().and_then(|set| set.parse().ok()).unwrap_or(id),
                name: json["name"].as_str().unwrap_or_default().to_owned(),
                drawing: Drawing::from_json(&json["drawing"]),
            });
            Some((id, icon))
        };
        Self(json.as_array().into_iter().flatten().filter_map(one).collect())
    }

    /// These, and what `more` says about others and the same. Gives those that are new, or look different now.
    pub fn extend(&mut self, more: Self) -> BTreeSet<Id> {
        let is_new = |(id, icon): &(&Id, &Option<OwnIcon>)| self.0.get(id) != Some(icon);
        let new = more.0.iter().filter(is_new).map(|(id, _)| *id).collect();
        self.0.extend(more.0);
        new
    }

    /// Each of them drawn, by its id. The names inside each begin with `ids`.
    pub fn drawn(&self, ids: &str) -> impl Iterator<Item = (Id, String)> {
        let there = self.0.iter().filter_map(|(id, icon)| Some((id, icon.as_ref()?)));
        there.filter_map(move |(id, icon)| Some((*id, icon.drawing.as_ref()?.html(&format!("{ids}-{id}"), "icon"))))
    }

    /// Which there are, and what they are called when that is `named`. `whole` adds what a program needs to show each: `svg`
    /// is a file of its own, and `drawing` what it's made of.
    #[must_use]
    pub fn to_json(&self, named: bool, whole: bool) -> Json {
        let one = |(id, icon): (&Id, &Option<OwnIcon>)| {
            let Some(icon) = icon else {
                return json!({ "id": id.to_string(), "state": "gone" });
            };
            let mut json = json!({ "id": id.to_string(), "state": "there" });
            if named {
                json["name"] = icon.name.as_str().into();
            }
            if whole && let Some(drawing) = &icon.drawing {
                json["svg"] = drawing.file().into();
                json["drawing"] = drawing.to_json();
            }
            json
        };
        self.0.iter().map(one).collect()
    }
}

/// The icons of the site's own in a style as it's stored.
pub(super) fn icons_in(style: &Map<String, Json>) -> impl Iterator<Item = Id> {
    let widths = WIDTHS.iter().filter_map(|width| style.get(*width));
    widths.filter_map(|says| own_icon(says.get(BULLET)?.as_str()?))
}

impl Element {
    /// The icons of the site's own that this element shows.
    fn own_icons(&self) -> impl Iterator<Item = Id> {
        let settings = self
            .definition()
            .into_iter()
            .flat_map(|definition| &definition.settings);
        let icons = settings.filter(|setting| setting.kind == Kind::Icon);
        icons.filter_map(|setting| own_icon(self.props.get(&setting.name)?.as_str()?))
    }
}

impl Page {
    /// The icons of the site's own on it, from top to bottom.
    pub fn own_icons(&self) -> impl Iterator<Item = Id> {
        self.elements()
            .flat_map(|element| element.own_icons().chain(icons_in(&element.style)))
    }
}
