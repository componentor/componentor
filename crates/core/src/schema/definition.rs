//! The definition of a field, and the JSON it's stored as.

use std::collections::BTreeSet;

use serde_json::{Map, Value as Json};

use super::check::check_default;
use super::describe;
use crate::record::validate_field_name;
use crate::{Error, Result};

/// How many levels of fields there may be: five of those that hold others, and what is in the innermost.
pub const MAX_DEPTH: usize = 6;
/// The most fields in one field group, the ones inside others included.
pub const MAX_FIELDS: usize = 200;
/// The most choices in one select.
const MAX_CHOICES: usize = 500;
/// The most rows of a repeater or flexible content, and entries of a relation or gallery.
pub const MAX_ROWS: u64 = 1_000;
/// The most characters in a name that people see.
const MAX_LABEL: usize = 255;
/// The main content of a post, which every post type has without a definition. A field group can define
/// it to say more about it.
pub const CONTENT: &str = "content";
/// The picture that stands for an entry: at the top, in lists and when someone shares it (record 0009, decision 5). Posts
/// and pages have it without a definition, and any other type has it when it gets an image field with this name.
pub const MAIN_PICTURE: &str = "main_picture";
/// What search engines show as the title of an entry, when it isn't the entry's own (record 0016). Every post type has this and
/// the next three without a definition.
pub const SEARCH_TITLE: &str = "search_title";
/// What search engines and shared links say about an entry, when it isn't the start of its text.
pub const SEARCH_DESCRIPTION: &str = "search_description";
/// What shared links show, when it isn't the main picture.
pub const SEARCH_PICTURE: &str = "search_picture";
/// Whether search engines are asked to leave an entry out.
pub const SEARCH_HIDDEN: &str = "search_hidden";
/// The key of a flexible row that says which layout it has.
pub const LAYOUT: &str = "layout";

/// One field of an entry, as someone defined it.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// The key of its value. Lowercase letters, digits and underscores.
    pub name: String,
    /// The name people see.
    pub label: String,
    /// What to fill in, in a sentence or two. May be empty.
    pub help: String,
    /// Whether an entry needs a value before it's published.
    pub required: bool,
    /// The value of a new entry that doesn't name the field.
    pub default: Option<Json>,
    /// Whether every language version has the same value (record 0004, decision 9).
    pub same_in_every_language: bool,
    /// When people see it. A field they don't see isn't required, but keeps its value.
    pub show_when: Option<ShowWhen>,
    /// What the button says that adds a row, such as `Add a stop`. Only for a type with rows, and empty for the usual words.
    pub add_label: String,
    /// What it holds.
    pub ty: FieldType,
}

/// Shown when another field next to it has one of these values.
#[derive(Debug, Clone, PartialEq)]
pub struct ShowWhen {
    /// The other field's name.
    pub field: String,
    /// The values that show this one.
    pub is: Vec<Json>,
}

/// One option of a select.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// What is stored.
    pub value: String,
    /// What people see.
    pub label: String,
}

/// One kind of row in flexible content.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    /// What a row stores under `layout`.
    pub name: String,
    /// What people see.
    pub label: String,
    /// The fields of the row.
    pub fields: Vec<Field>,
}

/// What a relation points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Target {
    /// Posts, of any type or some types.
    Posts,
    /// Terms, of any taxonomy or some.
    Terms,
    /// Users.
    Users,
}

