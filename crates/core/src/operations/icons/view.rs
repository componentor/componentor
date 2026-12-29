//! The sets, and what is in them.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value as Json, json};

use super::Icons;
use crate::access::{Action, Caller};
use crate::content::icon_set::icons_with_ids;
use crate::content::{IconSet, OwnIcon, all, all_with_ids};
use crate::operations::Host;
use crate::ports::Storage;
use crate::query::MAX_LIMIT;
use crate::record::{Kind, Record, Scalar};
use crate::{Error, Id, Query, Result};

/// A set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetView {
    /// The set.
    pub set: IconSet,
    /// What the caller may do with it. Of [`Action::ICONS`].
    pub allowed: Vec<Action>,
}

impl SetView {
    /// It as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({
            "id": self.set.id.to_string(),
            "name": self.set.name,
            "count": self.set.count,
            "allowed": self.allowed.iter().map(|action| action.as_str()).collect::<Json>(),
        })
    }
}

/// The icons of one set that were looked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundIcons {
    /// The set.
    pub set: SetView,
    /// The first of them, by name.
    pub icons: Vec<OwnIcon>,
    /// How many there are in all.
    pub count: usize,
}

/// What a set or an icon is called, where it's only mentioned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconCalled {
    /// Its name.
    pub name: String,
    /// The set, if it still exists. For an icon, the one that it's in.
    pub set: Option<Id>,
}

/// Whether each word of `find` begins a word of `name`.
fn is_about(name: &str, find: &str) -> bool {
    let name = name.to_lowercase();
    find.split_whitespace()
        .all(|part| name.split_whitespace().any(|word| word.starts_with(part)))
}

impl<S: Storage, H: Host> Icons<'_, S, H> {
    /// Every set of the site, by name.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see icons.
    pub async fn list(&self, caller: &Caller) -> Result<Vec<SetView>> {
        let access = self.access(caller).await?;
        access.check_icon(Action::UseIcon, None)?;
        let allowed = access.allowed_with_icons();
        let view = |record: &Record| {
            Ok(SetView {
                set: IconSet::from_record(record)?,
                allowed: allowed.clone(),
            })
        };
        let records = all(self.storage, Query::new(Kind::IconSet)).await?;
        let mut sets = records.iter().map(view).collect::<Result<Vec<_>>>()?;
        sets.sort_by_cached_key(|view| (view.set.name.to_lowercase(), view.set.id));
        Ok(sets)
    }

    /// The icons of a set with these words in their names, or all of them. At most `most`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see icons, and [`Error::NotFound`] when there's no such set.
    pub async fn find(&self, caller: &Caller, set: Id, find: &str, most: usize) -> Result<FoundIcons> {
        let mut sets = self.list(caller).await?.into_iter();
        let set = sets.find(|view| view.set.id == set).ok_or(Error::NotFound)?;
        self.find_in(set, find, most).await
    }

    /// The same in every set. Those where nothing was found aren't there.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see icons.
    pub async fn find_all(&self, caller: &Caller, find: &str, most: usize) -> Result<Vec<FoundIcons>> {
        let mut found = Vec::new();
        for set in self.list(caller).await? {
            found.push(self.find_in(set, find, most).await?);
        }
        found.retain(|found| found.count > 0);
        Ok(found)
    }

    /// The names are read first, so that only the drawings that are shown are.
    async fn find_in(&self, set: SetView, find: &str, most: usize) -> Result<FoundIcons> {
        let find = find.to_lowercase();
        let mut names: Vec<(String, Id)> = self.names(set.set.id).await?;
        names.retain(|(name, _)| is_about(name, &find));
        names.sort_by_cached_key(|(name, id)| (name.to_lowercase(), *id));
        let count = names.len();
        names.truncate(most);
        let mut there = icons_with_ids(self.storage, names.iter().map(|(_, id)| *id)).await?;
        Ok(FoundIcons {
            set,
            icons: names.iter().filter_map(|(_, id)| there.remove(id)).collect(),
            count,
        })
    }

    /// The icons with these ids. Those that are gone are left out.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see icons.
    pub async fn with_ids(&self, caller: &Caller, ids: impl IntoIterator<Item = Id>) -> Result<BTreeMap<Id, OwnIcon>> {
        self.access(caller).await?.check_icon(Action::UseIcon, None)?;
        icons_with_ids(self.storage, ids).await
    }

    /// The name and the id of every icon in a set.
    pub(super) async fn names(&self, set: Id) -> Result<Vec<(String, Id)>> {
        let query = Query::new(Kind::Icon)
            .column_eq("set_id", Scalar::Id(set))
            .limit(MAX_LIMIT);
        let rows = self.storage.rows(&query, &["name"]).await?;
        Ok(rows
            .iter()
            .map(|row| (row.text("name").unwrap_or_default().to_owned(), row.id))
            .collect())
    }

    /// What sets and icons are called, also those that were deleted. The ids are of either.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see icons.
    pub async fn called(&self, caller: &Caller, ids: impl IntoIterator<Item = Id>) -> Result<BTreeMap<Id, IconCalled>> {
        let ids: BTreeSet<Id> = ids.into_iter().collect();
        let mut called = BTreeMap::new();
        if ids.is_empty() {
            return Ok(called);
        }
        self.access(caller).await?.check_icon(Action::UseIcon, None)?;
        for kind in [Kind::IconSet, Kind::Icon] {
            for record in all_with_ids(self.storage, kind, ids.iter().copied()).await? {
                called.insert(record.id, name_of(&record, true)?);
            }
            for id in &ids {
                if called.contains_key(id) {
                    continue;
                }
                let Some(last) = self.storage.history(kind, *id).await?.pop() else {
                    continue;
                };
                if let Some(revision) = self.storage.revision(kind, *id, last.number).await? {
                    called.insert(*id, name_of(&Record::from_snapshot(&revision.snapshot)?, false)?);
                }
            }
        }
        Ok(called)
    }
}

fn name_of(record: &Record, is_there: bool) -> Result<IconCalled> {
    let (name, set) = if record.kind == Kind::IconSet {
        (IconSet::from_record(record)?.name, record.id)
    } else {
        let icon = OwnIcon::from_record(record)?;
        (icon.name, icon.set)
    };
    Ok(IconCalled {
        name,
        set: is_there.then_some(set),
    })
}

#[cfg(test)]
mod tests {
    use super::is_about;

    #[test]
    fn an_icon_is_found_by_the_words_of_its_name() {
        for (find, is_found) in [
            ("", true),
            ("arr", true),
            ("left arrow", true),
            ("rrow", false),
            ("arrow up", false),
        ] {
            assert_eq!(is_about("Arrow left", find), is_found, "{find}");
        }
    }
}
