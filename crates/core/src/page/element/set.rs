//! The elements that a page can be made of, as one value that never changes.
//!
//! Whoever does something takes the set there is, and keeps it to the end: a [page](crate::page::Page) holds the one it
//! was read with. When elements come, go or get a new version, somebody makes another set, looks whether it's right, and
//! puts it in the place of the old one. Those who are busy with the old one aren't disturbed (record 0001, decision 86).

use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};

use serde_json::{Value as Json, json};

use super::{Definition, LANGUAGES};
use crate::page::Page;
use crate::ports::Rng;
use crate::{Error, Result};

/// The files of an element, as they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    /// `element.json`.
    pub element: String,
    /// `template.html`.
    pub template: String,
    /// `style.css`. Empty when it looks as the site's text does.
    pub style: String,
    /// The texts in each of [`LANGUAGES`].
    pub languages: [String; LANGUAGES.len()],
    /// The plugin that it's from. `None` for our own.
    pub from: Option<Pack>,
}

/// The plugin that an element is from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pack {
    /// Its name in each of [`LANGUAGES`].
    pub name: [String; LANGUAGES.len()],
    /// Whether it's turned off. Then what is on a page stays as it is, and nobody is offered a new one.
    pub is_off: bool,
}

impl Folder {
    /// For the core in the browser, which has only our own elements built in.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let from = self.from.as_ref();
        json!({
            "element": self.element, "template": self.template, "style": self.style, "languages": self.languages,
            "from": from.map(|pack| json!({ "name": pack.name, "is_off": pack.is_off })),
        })
    }

    #[must_use]
    pub fn from_json(json: &Json) -> Option<Self> {
        let text = |name: &str| json[name].as_str().map(str::to_owned);
        let texts = |json: &Json| -> Option<[String; LANGUAGES.len()]> {
            let texts: Option<Vec<_>> = json
                .as_array()?
                .iter()
                .map(|one| one.as_str().map(str::to_owned))
                .collect();
            texts?.try_into().ok()
        };
        let from = &json["from"];
        Some(Self {
            element: text("element")?,
            template: text("template")?,
            style: text("style")?,
            languages: texts(&json["languages"])?,
            from: match from {
                Json::Null => None,
                from => Some(Pack {
                    name: texts(&from["name"])?,
                    is_off: from["is_off"] == true,
                }),
            },
        })
    }
}

/// A set of elements. A copy of it is the same set, and costs nothing.
#[derive(Debug, Clone)]
pub struct Elements(Arc<Set>);

#[derive(Debug, Default)]
struct Set {
    /// In the order that people see them.
    all: Vec<Arc<Definition>>,
    /// The versions of each type, by its name.
    by_name: BTreeMap<String, Vec<Arc<Definition>>>,
    /// What plugins bring as whole pages: what is around the entries of a type until the site has a template for it, by the name
    /// of the type, and pages at addresses of their own, by `<plugin>/<address>`.
    brought: BTreeMap<String, Json>,
}

/// Numbers that are the same each time, so every copy of a site gives the same element the same id.
struct Same(Cell<u64>);