impl Target {
    const ALL: [(&'static str, Self); 3] = [("posts", Self::Posts), ("terms", Self::Terms), ("users", Self::Users)];

    /// The one with this name: `posts`, `terms` or `users`.
    #[must_use]
    pub fn called(name: &str) -> Option<Self> {
        let mut all = Self::ALL.into_iter();
        all.find_map(|(called, target)| (called == name).then_some(target))
    }
}

/// What a field holds (record 0001, decision 22).
#[derive(Debug, Clone, PartialEq)]
pub enum FieldType {
    /// Plain text.
    Text {
        /// Whether it may have line breaks.
        multiline: bool,
        /// The most characters.
        max_length: Option<u64>,
    },
    /// Text with formatting: see [`rich_text`](super::rich_text).
    RichText,
    /// The main content of a post: a [page](crate::page) of elements. Only the field `content` is one.
    Page,
    /// A number.
    Number {
        /// The smallest.
        min: Option<f64>,
        /// The largest.
        max: Option<f64>,
        /// Whether it can't have decimals.
        whole: bool,
    },
    /// A date, or a moment.
    Date {
        /// Whether it has a time, stored in UTC.
        time: bool,
    },
    /// One or more of some choices.
    Select {
        /// The choices.
        choices: Vec<Choice>,
        /// Whether several can be chosen.
        multiple: bool,
    },
    /// Yes or no.
    TrueFalse,
    /// An image from the media library.
    Image,
    /// Several images.
    Gallery,
    /// A file from the media library.
    File,
    /// A web address, with a text.
    Link,
    /// A color, such as `#c0392b`.
    Color,
    /// Other entries.
    Relation {
        /// What they are.
        to: Target,
        /// The post types or taxonomies they may have. Empty for any.
        only: Vec<String>,
        /// Whether there can be several.
        multiple: bool,
        /// The most of them.
        max: Option<u64>,
    },
    /// Fields that belong together.
    Group(Vec<Field>),
    /// Rows with the same fields.
    Repeater {
        /// The fields of each row.
        fields: Vec<Field>,
        /// The fewest rows, once it's published.
        min: Option<u64>,
        /// The most rows.
        max: Option<u64>,
    },
    /// Rows that each choose their fields.
    FlexibleContent {
        /// The kinds of row.
        layouts: Vec<Layout>,
        /// The fewest rows, once it's published.
        min: Option<u64>,
        /// The most rows.
        max: Option<u64>,
    },
    /// A type from a newer version. Its values are kept, but can't change.
    Newer(String),
}

/// The names of the types, as stored.
pub const TYPES: [&str; 16] = [
    "text",
    "rich_text",
    "number",
    "date",
    "select",
    "true_false",
    "image",
    "gallery",
    "file",
    "link",
    "color",
    "relation",
    "group",
    "repeater",
    "flexible_content",
    "page",
];

impl FieldType {
    /// The stored name.
    #[must_use]
    pub fn name(&self) -> &str {
        TYPES[match self {
            Self::Text { .. } => 0,
            Self::RichText => 1,
            Self::Number { .. } => 2,
            Self::Date { .. } => 3,
            Self::Select { .. } => 4,
            Self::TrueFalse => 5,
            Self::Image => 6,
            Self::Gallery => 7,
            Self::File => 8,
            Self::Link => 9,
            Self::Color => 10,
            Self::Relation { .. } => 11,
            Self::Group(_) => 12,
            Self::Repeater { .. } => 13,
            Self::FlexibleContent { .. } => 14,
            Self::Page => 15,
            Self::Newer(name) => return name,
        }]
    }

    /// Whether people add rows to it with a button.
    #[must_use]
    pub const fn has_rows(&self) -> bool {
        matches!(
            self,
            Self::Repeater { .. } | Self::FlexibleContent { .. } | Self::Gallery
        )
    }

    /// Whether it's one plain value, which can have a default.
    const fn is_plain(&self) -> bool {
        matches!(
            self,
            Self::Text { .. }
                | Self::RichText
                | Self::Number { .. }
                | Self::Date { .. }
                | Self::Select { .. }
                | Self::TrueFalse
                | Self::Link
                | Self::Color
        )
    }
}

impl Field {
    /// A field with only a name and a type.
    #[must_use]
    pub fn new(name: &str, ty: FieldType) -> Self {
        Self {
            name: name.to_owned(),
            label: name.to_owned(),
            help: String::new(),
            required: false,
            default: None,
            same_in_every_language: false,
            show_when: None,
            add_label: String::new(),
            ty,
        }
    }

    /// Read a list of definitions that someone wrote. Anything unknown is refused, so a misspelled
    /// setting doesn't go unnoticed.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`], which names the field and what is wrong with it.
    pub fn read_new(json: &Json) -> Result<Vec<Self>> {
        let reading = &mut Reading {
            strict: true,
            is_begun: false,
            count: 0,
        };
        reading.fields(json, 1, "")
    }

    /// The same for definitions that somebody still works on: a list can have no fields yet, and a select no choices.
    ///
    /// # Errors
    ///
    /// As [`read_new`](Self::read_new).
    pub fn read_begun(json: &Json) -> Result<Vec<Self>> {
        let reading = &mut Reading {
            strict: true,
            is_begun: true,
            count: 0,
        };
        reading.fields(json, 1, "")
    }

    /// Read a list of definitions that is stored. A newer version may have written it, so settings that
    /// aren't known are ignored, and a type that isn't known keeps its values.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`], which names the field and what is wrong with it.
    pub fn read_stored(json: &Json) -> Result<Vec<Self>> {
        let reading = &mut Reading {
            strict: false,
            is_begun: false,
            count: 0,
        };
        reading.fields(json, 1, "")
    }

    /// The form that is stored, without the settings that have their usual value.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let mut out = Map::new();
        let mut set = |key: &str, value: Json| drop(out.insert(key.to_owned(), value));
        set("name", self.name.clone().into());
        set("label", self.label.clone().into());
        set("type", self.ty.name().into());
        if !self.help.is_empty() {
            set("help", self.help.clone().into());
        }
        if self.required {
            set("required", true.into());
        }
        if let Some(default) = &self.default {
            set("default", default.clone());
        }
        if self.same_in_every_language {
            set("same_in_every_language", true.into());
        }
        if let Some(when) = &self.show_when {
            set("show_when", serde_json::json!({ "field": when.field, "is": when.is }));
        }
        if !self.add_label.is_empty() {
            set("add_label", self.add_label.clone().into());
        }
        let mut yes = |key: &str, value: bool| {
            if value {
                out.insert(key.to_owned(), true.into());
            }
        };
        match &self.ty {
            FieldType::Text { multiline, .. } => yes("multiline", *multiline),
            FieldType::Number { whole, .. } => yes("whole", *whole),
            FieldType::Date { time } => yes("time", *time),
            FieldType::Select { multiple, .. } | FieldType::Relation { multiple, .. } => yes("multiple", *multiple),
            _ => {}
        }
        let mut some = |key: &str, value: Option<Json>| {
            if let Some(value) = value {
                out.insert(key.to_owned(), value);
            }
        };
        match &self.ty {
            FieldType::Text { max_length, .. } => some("max_length", max_length.map(Json::from)),
            FieldType::Number { min, max, .. } => {
                some("min", min.map(super::check::number));
                some("max", max.map(super::check::number));
            }
            FieldType::Select { choices, .. } => {
                let choice = |choice: &Choice| serde_json::json!({ "value": choice.value, "label": choice.label });
                some("choices", Some(choices.iter().map(choice).collect()));
            }
            FieldType::Relation { to, only, max, .. } => {
                let to = Target::ALL.iter().find(|(_, target)| target == to);
                some("to", to.map(|(name, _)| Json::from(*name)));
                some("only", (!only.is_empty()).then(|| only.clone().into()));
                some("max", max.map(Json::from));
            }
            FieldType::Group(fields) => some("fields", Some(list(fields))),
            FieldType::Repeater { fields, min, max } => {
                some("fields", Some(list(fields)));
                some("min", min.map(Json::from));
                some("max", max.map(Json::from));
            }
            FieldType::FlexibleContent { layouts, min, max } => {
                let layout = |layout: &Layout| {
                    serde_json::json!({
                        "name": layout.name,
                        "label": layout.label,
                        "fields": list(&layout.fields),
                    })
                };
                some("layouts", Some(layouts.iter().map(layout).collect()));
                some("min", min.map(Json::from));
                some("max", max.map(Json::from));
            }
            _ => {}
        }
        Json::Object(out)
    }
}

/// The stored form of a list of fields.
fn list(fields: &[Field]) -> Json {
    fields.iter().map(Field::to_json).collect()
}

struct Reading {
    /// Whether anything unknown is wrong.
    strict: bool,
    /// Whether something can still have nothing in it.
    is_begun: bool,
    count: usize,
}

impl Reading {
    fn fields(&mut self, json: &Json, depth: usize, place: &str) -> Result<Vec<Field>> {
        let wrong = |what: String| Error::Invalid(format!("{}{what}", start(place)));
        let list = json
            .as_array()
            .ok_or_else(|| wrong(format!("the fields must be a list, not {}", describe(json))))?;
        if depth > MAX_DEPTH {
            return Err(wrong(format!("fields can be at most {MAX_DEPTH} levels deep")));
        }
        let mut fields: Vec<Field> = Vec::with_capacity(list.len());
        for definition in list {
            self.count += 1;
            if self.count > MAX_FIELDS {
                return Err(Error::Invalid(format!(
                    "a field group holds at most {MAX_FIELDS} fields"
                )));
            }
            let field = self.field(definition, depth, place)?;
            if fields.iter().any(|known| known.name == field.name) {
                return Err(wrong(format!("two fields are called `{}`", field.name)));
            }
            fields.push(field);
        }
        for field in &fields {
            if let Some(when) = &field.show_when {
                let other = fields.iter().find(|other| other.name == when.field);
                let fits = other.is_some_and(|other| {
                    other.name != field.name
                        && matches!(
                            other.ty,
                            FieldType::Text { .. }
                                | FieldType::Number { .. }
                                | FieldType::Select { .. }
                                | FieldType::TrueFalse
                                | FieldType::Newer(_)
                        )
                });
                if !fits {
                    return Err(wrong(format!(
                        "the field `{}`: `show_when` must name a text, number, select or true_false field next to it, \
                         not `{}`",
                        field.name, when.field
                    )));
                }
            }
        }
        Ok(fields)
    }

