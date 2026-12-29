//! What an item can have besides a name, a place to lead to and others under it. All of it is optional, and an item that
//! was stored before there was any of it has none.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value as Json, json};

use crate::content::icon_set::own_icon;
use crate::{Error, Id, LanguageTag, Result, icons};

/// How many characters a description has at most.
pub const MAX_ABOUT: usize = 300;
/// How many roles can be chosen for one item.
const MOST_ROLES: usize = 50;

/// How what is under an item opens. Only an item on the first level opens anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Opens {
    /// As a list below it.
    #[default]
    List,
    /// As a panel as wide as the header, with a column for each item.
    Panel,
}

impl Opens {
    /// Every way.
    pub const ALL: [Self; 2] = [Self::List, Self::Panel];

    /// Its name in the API.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Panel => "panel",
        }
    }
}

/// Who sees an item. What is under it is hidden with it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum SeenBy {
    /// Every visitor.
    #[default]
    Everyone,
    /// Only who is signed in to the site.
    SignedIn,
    /// Only who isn't.
    SignedOut,
    /// Only who is signed in and has one of these roles, by their names.
    Roles(BTreeSet<String>),
}

/// Who looks at the site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Viewer {
    /// Somebody who isn't signed in.
    Visitor,
    /// A user of the site who is signed in, with the names of their roles.
    User(BTreeSet<String>),
}

impl SeenBy {
    /// Whether `viewer` sees it.
    #[must_use]
    pub fn is_for(&self, viewer: &Viewer) -> bool {
        match (self, viewer) {
            (Self::Everyone, _) | (Self::SignedIn, Viewer::User(_)) | (Self::SignedOut, Viewer::Visitor) => true,
            (Self::Roles(roles), Viewer::User(held)) => !roles.is_disjoint(held),
            _ => false,
        }
    }

    /// The roles that were chosen.
    pub fn roles(&self) -> impl Iterator<Item = &String> {
        match self {
            Self::Roles(roles) => Some(roles),
            _ => None,
        }
        .into_iter()
        .flatten()
    }

    fn to_json(&self) -> Json {
        match self {
            Self::Everyone => "everyone".into(),
            Self::SignedIn => "signed_in".into(),
            Self::SignedOut => "signed_out".into(),
            Self::Roles(roles) => json!({ "roles": roles }),
        }
    }

    fn from_json(json: &Json) -> Option<Self> {
        match json.as_str() {
            Some("everyone") => return Some(Self::Everyone),
            Some("signed_in") => return Some(Self::SignedIn),
            Some("signed_out") => return Some(Self::SignedOut),
            Some(_) => return None,
            None => {}
        }
        let members = json.as_object().filter(|members| members.len() == 1)?;
        let roles = members.get("roles")?.as_array()?.iter();
        Some(Self::Roles(
            roles
                .map(|role| role.as_str().map(str::to_owned))
                .collect::<Option<_>>()?,
        ))
    }
}

/// Everything an item can have besides.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Extras {
    /// A short text under the name, by language. Panels show it.
    pub about: BTreeMap<LanguageTag, String>,
    /// A picture of the media library. Panels show it.
    pub picture: Option<Id>,
    /// The name of one of the [`icons`], or the id of one that the site has itself.
    pub icon: Option<String>,
    /// Whether visitors see the icon alone. The name is still there for who can't see it.
    pub icon_only: bool,
    /// Whether it opens in a new tab.
    pub new_tab: bool,
    /// How what is under it opens.
    pub opens: Opens,
    /// Who sees it.
    pub seen_by: SeenBy,
}

/// What to change of them. What is `None` stays as it was.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExtrasEdit {
    /// Descriptions, by language. An empty one is taken away, and those of other languages stay.
    pub about: BTreeMap<LanguageTag, String>,
    /// Another picture, or none.
    pub picture: Option<Option<Id>>,
    /// Another icon, or none.
    pub icon: Option<Option<String>>,
    /// Whether visitors see the icon alone.
    pub icon_only: Option<bool>,
    /// Whether it opens in a new tab.
    pub new_tab: Option<bool>,
    /// How what is under it opens.
    pub opens: Option<Opens>,
    /// Who sees it.
    pub seen_by: Option<SeenBy>,
}

