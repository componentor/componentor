//! Records: one row of a site table, in a form every storage adapter understands (record 0002,
//! decisions 4, 7 and 10).
//!
//! The core owns the description of every fixed table it reads and writes: its [`Kind`], and for
//! each kind the [columns](Kind::columns) and their [types](ColumnType). Laravel migrations create
//! the tables (decision 9); this description is how the core and every adapter agree on them,
//! and the storage conformance suite checks the two match on every database.
//!
//! Every record has an id, a version for optimistic concurrency, creation and update times, and
//! per-field sync clocks. Those are fields of [`Record`]. Everything else is a [`Scalar`] in
//! [`Record::values`], named by column.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use serde_json::{Map, Value as Json};

use crate::{Error, Hlc, Id, LanguageTag, Result, Timestamp};

/// The column that holds a record's typed field values (decision 7).
pub const FIELDS: &str = "fields";

/// The kinds of record this piece stores. Each is one table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Kind {
    /// A site option, such as the site's title.
    Option,
    /// A user of this site.
    User,
    /// One way a user signs in, such as a Google account.
    UserIdentity,
    /// A role, such as `editor`.
    Role,
    /// One capability a role grants.
    RoleCapability,
    /// One role a user holds.
    UserRole,
    /// A registered post type.
    PostType,
    /// A post of any post type.
    Post,
    /// The working copy of a post, which has the post's id (record 0005, decision 9).
    Draft,
    /// What people have kept of the changes AI tools made to a post, which has the post's id (record 0006,
    /// decision 17).
    Kept,
    /// A language of the site (record 0004).
    Language,
    /// The text of something that isn't an entry of its own, in one language.
    TextTranslation,
    /// Where one translated part came from.
    Translation,
    /// A way to sort entries, such as categories or tags.
    Taxonomy,
    /// One category, tag or other term of a taxonomy.
    Term,
    /// One term that an entry has.
    TermRelationship,
    /// Fields that entries can have, as someone defined them.
    FieldGroup,
    /// One entry that a relation field of another points at.
    Relation,
    /// A picture in the library (record 0009, decision 24).
    Media,
    /// The file that a picture had before it was replaced.
    MediaFile,
    /// A tree of links (record 0013).
    Menu,
    /// Which menu a place on the public pages shows.
    MenuLocation,
    /// A set of icons that people brought (record 0014).
    IconSet,
    /// One icon of such a set.
    Icon,
}

impl Kind {
    /// Every kind, in a stable order.
    pub const ALL: [Self; 24] = [
        Self::Option,
        Self::User,
        Self::UserIdentity,
        Self::Role,
        Self::RoleCapability,
        Self::UserRole,
        Self::PostType,
        Self::Post,
        Self::Draft,
        Self::Kept,
        Self::Language,
        Self::TextTranslation,
        Self::Translation,
        Self::Taxonomy,
        Self::Term,
        Self::TermRelationship,
        Self::FieldGroup,
        Self::Relation,
        Self::Media,
        Self::MediaFile,
        Self::Menu,
        Self::MenuLocation,
        Self::IconSet,
        Self::Icon,
    ];