    fn field(&mut self, json: &Json, depth: usize, place: &str) -> Result<Field> {
        let object = json
            .as_object()
            .ok_or_else(|| Error::Invalid(format!("{}a field must be an object, not {json}", start(place))))?;
        let name = object.get("name").and_then(Json::as_str).unwrap_or_default();
        if name.is_empty() {
            return Err(Error::Invalid(format!("{}a field needs a `name`", start(place))));
        }
        let path = if place.is_empty() {
            name.to_owned()
        } else {
            format!("{place}.{name}")
        };
        validate_field_name(name).map_err(|_| {
            Error::Invalid(format!(
                "{}`{name}` can't be a field's name: use lowercase letters, digits and underscores, starting with a \
                 letter, at most 64 of them",
                start(place)
            ))
        })?;
        let mut read = Settings::new(object, format!("the field `{path}`"));
        read.known.insert("name".into());
        let label = read.text("label", MAX_LABEL)?.filter(|label| !label.trim().is_empty());
        let mut field = Field {
            name: name.to_owned(),
            label: label.unwrap_or_else(|| name.to_owned()),
            help: read.text("help", 2_000)?.unwrap_or_default(),
            required: read.yes("required")?,
            default: None,
            same_in_every_language: read.yes("same_in_every_language")?,
            show_when: read.show_when()?,
            add_label: String::new(),
            ty: FieldType::TrueFalse,
        };
        if field.same_in_every_language && depth > 1 {
            return Err(read.wrong("only a field that isn't inside another can be the same in every language"));
        }
        let ty = read.text("type", MAX_LABEL)?.unwrap_or_default();
        field.ty = self.ty(&ty, &mut read, depth, &path)?;
        if field.ty.has_rows() {
            field.add_label = read.text("add_label", 60)?.unwrap_or_default().trim().to_owned();
        }
        if let Some(default) = read.get("default").filter(|default| !default.is_null()) {
            if !field.ty.is_plain() && !matches!(field.ty, FieldType::Newer(_)) {
                return Err(read.wrong(&format!("a {ty} can't have a default")));
            }
            field.default = check_default(&field, default)
                .map_err(|problem| read.wrong(&format!("the default doesn't fit: {problem}")))?;
        }
        if self.strict {
            read.no_others()?;
        }
        Ok(field)
    }