fn wrong(says: &str) -> Error {
    Error::Invalid(says.into())
}

fn yes_no(name: &str, json: &Json) -> Result<bool> {
    json.as_bool()
        .ok_or_else(|| Error::Invalid(format!("`{name}` must be `true` or `false`")))
}

impl ExtrasEdit {
    /// The names of what [`read`](Self::read) takes, for a message.
    pub(crate) const NAMES: &str = "`about`, `picture`, `icon`, `icon_only`, `new_tab`, `opens` and `seen_by`";

    /// Read one member of an item that somebody sends. Whether it's one of these.
    pub(crate) fn read(&mut self, name: &str, json: &Json, texts: impl Fn(&Json) -> Result<Texts>) -> Result<bool> {
        match name {
            "about" => self.about = texts(json)?,
            "picture" if json.is_null() => self.picture = Some(None),
            "picture" => {
                let id = json.as_str().and_then(|id| id.parse().ok());
                let id = id.ok_or_else(|| wrong("`picture` must be the id of a picture, or `null` for none"))?;
                self.picture = Some(Some(id));
            }
            "icon" if json.is_null() => self.icon = Some(None),
            "icon" => {
                // Whether the site has the icon with this id is asked when it's saved.
                let is_one = |icon: &&str| icons::find(icon).is_some() || own_icon(icon).is_some();
                let icon = json.as_str().filter(is_one).ok_or_else(|| {
                    wrong("`icon` must be the name of an icon, the id of one of the site's own, or `null` for none")
                })?;
                self.icon = Some(Some(icon.to_owned()));
            }
            "icon_only" => self.icon_only = Some(yes_no(name, json)?),
            "new_tab" => self.new_tab = Some(yes_no(name, json)?),
            "opens" => {
                let opens = Opens::ALL.into_iter().find(|opens| json == opens.as_str());
                self.opens = Some(opens.ok_or_else(|| wrong("`opens` must be `list` or `panel`"))?);
            }
            "seen_by" => {
                let seen_by = SeenBy::from_json(json).ok_or_else(|| {
                    wrong(
                        "`seen_by` must be `everyone`, `signed_in`, `signed_out`, or the names of roles, such as \
                         `{\"roles\": [\"editor\"]}`",
                    )
                })?;
                self.seen_by = Some(seen_by);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// What `before` is with this.
    pub(crate) fn over(&self, before: &Extras) -> Extras {
        let mut about = before.about.clone();
        put_over(&mut about, &self.about);
        Extras {
            about,
            picture: self.picture.unwrap_or(before.picture),
            icon: self.icon.clone().unwrap_or_else(|| before.icon.clone()),
            icon_only: self.icon_only.unwrap_or(before.icon_only),
            new_tab: self.new_tab.unwrap_or(before.new_tab),
            opens: self.opens.unwrap_or(before.opens),
            seen_by: self.seen_by.clone().unwrap_or_else(|| before.seen_by.clone()),
        }
    }
}

/// Texts by language.
pub(crate) type Texts = BTreeMap<LanguageTag, String>;

/// Put `edits` over `texts`. An empty one is taken away.
pub(crate) fn put_over(texts: &mut Texts, edits: &Texts) {
    for (tag, text) in edits {
        if text.is_empty() {
            texts.remove(tag);
        } else {
            texts.insert(tag.clone(), text.clone());
        }
    }
}

pub(crate) fn texts_to_json(texts: &Texts) -> Json {
    let texts = texts.iter().map(|(tag, text)| (tag.to_string(), text.clone().into()));
    Json::Object(texts.collect::<Map<_, _>>())
}

pub(crate) fn texts_from_json(json: &Json) -> Option<Texts> {
    let texts = json.as_object()?.iter();
    texts
        .map(|(tag, text)| Some((tag.parse().ok()?, text.as_str()?.to_owned())))
        .collect()
}

impl Extras {
    /// Check that an item can have these.
    pub(super) fn check(&self) -> Result<()> {
        for about in self.about.values() {
            if about.is_empty() || about.chars().count() > MAX_ABOUT {
                return Err(Error::Invalid(format!(
                    "the description of an item has 1 to {MAX_ABOUT} characters"
                )));
            }
        }
        match &self.seen_by {
            SeenBy::Roles(roles) if roles.is_empty() || roles.len() > MOST_ROLES => {
                Err(Error::Invalid(format!("`seen_by` has 1 to {MOST_ROLES} roles")))
            }
            _ => Ok(()),
        }
    }

    /// Put them into the JSON of an item. What it doesn't have isn't there.
    pub(crate) fn write_into(&self, json: &mut Json) {
        if !self.about.is_empty() {
            json["about"] = texts_to_json(&self.about);
        }
        if let Some(picture) = self.picture {
            json["picture"] = picture.to_string().into();
        }
        if let Some(icon) = &self.icon {
            json["icon"] = icon.clone().into();
        }
        for (name, is_so) in [("icon_only", self.icon_only), ("new_tab", self.new_tab)] {
            if is_so {
                json[name] = true.into();
            }
        }
        if self.opens != Opens::default() {
            json["opens"] = self.opens.as_str().into();
        }
        if self.seen_by != SeenBy::Everyone {
            json["seen_by"] = self.seen_by.to_json();
        }
    }

    /// Read them from the JSON of a stored item. An item that says who sees it in a way that isn't known here is for
    /// nobody, and everything else that isn't known is left out: a later version may have stored it.
    pub(super) fn from_json(json: &Json) -> Option<Self> {
        let is_so = |name: &str| json.get(name) == Some(&Json::Bool(true));
        Some(Self {
            about: match json.get("about") {
                None => BTreeMap::new(),
                Some(about) => texts_from_json(about)?,
            },
            picture: json.get("picture").and_then(|id| id.as_str()?.parse().ok()),
            icon: json.get("icon").and_then(Json::as_str).map(str::to_owned),
            icon_only: is_so("icon_only"),
            new_tab: is_so("new_tab"),
            opens: Opens::ALL
                .into_iter()
                .find(|opens| json["opens"] == opens.as_str())
                .unwrap_or_default(),
            seen_by: match json.get("seen_by") {
                None => SeenBy::Everyone,
                Some(seen_by) => SeenBy::from_json(seen_by).unwrap_or(SeenBy::Roles(BTreeSet::new())),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roles(names: &[&str]) -> SeenBy {
        SeenBy::Roles(names.iter().map(|&name| name.to_owned()).collect())
    }

    #[test]
    fn an_item_is_for_who_was_chosen() {
        let user = |role: &str| Viewer::User([role.to_owned(), "writer".into()].into());
        for (seen_by, visitor, editor, member) in [
            (SeenBy::Everyone, true, true, true),
            (SeenBy::SignedIn, false, true, true),
            (SeenBy::SignedOut, true, false, false),
            (roles(&["editor", "author"]), false, true, false),
            (roles(&[]), false, false, false),
        ] {
            let sees = [Viewer::Visitor, user("editor"), user("member")].map(|viewer| seen_by.is_for(&viewer));
            assert_eq!(sees, [visitor, editor, member], "{seen_by:?}");
        }
    }

    #[test]
    fn what_a_later_version_stored_is_left_out_and_never_shown_to_more_people() {
        let json = json!({ "opens": "free", "seen_by": { "groups": ["a"] }, "icon": "not-drawn-yet", "more": 1 });
        let extras = Extras::from_json(&json).unwrap();
        assert_eq!((extras.opens, &extras.seen_by), (Opens::List, &roles(&[])));
        assert_eq!(Extras::from_json(&json!({})).unwrap(), Extras::default());
    }

    #[test]
    fn what_is_wrong_is_said() {
        let read = |name: &str, json: Json| ExtrasEdit::default().read(name, &json, |_| Ok(Texts::new()));
        for (name, json) in [
            ("picture", json!("x")),
            ("icon", json!("nothing-of-ours")),
            ("icon_only", json!("yes")),
            ("opens", json!("wide")),
            ("seen_by", json!("editor")),
            ("seen_by", json!({ "roles": "editor" })),
            ("seen_by", json!({ "roles": [], "more": 1 })),
        ] {
            assert!(read(name, json.clone()).is_err(), "{name} {json}");
        }
        assert!(!read("title", json!("x")).unwrap());
        assert!(read("icon", json!(null)).unwrap() && read("seen_by", json!({ "roles": ["editor"] })).unwrap());
    }
}