    /// The name stored in the change log and revisions, such as `post_type`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Option => "option",
            Self::User => "user",
            Self::UserIdentity => "user_identity",
            Self::Role => "role",
            Self::RoleCapability => "role_capability",
            Self::UserRole => "user_role",
            Self::PostType => "post_type",
            Self::Post => "post",
            Self::Draft => "draft",
            Self::Kept => "kept",
            Self::Language => "language",
            Self::TextTranslation => "text_translation",
            Self::Translation => "translation",
            Self::Taxonomy => "taxonomy",
            Self::Term => "term",
            Self::TermRelationship => "term_relationship",
            Self::FieldGroup => "field_group",
            Self::Relation => "relation",
            Self::Media => "media",
            Self::MediaFile => "media_file",
            Self::Menu => "menu",
            Self::MenuLocation => "menu_location",
            Self::IconSet => "icon_set",
            Self::Icon => "icon",
        }
    }

    /// The table that holds this kind.
    #[must_use]
    pub const fn table(self) -> &'static str {
        match self {
            Self::Option => "options",
            Self::User => "users",
            Self::UserIdentity => "user_identities",
            Self::Role => "roles",
            Self::RoleCapability => "role_capabilities",
            Self::UserRole => "user_roles",
            Self::PostType => "post_types",
            Self::Post => "posts",
            Self::Draft => "drafts",
            Self::Kept => "kept_changes",
            Self::Language => "languages",
            Self::TextTranslation => "text_translations",
            Self::Translation => "translations",
            Self::Taxonomy => "taxonomies",
            Self::Term => "terms",
            Self::TermRelationship => "term_relationships",
            Self::FieldGroup => "field_groups",
            Self::Relation => "relations",
            Self::Media => "media",
            Self::MediaFile => "media_files",
            Self::Menu => "menus",
            Self::MenuLocation => "menu_locations",
            Self::IconSet => "icon_sets",
            Self::Icon => "icons",
        }
    }

    /// The columns besides the ones every record has (see [`COMMON_COLUMNS`]).
    #[must_use]
    pub const fn columns(self) -> &'static [Column] {
        match self {
            Self::Option => OPTION_COLUMNS,
            Self::User => USER_COLUMNS,
            Self::UserIdentity => USER_IDENTITY_COLUMNS,
            Self::Role => ROLE_COLUMNS,
            Self::RoleCapability => ROLE_CAPABILITY_COLUMNS,
            Self::UserRole => USER_ROLE_COLUMNS,
            Self::PostType => POST_TYPE_COLUMNS,
            Self::Post => POST_COLUMNS,
            Self::Draft => DRAFT_COLUMNS,
            Self::Kept => KEPT_COLUMNS,
            Self::Language => LANGUAGE_COLUMNS,
            Self::TextTranslation => TEXT_TRANSLATION_COLUMNS,
            Self::Translation => TRANSLATION_COLUMNS,
            Self::Taxonomy => TAXONOMY_COLUMNS,
            Self::Term => TERM_COLUMNS,
            Self::TermRelationship => TERM_RELATIONSHIP_COLUMNS,
            Self::FieldGroup => FIELD_GROUP_COLUMNS,
            Self::Relation => RELATION_COLUMNS,
            Self::Media => MEDIA_COLUMNS,
            Self::MediaFile => MEDIA_FILE_COLUMNS,
            Self::Menu => MENU_COLUMNS,
            Self::MenuLocation => MENU_LOCATION_COLUMNS,
            Self::IconSet => ICON_SET_COLUMNS,
            Self::Icon => ICON_COLUMNS,
        }
    }

    /// The columns within which a slug is unique, for kinds that have one (record 0004, decision 6).
    /// An empty slug is no slug, so any number of rows may have it.
    #[must_use]
    pub const fn slug_scope(self) -> Option<&'static [&'static str]> {
        match self {
            Self::Post => Some(&["type", "parent_id", "language"]),
            Self::Term => Some(&["taxonomy", "parent_id", "language"]),
            _ => None,
        }
    }

    /// The column named `name`, whether common or this kind's own.
    #[must_use]
    pub fn column(self, name: &str) -> Option<&'static Column> {
        COMMON_COLUMNS
            .iter()
            .chain(self.columns())
            .find(|column| column.name == name)
    }

    /// Whether entries of this kind can have terms. Users and media will too.
    #[must_use]
    pub const fn has_terms(self) -> bool {
        matches!(self, Self::Post)
    }

    /// Whether this kind has a typed field document.
    #[must_use]
    pub fn has_fields(self) -> bool {
        self.columns().iter().any(|column| column.name == FIELDS)
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Kind {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str() == text)
            .ok_or_else(|| Error::Invalid(format!("`{text}` is not a record kind")))
    }
}

/// The type of a column, as the core sees it. Each adapter maps it to its database's type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColumnType {
    /// An [`Id`].
    Id,
    /// Text.
    Text,
    /// A 64-bit integer.
    Int,
    /// A boolean.
    Bool,
    /// A point in time, in milliseconds.
    Timestamp,
    /// A JSON document.
    Json,
    /// A [language tag](crate::LanguageTag), held as text in its one spelling.
    Language,
}

/// A column of a site table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Column {
    /// The column's name.
    pub name: &'static str,
    /// The column's type.
    pub ty: ColumnType,
    /// Whether the column may be NULL.
    pub nullable: bool,
    /// The most characters a text column holds. The core checks it, because the databases differ:
    /// SQLite ignores lengths, and the others fail the write.
    pub max_chars: Option<usize>,
}

impl Column {
    /// A column that is never NULL.
    #[must_use]
    pub const fn new(name: &'static str, ty: ColumnType) -> Self {
        Self {
            name,
            ty,
            nullable: false,
            max_chars: None,
        }
    }

    /// A column that may be NULL.
    #[must_use]
    pub const fn nullable(name: &'static str, ty: ColumnType) -> Self {
        Self {
            name,
            ty,
            nullable: true,
            max_chars: None,
        }
    }

    /// A text column of at most `max_chars` characters that is never NULL.
    #[must_use]
    pub const fn text(name: &'static str, max_chars: usize) -> Self {
        Self {
            name,
            ty: ColumnType::Text,
            nullable: false,
            max_chars: Some(max_chars),
        }
    }
}