impl Rng for Same {
    fn fill_bytes(&self, buffer: &mut [u8]) -> Result<()> {
        for byte in buffer {
            // SplitMix64. It only has to be different from one element to the next.
            self.0.set(self.0.get().wrapping_add(0x9E37_79B9_7F4A_7C15));
            let word = self.0.get();
            let word = (word ^ (word >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            let word = (word ^ (word >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            *byte = (word ^ (word >> 31)).to_le_bytes()[3];
        }
        Ok(())
    }
}

macro_rules! folders {
    ($($name:literal $style:tt),+ $(,)?) => {
        [$(Folder {
            element: include_str!(concat!("../../../elements/", $name, "/element.json")).into(),
            template: include_str!(concat!("../../../elements/", $name, "/template.html")).into(),
            style: folders!(@style $name $style).into(),
            languages: [
                include_str!(concat!("../../../elements/", $name, "/languages/en.ftl")).into(),
                include_str!(concat!("../../../elements/", $name, "/languages/nb.ftl")).into(),
            ],
            from: None,
        }),+]
    };
    (@style $name:literal styled) => { include_str!(concat!("../../../elements/", $name, "/style.css")) };
    // It looks as the site's text does.
    (@style $name:literal plain) => { "" };
}

impl Elements {
    /// Our own elements, in the order that people see them.
    #[must_use]
    pub fn built_in() -> Self {
        // This never changes. What a site has is this or a set made from it.
        static BUILT_IN: LazyLock<Elements> = LazyLock::new(|| {
            let folders = folders! {
                "section" styled, "container" styled, "grid" styled, "carousel" styled, "accordion" styled, "accordion-item" styled, "spacer" styled, "divider" styled, "css" plain,
                "heading" plain, "paragraph" plain, "list" plain, "list-item" plain, "quote" plain, "counter" styled,
                "button" styled, "link" styled, "icon" styled, "picture" plain, "video" styled, "map" styled, "logo" styled, "menu" styled,
                "progress" styled, "entries" styled, "rows" styled, "formatted" styled, "content" styled, "languages" styled,
            };
            // The files are built in, so a mistake in one is found by the first test.
            Elements::none()
                .with(&folders)
                .unwrap_or_else(|error| panic!("{error}"))
        });
        BUILT_IN.clone()
    }

    /// No elements at all. A page read with it is only checked for its form: every element is one that nobody knows, and
    /// is kept as it is.
    #[must_use]
    pub fn none() -> Self {
        Self(Arc::default())
    }

    /// Another set, with these too. This one stays as it is.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] with what is wrong in which element, and there is no new set: also when one of this
    /// type and version is there already.
    pub fn with(&self, folders: &[Folder]) -> Result<Self> {
        let mut set = Set {
            all: self.0.all.clone(),
            by_name: self.0.by_name.clone(),
            brought: self.0.brought.clone(),
        };
        for folder in folders {
            let definition = Arc::new(Definition::read(folder).map_err(Error::Invalid)?);
            let versions = set.by_name.entry(definition.name.clone()).or_default();
            let place = versions.partition_point(|other| other.version < definition.version);
            if versions
                .iter()
                .any(|other| other.is_of(definition.version) || definition.is_of(other.version))
            {
                return Err(Error::Invalid(format!(
                    "there are two elements `{}` with version {}",
                    definition.name, definition.version
                )));
            }
            versions.insert(place, Arc::clone(&definition));
            set.all.push(definition);
        }
        Ok(Self(Arc::new(set)))
    }

    /// The elements that a text with formatting in a field can have: only those of ours that hold text.
    #[must_use]
    pub fn of_text() -> Self {
        static OF_TEXT: LazyLock<Elements> = LazyLock::new(|| {
            let names = ["paragraph", "heading", "list", "list-item", "quote"];
            Elements::built_in().only(|name| name.strip_prefix("core/").is_some_and(|name| names.contains(&name)))
        });
        OF_TEXT.clone()
    }

    /// Another set, without the elements whose names start with `pack/`, as when a plugin is turned off.
    #[must_use]
    pub fn without(&self, pack: &str) -> Self {
        self.only(|name| name.split_once('/').is_none_or(|(of, _)| of != pack))
    }

    fn only(&self, stays: impl Fn(&str) -> bool) -> Self {
        let all = self.0.all.iter().filter(|one| stays(&one.name)).cloned();
        let by_name = self.0.by_name.iter().filter(|(name, _)| stays(name));
        Self(Arc::new(Set {
            all: all.collect(),
            by_name: by_name.map(|(name, all)| (name.clone(), all.clone())).collect(),
            brought: self.0.brought.clone(),
        }))
    }

    /// Another set, where a page with these elements in its root is around the entries of the type `ty`, until the site has a
    /// template for them. The ids of the elements are always the same.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when it isn't a page of these elements, or has no place for the content.
    pub fn with_around(&self, ty: &str, root: &Json) -> Result<Self> {
        self.with_brought(ty, root, true)
    }

    /// Another set, where a plugin has a page of its own with these elements in its root: `name` is `<plugin>/<address>`. The ids
    /// of the elements are always the same.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when it isn't a page of these elements, or has a place for the content of another.
    pub fn with_page(&self, name: &str, root: &Json) -> Result<Self> {
        self.with_brought(name, root, false)
    }

    fn with_brought(&self, name: &str, root: &Json, has_content: bool) -> Result<Self> {
        let seed = name
            .bytes()
            .fold(7_u64, |seed, byte| seed.wrapping_mul(31).wrapping_add(byte.into()));
        let page = Page::from_new_json(&json!({ "root": root }), self, &Same(Cell::new(seed)))?;
        if page.elements().any(|element| element.ty() == "core/content") != has_content {
            let why = if has_content {
                "it has no `core/content`, so nobody would see what is written"
            } else {
                "it has `core/content`, and there is no entry whose content that could be"
            };
            return Err(Error::Invalid(why.into()));
        }
        let mut brought = self.0.brought.clone();
        brought.insert(name.to_owned(), page.to_json());
        Ok(Self(Arc::new(Set {
            all: self.0.all.clone(),
            by_name: self.0.by_name.clone(),
            brought,
        })))
    }

    /// What is around the entries of this type until the site has a template for it, when a plugin has something for that.
    #[must_use]
    pub fn around(&self, ty: &str) -> Option<&Json> {
        self.0.brought.get(ty)
    }

    /// The page that a plugin has at an address of its own, by `<plugin>/<address>`.
    #[must_use]
    pub fn page_at(&self, name: &str) -> Option<&Json> {
        self.0.brought.get(name).filter(|_| name.contains('/'))
    }

    /// The definition of an element type in the version that a page has.
    pub(in crate::page) fn get(&self, name: &str, version: u32) -> Option<&Arc<Definition>> {
        self.0.by_name.get(name)?.iter().find(|one| one.is_of(version))
    }

    /// The definition of an element type in the version that a new one gets.
    pub(in crate::page) fn newest(&self, name: &str) -> Option<&Arc<Definition>> {
        self.0
            .by_name
            .get(name)?
            .iter()
            .rfind(|one| !one.only_read && !one.is_off())
    }

    /// Each type in the version that a new one gets, in the order that people see them.
    pub(in crate::page) fn all(&self) -> impl Iterator<Item = &Arc<Definition>> {
        let is_newest = |one: &&Arc<Definition>| self.newest(&one.name).is_some_and(|newest| Arc::ptr_eq(newest, one));
        self.0.all.iter().filter(is_newest)
    }

    /// The same, and those of plugins that are off, in the newest version there is.
    pub(super) fn all_and_off(&self) -> impl Iterator<Item = &Arc<Definition>> {
        let is_newest = |one: &&Arc<Definition>| match self.newest(&one.name) {
            Some(newest) => Arc::ptr_eq(newest, one),
            None => {
                let last = self.0.by_name.get(&one.name).and_then(|all| all.last());
                one.is_off() && last.is_some_and(|last| Arc::ptr_eq(last, one))
            }
        };
        self.0.all.iter().filter(is_newest)
    }

    /// Each version of each type.
    pub(in crate::page) fn definitions(&self) -> impl Iterator<Item = &Arc<Definition>> {
        self.0.all.iter()
    }

    /// The names of the types, for messages.
    pub(in crate::page) fn names(&self) -> String {
        let names: Vec<_> = self.all().map(|definition| format!("`{}`", definition.name)).collect();
        names.join(", ")
    }

    /// The websites that visitors' browsers may ask for something because of an element.
    pub fn outside(&self) -> impl Iterator<Item = &str> {
        let all = self.0.all.iter();
        all.flat_map(|definition| definition.outside.iter().map(String::as_str))
    }
}

impl Default for Elements {
    fn default() -> Self {
        Self::built_in()
    }
}
