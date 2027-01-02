//! The elements this version knows, and what each of them holds.
//!
//! An element is data: a type, a version of that type, settings, styles and slots with other elements (record 0005,
//! decision 5). One that isn't in this list, or has a newer version, is kept as it is (decision 16).
//!
//! Each declares itself in one place, a folder in `crates/core/elements` (decision 13):
//!
//! | File | What it says |
//! |---|---|
//! | `element.json` | Its settings, what it holds, which styles it takes and which it has from the start |
//! | `template.html` | Its [HTML](template) |
//! | `style.css` | Its look, made from the site's design. It's in every page that has the element. |
//! | `languages/` | Its [texts](words): its name, what it's for, and what its settings are called |
//!
//! Everything else comes from there: the check of what is saved, the page that visitors get, the panel in the builder,
//! the documentation of the API and what AI tools are told.
//!
//! **A type gets a new version when a setting or a rule of it changes,** because an older program refuses a page where a
//! type it knows says something it doesn't. The folder of the version before stays. So an element that is on a page goes
//! on as it is, with its own rules, its own HTML and its own look, after an update and after going back.
//!
//! **One that only gets more settings stays in its folder.** Each of them says `"since"`, the version that it came in. An
//! element has the lowest version that has all it says. So one that says nothing new is read by an older program too, and one
//! that is on a page already can say it at any time. Without them it has to look as it did before.
//!
//! Which elements there are is a value, [`Elements`], and nothing global: it can be another one a moment from now
//! (record 0001, decision 86).

pub(super) mod catalog;
mod check;
pub(super) mod css;
mod example;
pub(super) mod given;
mod set;
pub(super) mod template;
mod video;
pub(crate) mod words;

use std::sync::Arc;

use serde_json::{Map, Value as Json};

pub use catalog::style_schemas;
pub use given::{About, FromPlugins, Wanted};
pub use set::{Elements, Folder, Pack};
use template::{Around, Put, Template};
pub(super) use video::Film;
pub(crate) use video::Video;
pub(super) use video::cover_of;
pub use words::LANGUAGES;
use words::Words;
pub(super) use words::closest;

use super::style::{self, Property};
use crate::{Error, Result};

pub(super) const LIST: &str = "core/list";
pub(super) const LIST_ITEM: &str = "core/list-item";
pub(super) const HEADING: &str = "core/heading";
pub(super) const CAROUSEL: &str = "core/carousel";
pub(super) const ACCORDION: &str = "core/accordion";
pub(super) const ACCORDION_ITEM: &str = "core/accordion-item";
pub(super) const LOGO: &str = "core/logo";
/// The one that shows other entries.
pub(super) const ENTRIES: &str = "core/entries";
/// The element that shows each row of a list in a field.
pub(super) const ROWS: &str = "core/rows";
/// The element that shows a text with formatting in a field.
pub(super) const FORMATTED: &str = "core/formatted";
/// The one that goes from edge to edge.
pub(super) const SECTION: &str = "core/section";
/// The one that is CSS for the page it's on. Nothing is seen of it.
pub(super) const CSS: &str = "core/css";

/// The most characters of the description of a picture, and of what is written under it.
pub const MAX_WORDS: usize = 2_000;
/// How wide a picture is: as the text, or wider.
pub(super) const WIDTHS: &[&str] = &["text", "wide"];

/// What an element with a menu says around the links.
pub(super) const MENU_WORDS: [&str; 6] = [
    "menu-open",
    "menu-close",
    "menu-more",
    "menu-home",
    "menu-empty",
    "menu-new-tab",
];

/// What the buttons of a slide show say.
const SLIDE_WORDS: [&str; 4] = ["slide", "back", "on", "halt"];

/// What a map says before it's there.
const MAP_WORDS: [&str; 4] = ["show", "shows-from", "none", "needs-coordinates"];

/// What a list says around the entries.
const LIST_WORDS: [&str; 5] = [
    "list-section-hidden",
    "list-hidden",
    "list-more",
    "list-newest",
    "list-older",
];

/// What an element says that shows all of a field, where there's nothing in it.
const FIELD_WORDS: [&str; 3] = ["list-section-hidden", "list-hidden", "field-unchosen"];

/// The slot for what is inside an element that has one place for it.
pub(super) const DEFAULT_SLOT: &str = "default";