use ColumnType::{Bool, Id as IdColumn, Int, Json as JsonColumn, Language, Timestamp as At};

const OPTION_COLUMNS: &[Column] = &[
    Column::text("name", 191),
    Column::new("value", JsonColumn),
    Column::new("autoload", Bool),
    Column::new("secret", Bool),
    Column::text("source", 64),
];

const USER_COLUMNS: &[Column] = &[
    Column::text("login", 60),
    Column::text("email", 191),
    Column::text("display_name", 255),
    Column::text("status", 20),
    Column::new(FIELDS, JsonColumn),
];

const USER_IDENTITY_COLUMNS: &[Column] = &[
    Column::new("user_id", IdColumn),
    Column::text("provider", 32),
    Column::text("subject", 191),
];

const ROLE_COLUMNS: &[Column] = &[Column::text("name", 64), Column::text("label", 255)];

const ROLE_CAPABILITY_COLUMNS: &[Column] = &[Column::new("role_id", IdColumn), Column::text("capability", 191)];

const USER_ROLE_COLUMNS: &[Column] = &[Column::new("user_id", IdColumn), Column::new("role_id", IdColumn)];

const POST_TYPE_COLUMNS: &[Column] = &[
    Column::text("name", 20),
    Column::new("labels", JsonColumn),
    Column::new("settings", JsonColumn),
    Column::text("source", 64),
    Column::new("schema_version", Int),
];

const POST_COLUMNS: &[Column] = &[
    Column::text("type", 20),
    Column::text("status", 20),
    Column::text("title", 16000),
    Column::text("slug", 200),
    Column::nullable("parent_id", IdColumn),
    Column::nullable("author_id", IdColumn),
    Column::new("menu_order", Int),
    Column::nullable("published_at", At),
    Column::new(FIELDS, JsonColumn),
    Column::new("language", Language),
    Column::new("translation_group", IdColumn),
];

const DRAFT_COLUMNS: &[Column] = &[
    Column::new("base_version", Int),
    Column::text("title", 16000),
    Column::text("slug", 200),
    Column::nullable("parent_id", IdColumn),
    Column::new(FIELDS, JsonColumn),
];

const KEPT_COLUMNS: &[Column] = &[Column::text("everything_until", 64), Column::new("places", JsonColumn)];

const LANGUAGE_COLUMNS: &[Column] = &[
    Column::new("tag", Language),
    Column::text("name", 64),
    Column::text("path", 35),
    Column::text("tone", 2000),
    Column::nullable("fallback", Language),
    Column::new("position", Int),
    Column::new("visible", Bool),
];

const TEXT_TRANSLATION_COLUMNS: &[Column] = &[
    Column::text("entity_kind", 32),
    Column::new("entity_id", IdColumn),
    Column::text("field", 191),
    Column::new("language", Language),
    Column::text("text", 16000),
];

const TRANSLATION_COLUMNS: &[Column] = &[
    Column::text("entity_kind", 32),
    Column::new("entity_id", IdColumn),
    Column::text("part", 191),
    Column::new("original_id", IdColumn),
    Column::new("original_version", Int),
    Column::text("written_by", 16),
    Column::nullable("approved_by", IdColumn),
];

const TAXONOMY_COLUMNS: &[Column] = &[
    Column::text("name", 32),
    Column::new("labels", JsonColumn),
    Column::new("hierarchical", Bool),
    Column::new("applies_to", JsonColumn),
    Column::new("settings", JsonColumn),
    Column::text("source", 64),
];

const TERM_COLUMNS: &[Column] = &[
    Column::text("taxonomy", 32),
    Column::text("name", 255),
    Column::text("slug", 200),
    Column::nullable("parent_id", IdColumn),
    Column::text("description", 16000),
    Column::new("position", Int),
    Column::new(FIELDS, JsonColumn),
    Column::new("language", Language),
    Column::new("translation_group", IdColumn),
];

const TERM_RELATIONSHIP_COLUMNS: &[Column] = &[
    Column::new("term_id", IdColumn),
    Column::text("object_kind", 32),
    Column::new("object_id", IdColumn),
    Column::new("position", Int),
];

const FIELD_GROUP_COLUMNS: &[Column] = &[
    Column::text("name", 64),
    Column::text("title", 255),
    Column::new("locations", JsonColumn),
    // Not `fields`, which is what holds an entry's values.
    Column::new("definitions", JsonColumn),
    Column::text("source", 64),
    Column::new("schema_version", Int),
    Column {
        nullable: true,
        ..Column::text("sync_hash", 64)
    },
];