    fn ty(&mut self, name: &str, read: &mut Settings<'_>, depth: usize, path: &str) -> Result<FieldType> {
        Ok(match name {
            "text" => FieldType::Text {
                multiline: read.yes("multiline")?,
                max_length: read.count("max_length", u64::from(u32::MAX))?,
            },
            "rich_text" => FieldType::RichText,
            "page" if depth == 1 && path == CONTENT => FieldType::Page,
            "page" => {
                return Err(read.wrong(&format!(
                    "only the main content, the field `{CONTENT}`, is a page. Use `rich_text` for other formatted text"
                )));
            }
            "number" => {
                let (min, max) = (read.number("min")?, read.number("max")?);
                read.in_order(min, max)?;
                FieldType::Number {
                    min,
                    max,
                    whole: read.yes("whole")?,
                }
            }
            "date" => FieldType::Date {
                time: read.yes("time")?,
            },
            "select" => FieldType::Select {
                choices: read.choices(self.is_begun)?,
                multiple: read.yes("multiple")?,
            },
            "true_false" => FieldType::TrueFalse,
            "image" => FieldType::Image,
            "gallery" => FieldType::Gallery,
            "file" => FieldType::File,
            "link" => FieldType::Link,
            "color" => FieldType::Color,
            "relation" => {
                let to = read.text("to", MAX_LABEL)?.unwrap_or_default();
                let to = Target::called(&to).ok_or_else(|| read.wrong("`to` must be `posts`, `terms` or `users`"))?;
                let only = read.names("only")?;
                if to == Target::Users && !only.is_empty() {
                    return Err(read.wrong("`only` is for posts and terms"));
                }
                FieldType::Relation {
                    to,
                    only,
                    multiple: read.yes("multiple")?,
                    max: read.count("max", MAX_ROWS)?,
                }
            }
            "group" => FieldType::Group(self.inside(read, depth, path)?),
            "repeater" => {
                let fields = self.inside(read, depth, path)?;
                let (min, max) = read.rows()?;
                FieldType::Repeater { fields, min, max }
            }
            "flexible_content" => {
                let layouts = self.layouts(read, depth, path)?;
                let (min, max) = read.rows()?;
                FieldType::FlexibleContent { layouts, min, max }
            }
            "" => return Err(read.wrong(&format!("needs a `type`: {}", TYPES.join(", ")))),
            _ if self.strict => {
                return Err(read.wrong(&format!("`{name}` is not a type. The types are {}", TYPES.join(", "))));
            }
            _ => FieldType::Newer(name.to_owned()),
        })
    }