/// What a setting takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Kind {
    /// A text with marks. It's always called `text`.
    RichText,
    /// Words without marks, on one line.
    Text { most: usize },
    /// A whole number between two others.
    Number { min: u64, max: u64 },
    /// A number that can have decimals and be below nothing.
    Amount { min: i64, max: i64 },
    /// Yes or no. No when nobody says.
    TrueFalse,
    /// One of these. The first when nobody says.
    Select(Vec<String>),
    /// The id of a picture in the library. It's always called `picture`, and what it shows `description`.
    Image,
    /// Where a link goes. Empty when nobody has said.
    Link,
    /// The name of one of our icons, or the id of one of the site's own.
    Icon,
    /// The address of a video.
    Video,
    /// A menu of the site: the place that it was chosen for, such as `header`, or its id.
    Menu,
    /// The name of a type of entries, such as `post`.
    EntryType,
    /// The whole name of a field of the entry, such as `field.stops`: a list, or a text with formatting. Empty when nobody has
    /// said.
    EntryField { has_rows: bool },
}

#[derive(Debug)]
pub(super) struct Setting {
    pub name: String,
    pub kind: Kind,
    /// Whether an element can't be without it.
    pub required: bool,
    /// The version of the element that it came in. `None` when the first one in this folder had it.
    since: Option<u32>,
}

/// What can be inside an element.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Holds {
    Nothing,
    Anything,
    /// These, and perhaps those that this version doesn't know.
    Only {
        types: Vec<String>,
        unknown: bool,
    },
}

/// What an element type holds, in the version this program writes.
#[derive(Debug)]
pub(super) struct Definition {
    pub name: String,
    pub version: u32,
    /// The first version that this is the definition of. Those after it only have more settings.
    first: u32,
    /// Whether a new element doesn't get this version yet. A new version is first only read, and one release later also
    /// written. So the release before can always read what is on the pages, also side by side with this one (record
    /// 0005, decision 7).
    only_read: bool,
    group: String,
    /// The path of its drawing, on a grid of 24 units and with one stroke.
    icon: String,
    pub settings: Vec<Setting>,
    holds: Holds,
    /// The only elements it can be in. Empty for anywhere.
    only_in: Vec<String>,
    /// Whether it stands on the page itself, and in nothing else: it's about the whole window, and what is in something that
    /// moves would move with it.
    alone: bool,
    /// The groups of styles it takes.
    styles: Vec<String>,
    /// The same, one by one, in the order that they are written in.
    pub properties: Vec<&'static Property>,
    /// The styles it has when nobody has chosen others.
    pub starts: Map<String, Json>,
    /// The websites that visitors' browsers may ask for something because of it.
    pub outside: Vec<String>,
    /// The settings that say what it is to those who listen to the page. One of them is needed. Empty for an element that
    /// needs no name.
    pub named_by: Vec<String>,
    /// What it's given when somebody opens the page.
    pub given: given::Gifts,
    /// What it's given in its example, in each language.
    given_example: [Json; LANGUAGES.len()],
    /// What a new one begins as, in each language.
    example: [Json; LANGUAGES.len()],
    /// The plugin that it's from, when it isn't ours.
    from: Option<Pack>,
    pub template: Template,
    pub css: String,
    /// The class on its outermost tag that its own `style.css` is about. `None` when it has none.
    pub class: Option<String>,
    words: [Words; LANGUAGES.len()],
}

/// The definition of an element that is on a page, from the set that the page was read with. `None` when the set
/// hasn't got it.
///
/// It says nothing that the type and the version of the element don't, so all of them are equal.
#[derive(Debug, Clone, Default)]
pub(super) struct Known(pub Option<Arc<Definition>>);

