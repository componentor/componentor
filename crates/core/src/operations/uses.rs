//! What uses something that belongs to the whole site: a picture, or an icon of the site's own.

use std::collections::BTreeSet;

use super::{Content, Host};
use crate::access::{Access, Action};
use crate::content::PostStatus;
use crate::ports::Storage;
use crate::query::{Filter, MAX_LIMIT, Query, Target};
use crate::record::{Kind, Scalar};
use crate::{Id, Result};

/// How many of the entries are named.
const MOST_NAMED: usize = 20;

/// An entry that uses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryUse {
    /// The entry.
    pub entry: Id,
    /// Its type, such as `page`.
    pub post_type: String,
    /// Its title. The newest there is.
    pub title: String,
    /// Where it stands.
    pub status: PostStatus,
    /// Whether it has changes that aren't published. Always `false` when the caller may not see that.
    pub is_changed: bool,
}

/// What uses it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Uses {
    /// The first entries that the caller may read.
    pub entries: Vec<EntryUse>,
    /// The menus, by id and name, when the caller may see menus.
    pub menus: Vec<(Id, String)>,
    /// What in the design of the site: tokens such as `font.heading`, named styles as `styles.quiet`, and `css` for the CSS of the
    /// site.
    pub design: Vec<String>,
    /// How many more there are: those after the first, and those that the caller may not read. Above 1,000 it says
    /// 1,000.
    pub others: usize,
}

/// The rows of the index that point at any of these, which are of `kind`.
pub(super) fn points_at(kind: Kind, ids: &[Id]) -> Query {
    let filter = Filter::In {
        target: Target::Column("to_id".into()),
        values: ids.iter().copied().map(Scalar::Id).collect(),
    };
    let query = Query::new(Kind::Relation).column_eq("to_kind", Scalar::Text(kind.as_str().into()));
    query.filter(filter).limit(MAX_LIMIT)
}

impl Uses {
    /// Whether nothing does.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.menus.is_empty() && self.design.is_empty() && self.others == 0
    }

    /// What uses any of `ids`, which are of `kind`, as `access` may see it: the entries, live or only as they are being
    /// worked on, and these `menus`. Each counts once.
    pub(super) async fn of<S: Storage, H: Host>(
        storage: &S,
        host: &H,
        access: &Access,
        (kind, ids): (Kind, &[Id]),
        menus: Vec<(Id, String)>,
    ) -> Result<Self> {
        let rows = storage.rows(&points_at(kind, ids), &["from_kind", "from_id"]).await?;
        // An entry and its working copy have the same id, and count once.
        let users: BTreeSet<Id> = rows.iter().filter_map(|row| row.id_in("from_id")).collect();
        let entries = rows.iter().filter(|row| {
            let kind = row.text("from_kind").unwrap_or_default();
            kind == Kind::Post.as_str() || kind == Kind::Draft.as_str()
        });
        let entries: BTreeSet<Id> = entries.filter_map(|row| row.id_in("from_id")).collect();
        let mut uses = Self::of_entries(storage, host, access, &entries).await?;
        uses.others += users.len() - entries.len();
        if access.check_menu(Action::UseMenu, None).is_ok() {
            uses.menus = menus;
        } else {
            uses.others += menus.len();
        }
        Ok(uses)
    }

    /// These entries, as `access` may see them.
    pub(super) async fn of_entries<S: Storage, H: Host>(
        storage: &S,
        host: &H,
        access: &Access,
        entries: &BTreeSet<Id>,
    ) -> Result<Self> {
        let content = Content::new(storage, host);
        let mut named = Vec::new();
        for entry in entries.iter().copied().take(MOST_NAMED) {
            let known = content.known(access, entry).await?;
            if let Some((known, version)) = known.and_then(|known| known.version.map(|version| (known, version))) {
                named.push(EntryUse {
                    entry,
                    status: known.status,
                    is_changed: version.has_draft(),
                    post_type: known.post_type,
                    title: known.title,
                });
            }
        }
        Ok(Self {
            others: entries.len() - named.len(),
            entries: named,
            ..Self::default()
        })
    }
}