    fn inside(&mut self, read: &mut Settings<'_>, depth: usize, path: &str) -> Result<Vec<Field>> {
        let fields = match read.get("fields") {
            None if self.is_begun => return Ok(Vec::new()),
            fields => fields.ok_or_else(|| read.wrong("needs `fields`"))?,
        };
        let fields = self.fields(fields, depth + 1, path)?;
        if fields.is_empty() && !self.is_begun {
            return Err(read.wrong("needs at least one field inside it"));
        }
        Ok(fields)
    }

    fn layouts(&mut self, read: &mut Settings<'_>, depth: usize, path: &str) -> Result<Vec<Layout>> {
        let list = read
            .get("layouts")
            .and_then(Json::as_array)
            .filter(|list| !list.is_empty());
        let list = match list {
            None if self.is_begun => return Ok(Vec::new()),
            list => list.ok_or_else(|| read.wrong("needs a list of `layouts`"))?,
        };
        let mut layouts: Vec<Layout> = Vec::with_capacity(list.len());
        for layout in list {
            let object = layout
                .as_object()
                .ok_or_else(|| read.wrong("a layout must be an object"))?;
            let name = object.get("name").and_then(Json::as_str).unwrap_or_default();
            if validate_field_name(name).is_err() || layouts.iter().any(|known| known.name == name) {
                return Err(read.wrong(&format!(
                    "every layout needs a name of its own, in lowercase letters, digits and underscores, not `{name}`"
                )));
            }
            let path = format!("{path}.{name}");
            let mut inner = Settings::new(object, format!("the layout `{path}`"));
            inner.known.insert("name".into());
            let label = inner.text("label", MAX_LABEL)?;
            let fields = match inner.get("fields") {
                Some(fields) => self.fields(fields, depth + 1, &path)?,
                None => Vec::new(),
            };
            if fields.iter().any(|field| field.name == LAYOUT) {
                return Err(inner.wrong("a field in a layout can't be called `layout`, which says what the row is"));
            }
            if self.strict {
                inner.no_others()?;
            }
            layouts.push(Layout {
                name: name.to_owned(),
                label: label.unwrap_or_else(|| name.to_owned()),
                fields,
            });
        }
        Ok(layouts)
    }
}

fn start(place: &str) -> String {
    if place.is_empty() {
        String::new()
    } else {
        format!("in `{place}`: ")
    }
}

/// Reads the settings of one definition, and knows which ones it has been asked for.
struct Settings<'a> {
    object: &'a Map<String, Json>,
    what: String,
    known: BTreeSet<String>,
}