impl PartialEq for Known {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// Whether an element of the type `name` may be directly inside `parent`, or on the page itself.
///
/// `parent` is `None` for the page. An element that isn't known takes anything, because only whoever made it knows its
/// rules.
pub(super) fn check_place(
    name: &str,
    known: Option<&Definition>,
    parent: Option<(&str, Option<&Definition>)>,
) -> Result<()> {
    let only_in = known.map(|own| own.only_in.as_slice()).unwrap_or_default();
    let is_away = !only_in.is_empty()
        && match parent {
            None => true,
            Some((_, None)) => false,
            Some((parent, Some(_))) => !only_in.iter().any(|one| one == parent),
        };
    let refuse = |place: String| Err(Error::Invalid(place));
    let away = || refuse(format!("a `{name}` can only be in a `{}`", only_in.join("` or a `")));
    if let Some((parent, _)) = parent.filter(|_| known.is_some_and(|own| own.alone)) {
        return refuse(format!("a `{name}` goes on the page itself, not in a `{parent}`"));
    }
    match parent {
        Some((parent, Some(rules))) => match &rules.holds {
            Holds::Nothing => refuse(format!("nothing can be inside a `{parent}`, so not a `{name}`")),
            Holds::Only { types, unknown }
                if !(types.iter().any(|one| one == name) || (known.is_none() && *unknown)) =>
            {
                refuse(format!(
                    "a `{parent}` holds only `{}`, not a `{name}`",
                    types.join("` and `")
                ))
            }
            Holds::Anything if is_away => away(),
            _ => Ok(()),
        },
        None if is_away => away(),
        _ => Ok(()),
    }
}

impl Definition {
    /// What its style can say that is called `name`.
    pub(super) fn property(&self, name: &str) -> Option<&'static Property> {
        self.properties.iter().find(|property| property.name == name).copied()
    }

    /// Read the files of an element, and check that they fit each other.
    pub fn read(files: &Folder) -> std::result::Result<Self, String> {
        let json: Json = serde_json::from_str(&files.element).map_err(|error| format!("an element.json: {error}"))?;
        let name = json["type"].as_str().ok_or("an element.json has no `type`")?.to_owned();
        Self::read_named(name.clone(), &json, files).map_err(|error| format!("the element {name}: {error}"))
    }