const RELATION_COLUMNS: &[Column] = &[
    Column::text("from_kind", 32),
    Column::new("from_id", IdColumn),
    Column::text("field", 600),
    Column::text("to_kind", 32),
    Column::new("to_id", IdColumn),
    Column::new("position", Int),
];

const MEDIA_COLUMNS: &[Column] = &[
    Column::text("name", 255),
    Column::text("description", 2000),
    Column::new("decorative", Bool),
    Column::text("caption", 2000),
    Column::nullable("uploader_id", IdColumn),
    Column::nullable("trashed_at", At),
    Column::text("file_key", 43),
    Column::text("mime_type", 64),
    Column::new("bytes", Int),
    Column::new("stored_bytes", Int),
    Column::new("width", Int),
    Column::new("height", Int),
    Column::text("hash", 64),
    Column::new("copies", JsonColumn),
    Column::new("hidden", JsonColumn),
    Column::new(FIELDS, JsonColumn),
];

const MENU_COLUMNS: &[Column] = &[
    Column::text("name", 255),
    Column::new("items", JsonColumn),
    Column::new("live", JsonColumn),
    Column::nullable("published_at", At),
    Column::nullable("trashed_at", At),
];

const MENU_LOCATION_COLUMNS: &[Column] = &[
    Column::text("location", 64),
    Column::text("language", 35),
    Column::text("shows", 16),
    Column::nullable("menu_id", IdColumn),
];

const ICON_SET_COLUMNS: &[Column] = &[Column::text("name", 100), Column::new("icons", Int)];

const ICON_COLUMNS: &[Column] = &[
    Column::new("set_id", IdColumn),
    Column::text("name", 100),
    Column::new("drawing", JsonColumn),
];

const MEDIA_FILE_COLUMNS: &[Column] = &[
    Column::new("media_id", IdColumn),
    Column::text("file_key", 43),
    Column::text("mime_type", 64),
    Column::new("bytes", Int),
    Column::new("stored_bytes", Int),
    Column::new("width", Int),
    Column::new("height", Int),
    Column::text("hash", 64),
    Column::new("copies", JsonColumn),
    Column::new("hidden", JsonColumn),
];

/// The language of posts from before languages existed. The migration that added the column gave it to
/// them, on every copy of the site.
const FIRST_LANGUAGE: &str = "en";

/// The columns every record table has, held in [`Record`]'s own fields.
pub const COMMON_COLUMNS: [Column; 5] = [
    Column::new("id", ColumnType::Id),
    Column::new("version", ColumnType::Int),
    Column::new("clocks", ColumnType::Json),
    Column::new("created_at", ColumnType::Timestamp),
    Column::new("updated_at", ColumnType::Timestamp),
];

/// One value of a column.
#[derive(Debug, Clone, PartialEq)]
pub enum Scalar {
    /// SQL NULL.
    Null,
    /// A boolean.
    Bool(bool),
    /// A 64-bit integer.
    Int(i64),
    /// Text.
    Text(String),
    /// An id.
    Id(Id),
    /// A point in time.
    Timestamp(Timestamp),
    /// A JSON document.
    Json(Json),
}

impl Scalar {
    /// Whether this value may be stored in a column of type `ty`.
    #[must_use]
    pub const fn fits(&self, column: &Column) -> bool {
        matches!(
            (self, column.ty),
            (Self::Bool(_), ColumnType::Bool)
                | (Self::Int(_), ColumnType::Int)
                | (Self::Text(_), ColumnType::Text | ColumnType::Language)
                | (Self::Id(_), ColumnType::Id)
                | (Self::Timestamp(_), ColumnType::Timestamp)
                | (Self::Json(_), ColumnType::Json)
        ) || (matches!(self, Self::Null) && column.nullable)
    }

    /// Whether the value holds U+0000 anywhere, which PostgreSQL can store in neither text nor
    /// JSON.
    fn contains_nul(&self) -> bool {
        fn json(value: &Json) -> bool {
            match value {
                Json::String(text) => text.contains('\0'),
                Json::Array(items) => items.iter().any(json),
                Json::Object(map) => map.iter().any(|(key, value)| key.contains('\0') || json(value)),
                Json::Null | Json::Bool(_) | Json::Number(_) => false,
            }
        }
        match self {
            Self::Text(text) => text.contains('\0'),
            Self::Json(value) => json(value),
            _ => false,
        }
    }