impl<'a> Settings<'a> {
    const fn new(object: &'a Map<String, Json>, what: String) -> Self {
        Self {
            object,
            what,
            known: BTreeSet::new(),
        }
    }

    fn wrong(&self, problem: &str) -> Error {
        Error::Invalid(format!("{}: {problem}", self.what))
    }

    fn get(&mut self, key: &str) -> Option<&'a Json> {
        self.known.insert(key.to_owned());
        self.object.get(key)
    }

    fn text(&mut self, key: &str, max: usize) -> Result<Option<String>> {
        match self.get(key) {
            None | Some(Json::Null) => Ok(None),
            Some(Json::String(text)) if text.chars().count() <= max && !text.contains('\0') => Ok(Some(text.clone())),
            Some(_) => Err(self.wrong(&format!("`{key}` must be text of at most {max} characters"))),
        }
    }

    fn yes(&mut self, key: &str) -> Result<bool> {
        match self.get(key) {
            None | Some(Json::Null) => Ok(false),
            Some(Json::Bool(value)) => Ok(*value),
            Some(_) => Err(self.wrong(&format!("`{key}` must be true or false"))),
        }
    }

    fn number(&mut self, key: &str) -> Result<Option<f64>> {
        match self.get(key) {
            None | Some(Json::Null) => Ok(None),
            Some(value) => match value.as_f64().and_then(super::check::exact) {
                Some(number) => Ok(Some(number)),
                None => Err(self.wrong(&format!("`{key}` must be a number"))),
            },
        }
    }

    fn count(&mut self, key: &str, most: u64) -> Result<Option<u64>> {
        match self.get(key) {
            None | Some(Json::Null) => Ok(None),
            Some(value) => match value.as_u64().filter(|count| (1..=most).contains(count)) {
                Some(count) => Ok(Some(count)),
                None => Err(self.wrong(&format!("`{key}` must be a whole number from 1 to {most}"))),
            },
        }
    }

    fn rows(&mut self) -> Result<(Option<u64>, Option<u64>)> {
        let (min, max) = (self.count("min", MAX_ROWS)?, self.count("max", MAX_ROWS)?);
        self.in_order(min, max)?;
        Ok((min, max))
    }

    fn in_order<T: PartialOrd>(&self, min: Option<T>, max: Option<T>) -> Result<()> {
        match (min, max) {
            (Some(min), Some(max)) if min > max => Err(self.wrong("`min` is larger than `max`")),
            _ => Ok(()),
        }
    }

    fn names(&mut self, key: &str) -> Result<Vec<String>> {
        let Some(value) = self.get(key).filter(|value| !value.is_null()) else {
            return Ok(Vec::new());
        };
        let names = value.as_array().and_then(|list| {
            list.iter()
                .map(|name| name.as_str().filter(|name| !name.is_empty() && !name.contains('\0')))
                .map(|name| name.map(str::to_owned))
                .collect::<Option<Vec<_>>>()
        });
        names.ok_or_else(|| self.wrong(&format!("`{key}` must be a list of names")))
    }

    fn choices(&mut self, can_be_none: bool) -> Result<Vec<Choice>> {
        let wrong = "needs a list of `choices`, each like {\"value\": \"red\", \"label\": \"Red\"}";
        let list = self
            .get("choices")
            .and_then(Json::as_array)
            .filter(|list| !list.is_empty());
        let list = match list {
            None if can_be_none => return Ok(Vec::new()),
            list => list.ok_or_else(|| self.wrong(wrong))?,
        };
        if list.len() > MAX_CHOICES {
            return Err(self.wrong(&format!("has more than {MAX_CHOICES} choices")));
        }
        let mut choices: Vec<Choice> = Vec::with_capacity(list.len());
        for choice in list {
            let text = |key: &str| {
                let text = choice.get(key).and_then(Json::as_str);
                text.filter(|text| !text.trim().is_empty() && !text.contains('\0') && text.chars().count() <= MAX_LABEL)
            };
            let value = choice
                .as_str()
                .filter(|value| !value.trim().is_empty() && !value.contains('\0'));
            let value = value.or_else(|| text("value")).ok_or_else(|| self.wrong(wrong))?;
            if choices.iter().any(|known| known.value == value) {
                return Err(self.wrong(&format!("has the choice `{value}` twice")));
            }
            choices.push(Choice {
                value: value.to_owned(),
                label: text("label").unwrap_or(value).to_owned(),
            });
        }
        Ok(choices)
    }

    fn show_when(&mut self) -> Result<Option<ShowWhen>> {
        let Some(when) = self.get("show_when").filter(|when| !when.is_null()) else {
            return Ok(None);
        };
        let field = when.get("field").and_then(Json::as_str);
        let is = when.get("is").and_then(Json::as_array);
        let plain = |value: &Json| match value {
            Json::Bool(_) => Some(value.clone()),
            Json::String(text) if !text.contains('\0') => Some(value.clone()),
            Json::Number(_) => value.as_f64().and_then(super::check::exact).map(super::check::number),
            _ => None,
        };
        let is = is.and_then(|is| is.iter().map(plain).collect::<Option<Vec<_>>>());
        match (field, is) {
            (Some(field), Some(is)) if !is.is_empty() => Ok(Some(ShowWhen {
                field: field.to_owned(),
                is,
            })),
            _ => Err(self.wrong("`show_when` must be like {\"field\": \"kind\", \"is\": [\"event\"]}")),
        }
    }

    fn no_others(&self) -> Result<()> {
        match self.object.keys().find(|key| !self.known.contains(*key)) {
            Some(key) => Err(self.wrong(&format!("doesn't have a setting `{key}`"))),
            None => Ok(()),
        }
    }
}