    fn read_named(name: String, json: &Json, files: &Folder) -> std::result::Result<Self, String> {
        const KNOWN: [&str; 16] = [
            "type",
            "version",
            "group",
            "icon",
            "settings",
            "holds",
            "holds_unknown",
            "only_in",
            "alone",
            "styles",
            "starts",
            "outside",
            "named_by",
            "example",
            "given",
            "only_read",
        ];
        let members = json.as_object().ok_or("it isn't an object")?;
        if let Some(other) = members.keys().find(|key| !KNOWN.contains(&key.as_str())) {
            return Err(format!("nobody knows `{other}`"));
        }
        let texts = |key: &str| -> std::result::Result<Vec<String>, String> {
            let list = match &json[key] {
                Json::Null => return Ok(Vec::new()),
                Json::Array(list) => list.iter().map(|one| one.as_str().map(str::to_owned)).collect(),
                _ => None,
            };
            list.ok_or_else(|| format!("`{key}` isn't a list of texts"))
        };
        let settings = match &json["settings"] {
            Json::Null => Vec::new(),
            Json::Array(list) => list.iter().map(Setting::read).collect::<std::result::Result<_, _>>()?,
            _ => return Err("`settings` isn't a list".into()),
        };
        let holds = match &json["holds"] {
            Json::Null => Holds::Nothing,
            Json::String(all) if all == "anything" => Holds::Anything,
            _ => Holds::Only {
                types: texts("holds")?,
                unknown: json["holds_unknown"] == true,
            },
        };
        let mut words = Vec::new();
        for (language, file) in LANGUAGES.iter().zip(&files.languages) {
            words.push(Words::read(file).map_err(|error| format!("the texts in {language}: {error}"))?);
        }
        let version = json["version"]
            .as_u64()
            .and_then(|version| u32::try_from(version).ok())
            .filter(|version| *version > 0)
            .ok_or("it has no `version`")?;
        let icon = json["icon"].as_str().ok_or("it has no `icon`")?;
        if icon.len() > 2_000
            || !icon
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b" .,-".contains(&byte))
        {
            return Err("its `icon` isn't the path of a drawing".into());
        }
        let first = first_of(version, &settings)?;
        let given = given::read(&json["given"])?;
        let class = class_of(&name, first).filter(|_| !files.style.trim().is_empty());
        let mut definition = Self {
            version,
            first,
            group: json["group"].as_str().ok_or("it has no `group`")?.to_owned(),
            icon: icon.to_owned(),
            template: Template::read(&files.template, &settings, &given)
                .map_err(|error| format!("its template: {error}"))?,
            settings,
            holds,
            only_in: texts("only_in")?,
            alone: json["alone"] == true,
            styles: texts("styles")?,
            properties: Vec::new(),
            only_read: json["only_read"] == true,
            starts: Map::new(),
            outside: texts("outside")?,
            named_by: texts("named_by")?,
            example: example::read(&json["example"])?,
            given,
            given_example: [Json::Null, Json::Null],
            css: css::read(&files.style, class.as_deref().filter(|_| !name.starts_with("core/")))
                .map_err(|error| format!("its style.css: {error}"))?,
            from: files.from.clone(),
            class,
            words: words.try_into().map_err(|_| "it needs its texts in every language")?,
            name,
        };
        // What is around the content of a page, and the lists of the site, are in one place that everything else counts on.
        let puts = definition.template.puts();
        if !definition.name.starts_with("core/") && puts.iter().any(|put| matches!(put, Put::Around(_))) {
            return Err(
                "its template can only show its own settings and what it's given, not `entries`, `rows`, \
                        `formatted`, `content` or `languages`"
                    .into(),
            );
        }
        let own = definition.settings.iter();
        let own = own.filter(|setting| matches!(setting.kind, Kind::Menu | Kind::EntryType | Kind::EntryField { .. }));
        if !definition.name.starts_with("core/") && own.count() > 0 {
            return Err(
                "only the site's own elements have a setting for a menu, a type of entries or a whole field".into(),
            );
        }
        if let Some(name) = definition
            .named_by
            .iter()
            .find(|name| definition.setting(name).is_none())
        {
            return Err(format!("it's named by `{name}`, which isn't one of its settings"));
        }
        if let Some(group) = definition.styles.iter().find(|group| style::of_group(group).is_none()) {
            return Err(format!("there's no group of styles called `{group}`"));
        }
        let names = definition.styles.iter().filter_map(|group| style::of_group(group));
        let names: Vec<&str> = names.flatten().copied().collect();
        let all = style::ALL.iter();
        definition.properties = all.filter(|property| names.contains(&property.name)).collect();
        if let Some(starts) = json["starts"].as_object() {
            definition.starts = style::check(&definition, starts.clone()).map_err(|error| error.to_string())?;
        }
        definition.given_example = definition.check_example()?;
        for text in definition.needed_texts() {
            if definition.words.iter().any(|words| words.get(&text).is_none()) {
                return Err(format!("the text `{text}` is missing in a language"));
            }
        }
        Ok(definition)
    }

    /// Whether this says what an element in `version` is.
    pub const fn is_of(&self, version: u32) -> bool {
        self.first <= version && version <= self.version
    }

    /// The version of an element with these settings: the lowest that has all of them.
    pub fn version_with(&self, props: &Map<String, Json>) -> u32 {
        let said = self.settings.iter().filter(|setting| props.contains_key(&setting.name));
        said.filter_map(|setting| setting.since).max().unwrap_or(self.first)
    }

    /// What can be in it.
    pub const fn holds(&self) -> &Holds {
        &self.holds
    }

    pub fn is_off(&self) -> bool {
        self.from.as_ref().is_some_and(|pack| pack.is_off)
    }

    /// Whether visitors could fill it in, and nobody would get it.
    pub fn is_dead(&self) -> bool {
        self.is_off() && self.template.has_fields()
    }

    /// The names of the texts that it can't be without.
    fn needed_texts(&self) -> Vec<String> {
        let mut names = vec!["name".to_owned(), "description".to_owned()];
        for setting in &self.settings {
            names.push(format!("setting-{}", setting.name));
            if let Kind::Select(choices) = &setting.kind {
                let choices = choices.iter();
                names.extend(choices.map(|choice| format!("choice-{}-{choice}", setting.name)));
            }
        }
        names.extend(self.template.puts().into_iter().filter_map(|put| match put {
            Put::Words(name) => Some(name.clone()),
            _ => None,
        }));
        if self.setting("menu").is_some() {
            names.extend(MENU_WORDS.map(str::to_owned));
        }
        for put in self.template.puts() {
            match put {
                Put::Around(Around::Entries) => names.extend(LIST_WORDS.map(str::to_owned)),
                Put::Around(Around::Rows | Around::Formatted) => names.extend(FIELD_WORDS.map(str::to_owned)),
                Put::Around(Around::Content) => names.push("content-here".to_owned()),
                Put::Around(Around::Slides) => names.extend(SLIDE_WORDS.map(str::to_owned)),
                Put::Around(Around::Mapped) => names.extend(MAP_WORDS.map(str::to_owned)),
                _ => {}
            }
        }
        names
    }

    /// One of its texts, in the language that is closest to `language`.
    pub fn text_in(&self, language: usize, name: &str) -> Option<&str> {
        self.words[language].get(name)
    }

    pub fn setting(&self, name: &str) -> Option<&Setting> {
        self.settings.iter().find(|setting| setting.name == name)
    }

    /// Whether it has a text that is edited as one, with marks or without.
    pub fn has_text(&self) -> bool {
        self.setting("text").is_some()
    }

    /// Whether that text can have marks.
    pub fn has_marks(&self) -> bool {
        self.setting("text")
            .is_some_and(|setting| setting.kind == Kind::RichText)
    }
}