    /// The JSON form used in revision snapshots. Ids are text and times are milliseconds.
    #[must_use]
    pub fn to_json(&self) -> Json {
        match self {
            Self::Null => Json::Null,
            Self::Bool(value) => Json::Bool(*value),
            Self::Int(value) => Json::from(*value),
            Self::Text(value) => Json::String(value.clone()),
            Self::Id(value) => Json::String(value.to_string()),
            Self::Timestamp(value) => Json::from(value.unix_millis()),
            Self::Json(value) => value.clone(),
        }
    }

    /// Read the [JSON form](Self::to_json) of a value of `column`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when `json` doesn't hold a value of the column's type.
    pub fn from_json(column: &Column, json: &Json) -> Result<Self> {
        let invalid = || Error::Invalid(format!("`{json}` is not a value of the column `{}`", column.name));
        if json.is_null() && column.ty != ColumnType::Json {
            return if column.nullable {
                Ok(Self::Null)
            } else {
                Err(invalid())
            };
        }
        Ok(match column.ty {
            ColumnType::Bool => Self::Bool(json.as_bool().ok_or_else(invalid)?),
            ColumnType::Int => Self::Int(json.as_i64().ok_or_else(invalid)?),
            ColumnType::Text | ColumnType::Language => Self::Text(json.as_str().ok_or_else(invalid)?.to_owned()),
            ColumnType::Id => Self::Id(json.as_str().ok_or_else(invalid)?.parse()?),
            ColumnType::Timestamp => Self::Timestamp(Timestamp::from_unix_millis(json.as_i64().ok_or_else(invalid)?)),
            ColumnType::Json => Self::Json(json.clone()),
        })
    }
}

/// One row of a site table.
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    /// Which table the row belongs to.
    pub kind: Kind,
    /// The row's id.
    pub id: Id,
    /// Starts at 1 and goes up by one with every update. A write names the version it read, and
    /// fails with [`Error::Conflict`] if the row has moved on (decision 10).
    pub version: u64,
    /// When the row was created.
    pub created_at: Timestamp,
    /// When the row last changed.
    pub updated_at: Timestamp,
    /// The sync clock of each column, and of each field as `fields.<name>` (decision 15).
    pub clocks: BTreeMap<String, Hlc>,
    /// The kind's own columns, by name.
    pub values: BTreeMap<String, Scalar>,
}

impl Record {
    /// A record of `kind` with no values yet. Its version and times are set when a
    /// [`ChangeSet`](crate::ChangeSet) inserts it.
    #[must_use]
    pub const fn new(kind: Kind, id: Id) -> Self {
        Self {
            kind,
            id,
            version: 0,
            created_at: Timestamp::from_unix_millis(0),
            updated_at: Timestamp::from_unix_millis(0),
            clocks: BTreeMap::new(),
            values: BTreeMap::new(),
        }
    }

    /// Set the column `name`, returning the record for chaining.
    #[must_use]
    pub fn with(mut self, name: &str, value: Scalar) -> Self {
        self.set(name, value);
        self
    }

    /// Set the column `name`.
    pub fn set(&mut self, name: &str, value: Scalar) {
        self.values.insert(name.to_owned(), value);
    }

