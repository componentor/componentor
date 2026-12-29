//! Deleting. It can't be taken back, and what shows an icon then has only the words beside it. So it says where first.

use super::Icons;
use crate::access::{Access, Action, Caller};
use crate::content::icon_set::own_icon;
use crate::content::menu::places;
use crate::content::{IconSet, Menu, MenuItem, OwnIcon, all};
use crate::operations::{Host, Uses, until_written};
use crate::ports::Storage;
use crate::record::Kind;
use crate::{Error, Id, Query, Result};

/// What came of deleting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Removed {
    /// It's gone.
    Gone,
    /// Nothing was deleted, because it's used here.
    IsUsed(Uses),
}

/// The menus with any of these icons in their draft or in what visitors get, by their names. A site has few menus, so they
/// are read as they are, and nothing else has to know which icons are in them.
async fn menus_with<S: Storage>(storage: &S, icons: &[Id]) -> Result<Vec<(Id, String)>> {
    let has_any = |items: &[MenuItem]| {
        let own = places(items).into_iter();
        let mut own = own.filter_map(|place| own_icon(place.item.extras.icon.as_deref()?));
        own.any(|icon| icons.contains(&icon))
    };
    let mut found = Vec::new();
    for record in all(storage, Query::new(Kind::Menu)).await? {
        let menu = Menu::from_record(&record)?;
        if has_any(&menu.items) || has_any(&menu.live) {
            found.push((menu.id, menu.name));
        }
    }
    found.sort_by_cached_key(|(id, name)| (name.to_lowercase(), *id));
    Ok(found)
}

impl<S: Storage, H: Host> Icons<'_, S, H> {
    /// What shows an icon, or any of a set: menus, and pages with one of them in what visitors see or in what is being worked
    /// on. Empty when nothing does, and when it isn't there.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not delete icons.
    pub async fn uses(&self, caller: &Caller, id: Id) -> Result<Uses> {
        let access = self.access(caller).await?;
        access.check_icon(Action::DeleteIcon, Some(id))?;
        let names = self.names(id).await?;
        let icons: Vec<Id> = names.into_iter().map(|(_, icon)| icon).chain([id]).collect();
        self.uses_of(&access, &icons).await
    }

    async fn uses_of(&self, access: &Access, icons: &[Id]) -> Result<Uses> {
        let menus = menus_with(self.storage, icons).await?;
        Uses::of(self.storage, self.host, access, (Kind::Icon, icons), menus).await
    }

    /// Delete an icon, or a set with all its icons. When something shows one of them, nothing happens unless `also_used`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, and [`Error::NotFound`] when there's no such icon or set.
    pub async fn remove(&self, caller: &Caller, id: Id, also_used: bool) -> Result<Removed> {
        until_written!(async {
            let access = self.access(caller).await?;
            access.check_icon(Action::DeleteIcon, Some(id))?;
            let whole = self.storage.load(Kind::IconSet, id).await?;
            let gone = match &whole {
                Some(_) => self.of_set(id).await?,
                None => vec![self.storage.load(Kind::Icon, id).await?.ok_or(Error::NotFound)?],
            };
            if !also_used {
                let icons: Vec<Id> = gone.iter().map(|icon| icon.id).collect();
                let used = self.uses_of(&access, &icons).await?;
                if !used.is_empty() {
                    return Ok(Removed::IsUsed(used));
                }
            }
            let set = match whole {
                Some(set) => Some(set),
                None => {
                    self.storage
                        .load(Kind::IconSet, OwnIcon::from_record(&gone[0])?.set)
                        .await?
                }
            };
            let mut builder = self.builder(&access, gone.iter().chain(&set))?;
            builder.does(id, "delete");
            for icon in &gone {
                builder.delete(icon)?;
            }
            if let Some(record) = &set {
                if record.id == id {
                    builder.delete(record)?;
                } else {
                    let mut after = IconSet::from_record(record)?;
                    after.count = after.count.saturating_sub(1);
                    builder.update(record, after.write_into(record.clone()))?;
                }
            }
            self.storage.apply(&builder.build()).await?;
            Ok(Removed::Gone)
        })
    }
}