/// The first version that a folder is about, from the settings that came later.
fn first_of(version: u32, settings: &[Setting]) -> std::result::Result<u32, String> {
    let later = || settings.iter().filter_map(|setting| setting.since);
    let Some(first) = later().min() else {
        return Ok(version);
    };
    if first < 2 || later().max() != Some(version) {
        return Err(format!(
            "the last of its settings with `since` came in its `version`, {version}, and none came in the first"
        ));
    }
    if let Some(one) = settings.iter().find(|one| one.required && one.since.is_some()) {
        return Err(format!("`{}` came later, so it can't be required", one.name));
    }
    Ok(first - 1)
}

/// The class of an element, such as `c-button`. Another version of it has another look, and both can be on a page.
fn class_of(name: &str, version: u32) -> Option<String> {
    let (pack, name) = name.split_once('/')?;
    let class = if pack == "core" {
        format!("c-{name}")
    } else {
        format!("{pack}--{name}")
    };
    Some(if version == 1 {
        class
    } else {
        format!("{class}-v{version}")
    })
}

impl Setting {
    fn read(json: &Json) -> std::result::Result<Self, String> {
        let name = json["name"].as_str().ok_or("a setting has no `name`")?.to_owned();
        let number = |key: &str| json[key].as_u64().ok_or_else(|| format!("`{name}` has no `{key}`"));
        let kind = match json["type"].as_str().unwrap_or_default() {
            "rich_text" if name == "text" => Kind::RichText,
            "rich_text" => return Err("a text with marks is always called `text`".into()),
            "text" => Kind::Text {
                most: json["max"]
                    .as_u64()
                    .and_then(|most| usize::try_from(most).ok())
                    .unwrap_or(MAX_WORDS),
            },
            "number" if json["whole"] == false => {
                let limit = |key: &str| json[key].as_i64().ok_or_else(|| format!("`{name}` has no `{key}`"));
                Kind::Amount {
                    min: limit("min")?,
                    max: limit("max")?,
                }
            }
            "number" => Kind::Number {
                min: number("min")?,
                max: number("max")?,
            },
            "true_false" => Kind::TrueFalse,
            "select" => {
                let choices = json["choices"].as_array().into_iter().flatten();
                let choices: Vec<String> = choices.filter_map(|one| one.as_str().map(str::to_owned)).collect();
                if choices.is_empty() {
                    return Err(format!("`{name}` has no `choices`"));
                }
                Kind::Select(choices)
            }
            "image" if name == "picture" => Kind::Image,
            "image" => return Err("a picture is always called `picture`".into()),
            "link" => Kind::Link,
            "icon" if name == "icon" || name.starts_with("icon-") => Kind::Icon,
            "icon" => return Err("an icon is called `icon`, or something that begins with `icon-`".into()),
            "video" => Kind::Video,
            "menu" if name == "menu" => Kind::Menu,
            "menu" => return Err("a menu is always called `menu`".into()),
            "entry_type" => Kind::EntryType,
            "entry_rows" => Kind::EntryField { has_rows: true },
            "entry_text" => Kind::EntryField { has_rows: false },
            other => return Err(format!("`{name}` has no type that anyone knows: {other:?}")),
        };
        Ok(Self {
            since: match &json["since"] {
                Json::Null => None,
                since => {
                    let since = since.as_u64().and_then(|since| u32::try_from(since).ok());
                    Some(since.ok_or_else(|| format!("`since` of `{name}` isn't a version"))?)
                }
            },
            name,
            kind,
            required: json["required"] == true,
        })
    }
}

/// Words on one line, without letters that no database keeps.
pub(crate) fn one_line(text: &str) -> String {
    text.chars()
        .filter(|letter| *letter != '\0')
        .map(|letter| if letter.is_control() { ' ' } else { letter })
        .collect()
}