    /// The value of the column `name`, if set.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Scalar> {
        self.values.get(name)
    }

    /// The field document, for kinds that have one.
    #[must_use]
    pub fn fields(&self) -> Option<&Map<String, Json>> {
        match self.values.get(FIELDS) {
            Some(Scalar::Json(Json::Object(fields))) => Some(fields),
            _ => None,
        }
    }

    /// The value at `path`: a column, then perhaps keys into its JSON document, such as `title`,
    /// `fields.price` or `labels.plural`. In a list of things that have a `name`, the name is the key, as
    /// in `definitions.price.label`. `None` when there is nothing there.
    #[must_use]
    pub fn at(&self, path: &str) -> Option<Json> {
        let mut keys = path.split('.');
        let mut value = self.values.get(keys.next()?)?.to_json();
        for key in keys {
            let inside = match &mut value {
                Json::Array(list) => list.iter_mut().find(|item| item["name"] == key)?,
                other => other.get_mut(key)?,
            };
            value = inside.take();
        }
        Some(value)
    }

    /// Check that the record has exactly its kind's columns, each with a value of the column's
    /// type, and that its field document is an object keyed by valid field names.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] describing the first problem found.
    pub fn validate(&self) -> Result<()> {
        let kind = self.kind;
        for column in kind.columns() {
            let value = self
                .values
                .get(column.name)
                .ok_or_else(|| Error::Invalid(format!("a {kind} needs a value for `{}`", column.name)))?;
            if !value.fits(column) {
                return Err(Error::Invalid(format!(
                    "`{}` of a {kind} can't hold {value:?}",
                    column.name
                )));
            }
            if let (Scalar::Text(text), Some(max)) = (value, column.max_chars)
                && text.chars().count() > max
            {
                return Err(Error::Invalid(format!(
                    "`{}` of a {kind} holds at most {max} characters",
                    column.name
                )));
            }
            if let (Scalar::Text(text), ColumnType::Language) = (value, column.ty)
                && !LanguageTag::is_canonical(text)
            {
                return Err(Error::Invalid(format!(
                    "`{}` of a {kind} must be a language tag, not `{text}`",
                    column.name
                )));
            }
            if value.contains_nul() {
                return Err(Error::Invalid(format!(
                    "`{}` of a {kind} contains a NUL character",
                    column.name
                )));
            }
        }
        if let Some(name) = self
            .values
            .keys()
            .find(|name| !kind.columns().iter().any(|column| column.name == *name))
        {
            return Err(Error::Invalid(format!("a {kind} has no column `{name}`")));
        }
        if let Some(value) = self.values.get(FIELDS) {
            let Scalar::Json(Json::Object(fields)) = value else {
                return Err(Error::Invalid(format!("the fields of a {kind} must be a JSON object")));
            };
            for name in fields.keys() {
                validate_field_name(name)?;
            }
        }
        Ok(())
    }

    /// The names whose value differs between `self` and `other`: column names, and `fields.<name>`
    /// for each field of the document that was added, removed or changed. Sorted.
    #[must_use]
    pub fn changed_names(&self, other: &Self) -> Vec<String> {
        let mut changed = Vec::new();
        for column in self.kind.columns() {
            let (before, after) = (self.values.get(column.name), other.values.get(column.name));
            if column.name == FIELDS {
                let empty = Map::new();
                let before = self.fields().unwrap_or(&empty);
                let after = other.fields().unwrap_or(&empty);
                let names = before.keys().chain(after.keys());
                let mut fields: Vec<String> = names
                    .filter(|name| before.get(*name) != after.get(*name))
                    .map(|name| field_key(name))
                    .collect();
                fields.dedup();
                changed.extend(fields);
            } else if before != after {
                changed.push(column.name.to_owned());
            }
        }
        changed.sort();
        changed.dedup();
        changed
    }

    /// The names a clock is kept for: every column, and `fields.<name>` for each field.
    #[must_use]
    pub fn clock_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .kind
            .columns()
            .iter()
            .filter(|column| column.name != FIELDS)
            .map(|column| column.name.to_owned())
            .collect();
        if let Some(fields) = self.fields() {
            names.extend(fields.keys().map(|name| field_key(name)));
        }
        names.sort();
        names
    }

    /// The clocks as a JSON object, as stored in the `clocks` column.
    #[must_use]
    pub fn clocks_json(&self) -> Json {
        Json::Object(
            self.clocks
                .iter()
                .map(|(name, clock)| (name.clone(), Json::String(clock.to_string())))
                .collect(),
        )
    }

    /// Read clocks stored by [`clocks_json`](Self::clocks_json).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when `json` isn't an object of clock values.
    pub fn clocks_from_json(json: &Json) -> Result<BTreeMap<String, Hlc>> {
        let Json::Object(clocks) = json else {
            return Err(Error::Invalid("clocks must be a JSON object".into()));
        };
        clocks
            .iter()
            .map(|(name, value)| {
                let text = value
                    .as_str()
                    .ok_or_else(|| Error::Invalid(format!("the clock of `{name}` isn't text")))?;
                Ok((name.clone(), text.parse()?))
            })
            .collect()
    }

    /// The whole record as JSON, as kept in a revision (decision 11).
    #[must_use]
    pub fn to_snapshot(&self) -> Json {
        let values: Map<String, Json> = self
            .values
            .iter()
            .map(|(name, value)| (name.clone(), value.to_json()))
            .collect();
        serde_json::json!({
            "kind": self.kind.as_str(),
            "id": self.id.to_string(),
            "version": self.version,
            "created_at": self.created_at.unix_millis(),
            "updated_at": self.updated_at.unix_millis(),
            "clocks": self.clocks_json(),
            "values": values,
        })
    }

    /// Read a record back from its [snapshot](Self::to_snapshot).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when `snapshot` isn't a valid record of a known kind.
    pub fn from_snapshot(snapshot: &Json) -> Result<Self> {
        let invalid = |what: &str| Error::Invalid(format!("a snapshot's {what} is missing or wrong"));
        let text = |name: &str| snapshot.get(name).and_then(Json::as_str).ok_or_else(|| invalid(name));
        let int = |name: &str| snapshot.get(name).and_then(Json::as_i64).ok_or_else(|| invalid(name));

        let kind: Kind = text("kind")?.parse()?;
        let mut record = Self::new(kind, text("id")?.parse()?);
        record.version = u64::try_from(int("version")?).map_err(|_| invalid("version"))?;
        record.created_at = Timestamp::from_unix_millis(int("created_at")?);
        record.updated_at = Timestamp::from_unix_millis(int("updated_at")?);
        record.clocks = Self::clocks_from_json(snapshot.get("clocks").ok_or_else(|| invalid("clocks"))?)?;
        let values = snapshot
            .get("values")
            .and_then(Json::as_object)
            .ok_or_else(|| invalid("values"))?;
        for (name, json) in values {
            let column = kind
                .columns()
                .iter()
                .find(|column| column.name == name)
                .ok_or_else(|| Error::Invalid(format!("a {kind} has no column `{name}`")))?;
            record.set(name, Scalar::from_json(column, json)?);
        }
        if kind == Kind::Post && !values.contains_key("language") && !values.contains_key("translation_group") {
            // From before languages existed. The post itself got the same values from the migration.
            record.set("language", Scalar::Text(FIRST_LANGUAGE.into()));
            record.set("translation_group", Scalar::Id(record.id));
        }
        record.validate()?;
        Ok(record)
    }
}

