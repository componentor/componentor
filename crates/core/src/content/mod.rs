//! Content: typed views of records, and the operations that read and write them.
//!
//! Each entity type here converts to and from a [`Record`](crate::Record), so storage stays
//! generic while the rest of the core works with real types.
//!
//! The operations keep the rules that span several rows (record 0004). Each adds its writes to a
//! [`ChangeSetBuilder`](crate::ChangeSetBuilder), together with [guards](crate::Guard) for what it
//! read, and the caller applies the changeset.

pub mod design;
pub mod draft;
mod entry;
pub mod field_group;
pub mod fields;
pub mod front_page;
pub mod icon_set;
pub mod kept;
pub mod language;
pub mod media;
pub mod menu;
pub mod post;
pub mod post_type;
pub mod relation;
pub mod search;
pub mod taxonomy;
pub mod template;
pub mod term;
pub mod text;
pub mod translation;
pub(crate) mod type_draft;
pub mod user;

pub use draft::Draft;
pub use field_group::FieldGroup;
pub use front_page::FrontPage;
pub use icon_set::{IconSet, OwnIcon};
pub use kept::Kept;
pub use language::{Language, MayEdit};
pub use media::{Picture, PictureFile};
pub use menu::{Menu, MenuItem};
pub use post::{Post, PostStatus};
pub use post_type::PostType;
pub use relation::Relation;
pub use search::SearchSettings;
pub use taxonomy::Taxonomy;
pub use term::Term;
pub use text::TextTranslation;
pub use translation::{Author, Source, Translation};

use std::collections::BTreeSet;

use serde_json::Value as Json;

use crate::ports::Storage;
use crate::query::{Filter, MAX_LIMIT, Query, Target};
use crate::record::{Kind, Record, Scalar};
use crate::{Error, Id, LanguageTag, Result, Timestamp};

/// Every record that `query` finds, however many there are.
pub(crate) async fn all<S: Storage>(storage: &S, query: Query) -> Result<Vec<Record>> {
    let mut query = query.limit(MAX_LIMIT);
    let mut records = Vec::new();
    loop {
        let page = storage.query(&query).await?;
        records.extend(page.records);
        let Some(next) = page.next else {
            return Ok(records);
        };
        query = query.after(next);
    }
}

/// The records of `kind` with these ids. The ones that are gone are left out.
///
/// # Errors
///
/// Returns an error when storage fails.
pub async fn all_with_ids<S: Storage>(
    storage: &S,
    kind: Kind,
    ids: impl IntoIterator<Item = Id>,
) -> Result<Vec<Record>> {
    let ids: BTreeSet<Id> = ids.into_iter().collect();
    let ids: Vec<Id> = ids.into_iter().collect();
    let mut found = Vec::new();
    for ids in ids.chunks(500) {
        let query = Query::new(kind).filter(Filter::In {
            target: Target::Column("id".into()),
            values: ids.iter().copied().map(Scalar::Id).collect(),
        });
        found.extend(all(storage, query).await?);
    }
    Ok(found)
}

/// Reads the values of a valid record of one kind.
struct Reader<'a>(&'a Record);

impl<'a> Reader<'a> {
    fn new(record: &'a Record, kind: Kind) -> Result<Self> {
        if record.kind != kind {
            return Err(Error::Invalid(format!("a {} is not a {kind}", record.kind)));
        }
        record.validate()?;
        Ok(Self(record))
    }

    fn wrong(&self, name: &str) -> Error {
        Error::Invalid(format!("the `{name}` of the {} {} is wrong", self.0.kind, self.0.id))
    }

    fn text(&self, name: &str) -> Result<String> {
        match self.0.get(name) {
            Some(Scalar::Text(text)) => Ok(text.clone()),
            _ => Err(self.wrong(name)),
        }
    }

    fn tag(&self, name: &str) -> Result<LanguageTag> {
        self.text(name)?.parse()
    }

    fn id(&self, name: &str) -> Result<Id> {
        self.optional_id(name).ok_or_else(|| self.wrong(name))
    }

    fn optional_id(&self, name: &str) -> Option<Id> {
        match self.0.get(name) {
            Some(Scalar::Id(id)) => Some(*id),
            _ => None,
        }
    }

    fn optional_time(&self, name: &str) -> Option<Timestamp> {
        match self.0.get(name) {
            Some(Scalar::Timestamp(at)) => Some(*at),
            _ => None,
        }
    }

    fn json(&self, name: &str) -> Result<Json> {
        match self.0.get(name) {
            Some(Scalar::Json(json)) => Ok(json.clone()),
            _ => Err(self.wrong(name)),
        }
    }

    fn int(&self, name: &str) -> Result<i64> {
        match self.0.get(name) {
            Some(Scalar::Int(number)) => Ok(*number),
            _ => Err(self.wrong(name)),
        }
    }

    fn bool(&self, name: &str) -> Result<bool> {
        match self.0.get(name) {
            Some(Scalar::Bool(value)) => Ok(*value),
            _ => Err(self.wrong(name)),
        }
    }
}

fn tag(tag: &LanguageTag) -> Scalar {
    Scalar::Text(tag.as_str().to_owned())
}

fn optional_id(id: Option<Id>) -> Scalar {
    id.map_or(Scalar::Null, Scalar::Id)
}

/// Whether `name` can be what code calls something: a lowercase letter, then lowercase letters, digits,
/// hyphens and underscores.
fn is_name(name: &str, max: usize) -> bool {
    let fits = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_');
    name.len() <= max && name.starts_with(|first: char| first.is_ascii_lowercase()) && name.bytes().all(fits)
}