/// The key of a field in clocks and change lists: `fields.<name>`.
#[must_use]
pub fn field_key(name: &str) -> String {
    format!("{FIELDS}.{name}")
}

/// Check a field name: a lowercase letter, then lowercase letters, digits and underscores, at
/// most 64 characters. Field names appear in JSON paths and generated column names, so nothing
/// else is allowed.
///
/// # Errors
///
/// Returns [`Error::Invalid`] when the name breaks those rules.
pub fn validate_field_name(name: &str) -> Result<()> {
    let mut chars = name.chars();
    let valid = name.len() <= 64
        && chars.next().is_some_and(|first| first.is_ascii_lowercase())
        && chars.all(|char| char.is_ascii_lowercase() || char.is_ascii_digit() || char == '_');
    if valid {
        Ok(())
    } else {
        Err(Error::Invalid(format!("`{name}` is not a valid field name")))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Kind, Record, Scalar, validate_field_name};
    use crate::{Hlc, Id, NodeId, Timestamp};

    const ID: Id = Id::from_bytes([7; 16]);

    fn post() -> Record {
        Record::new(Kind::Post, Id::v7(Timestamp::from_unix_millis(5), [1; 10]).unwrap())
            .with("type", Scalar::Text("post".into()))
            .with("status", Scalar::Text("draft".into()))
            .with("title", Scalar::Text("Hello".into()))
            .with("slug", Scalar::Text("hello".into()))
            .with("parent_id", Scalar::Null)
            .with("author_id", Scalar::Null)
            .with("menu_order", Scalar::Int(0))
            .with("published_at", Scalar::Null)
            .with("fields", Scalar::Json(json!({ "content": "Hi", "price": 129 })))
            .with("language", Scalar::Text("nb".into()))
            .with("translation_group", Scalar::Id(ID))
    }

    #[test]
    fn a_complete_record_validates() {
        post().validate().unwrap();
    }

    #[test]
    fn missing_unknown_and_mistyped_columns_are_refused() {
        let mut missing = post();
        missing.values.remove("slug");
        assert!(missing.validate().is_err());

        assert!(post().with("color", Scalar::Text("red".into())).validate().is_err());
        assert!(post().with("menu_order", Scalar::Text("1".into())).validate().is_err());
        assert!(
            post().with("title", Scalar::Null).validate().is_err(),
            "title isn't nullable"
        );
        assert!(post().with("fields", Scalar::Json(json!([1]))).validate().is_err());
        assert!(
            post()
                .with("fields", Scalar::Json(json!({ "Bad Name": 1 })))
                .validate()
                .is_err()
        );
    }

    #[test]
    fn overlong_text_and_nul_characters_are_refused() {
        assert!(post().with("slug", Scalar::Text("é".repeat(200))).validate().is_ok());
        assert!(post().with("slug", Scalar::Text("é".repeat(201))).validate().is_err());
        assert!(post().with("title", Scalar::Text("a\0b".into())).validate().is_err());
        let nested = json!({ "content": [{ "text": "a\0b" }] });
        assert!(post().with("fields", Scalar::Json(nested)).validate().is_err());
    }

    #[test]
    fn changed_names_list_columns_and_individual_fields() {
        let before = post();
        let after = post().with("title", Scalar::Text("Hello again".into())).with(
            "fields",
            Scalar::Json(json!({ "content": "Hi", "price": 99, "color": "red" })),
        );

        assert_eq!(before.changed_names(&after), ["fields.color", "fields.price", "title"]);
        assert!(before.changed_names(&post()).is_empty());
    }

    #[test]
    fn a_snapshot_round_trips() {
        let mut record = post();
        record.version = 3;
        record.created_at = Timestamp::from_unix_millis(10);
        record.updated_at = Timestamp::from_unix_millis(20);
        let clock = Hlc::new(Timestamp::from_unix_millis(20), 1, NodeId(7)).unwrap();
        record.clocks.insert("title".into(), clock);
        record.set("parent_id", Scalar::Id(record.id));
        record.set("published_at", Scalar::Timestamp(Timestamp::from_unix_millis(15)));

        assert_eq!(Record::from_snapshot(&record.to_snapshot()).unwrap(), record);
    }

    #[test]
    fn a_language_has_one_spelling() {
        for bad in ["NB", "norsk", "", "nb_NO"] {
            let post = post().with("language", Scalar::Text(bad.into()));
            assert!(post.validate().is_err(), "{bad:?}");
        }
    }

    /// The history from before languages can still be read and restored, on every copy alike.
    #[test]
    fn a_post_from_before_languages_gets_the_first_one_and_a_group_of_its_own() {
        let mut old = post().to_snapshot();
        let values = old["values"].as_object_mut().unwrap();
        values.remove("language");
        values.remove("translation_group");

        let read = Record::from_snapshot(&old).unwrap();
        assert_eq!(read.get("language"), Some(&Scalar::Text("en".into())));
        assert_eq!(read.get("translation_group"), Some(&Scalar::Id(read.id)));

        old["values"]["language"] = json!("nb");
        assert!(
            Record::from_snapshot(&old).is_err(),
            "only one of them is damage, not age"
        );
    }

    #[test]
    fn a_path_leads_into_documents() {
        let post = post().with(
            "fields",
            Scalar::Json(json!({ "seo": { "title": "Hi" }, "empty": null })),
        );
        assert_eq!(post.at("title"), Some(json!("Hello")));
        assert_eq!(post.at("fields.seo.title"), Some(json!("Hi")));
        assert_eq!(post.at("fields.empty"), Some(json!(null)));
        let group = Record::new(Kind::FieldGroup, ID).with(
            "definitions",
            Scalar::Json(json!([1, { "name": "price", "label": "Price" }])),
        );
        assert_eq!(group.at("definitions.price.label"), Some(json!("Price")));
        assert_eq!(group.at("definitions.color.label"), None);
        for nothing in ["", "color", "fields.color", "title.length", "fields.seo.title.x"] {
            assert_eq!(post.at(nothing), None, "{nothing:?}");
        }
    }

    #[test]
    fn field_names_are_restricted() {
        for good in ["content", "cook_minutes", "a1"] {
            validate_field_name(good).unwrap();
        }
        for bad in ["", "Content", "1a", "a-b", "a.b", "a'b", &"a".repeat(65)] {
            assert!(validate_field_name(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn kinds_round_trip_through_their_names() {
        for kind in Kind::ALL {
            assert_eq!(kind.as_str().parse::<Kind>().unwrap(), kind);
        }
        assert!("posts".parse::<Kind>().is_err());
    }

    #[test]
    fn a_damaged_snapshot_is_refused() {
        let good = post().to_snapshot();
        Record::from_snapshot(&good).unwrap();

        for (path, value) in [
            ("/kind", json!("spaceship")),
            ("/kind", json!(1)),
            ("/id", json!("not an id")),
            ("/version", json!(-1)),
            ("/version", json!("1")),
            ("/created_at", json!(null)),
            ("/clocks", json!([])),
            ("/clocks", json!({ "title": 5 })),
            ("/clocks", json!({ "title": "not a clock" })),
            ("/values", json!([])),
            ("/values/title", json!(null)),
            ("/values/title", json!(5)),
            ("/values/menu_order", json!(1.5)),
            ("/values/parent_id", json!("not an id")),
            ("/values/published_at", json!("today")),
            ("/values/fields", json!({ "Bad Name": 1 })),
        ] {
            let mut bad = good.clone();
            *bad.pointer_mut(path).unwrap() = value.clone();
            assert!(Record::from_snapshot(&bad).is_err(), "{path} = {value}");
        }
        for missing in ["kind", "id", "version", "updated_at", "clocks", "values"] {
            let mut bad = good.clone();
            bad.as_object_mut().unwrap().remove(missing);
            assert!(Record::from_snapshot(&bad).is_err(), "without {missing}");
        }
        let mut unknown = good;
        unknown["values"]["color"] = json!("red");
        assert!(Record::from_snapshot(&unknown).is_err());
    }
}
