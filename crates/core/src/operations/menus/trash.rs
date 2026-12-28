//! The trash, and deleting for good.

use super::undo::check_own;
use super::{Loaded, MenuDetails, Menus, chosen_in};
use crate::access::{Access, Action, Caller};
use crate::changeset::conflict;
use crate::content::menu::{Placement, Shows};
use crate::operations::{Host, until_written};
use crate::ports::Storage;
use crate::record::{Kind, Record};
use crate::{Error, Guard, Id, Result};

/// The rows of the locations that a menu was chosen for, as they were when somebody's rights were checked.
pub(super) struct Chosen(Vec<Record>);

impl Chosen {
    pub(super) const fn is_nowhere(&self) -> bool {
        self.0.is_empty()
    }

    /// Someone may choose the menu for a location right after the check. Then it starts over.
    fn guard(&self, menu: Id) -> Guard {
        Guard::still(chosen_in(menu), &self.0, conflict(Kind::Menu, menu))
    }
}

impl<S: Storage, H: Host> Menus<'_, S, H> {
    /// Move a menu to the trash. A location that it was chosen for shows its usual again.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not. That is also when visitors see the menu, and the caller may
    /// not publish.
    pub async fn trash(&self, caller: &Caller, id: Id) -> Result<MenuDetails> {
        until_written!(async {
            let (access, now) = self.load_for(caller, id, Action::TrashMenu).await?;
            let chosen = self.check_visitors(&access, &now, Action::TrashMenu).await?;
            self.put_in_trash(&access, &now, chosen).await
        })
    }

    /// Take a menu out of the trash. It shows again where it did.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not. What visitors then see again takes the right to publish, and
    /// an AI tool can only restore what it put there itself.
    pub async fn restore(&self, caller: &Caller, id: Id) -> Result<MenuDetails> {
        until_written!(async {
            let (access, now) = self.load_for(caller, id, Action::RestoreMenu).await?;
            if access.is_ai() && now.menu.trashed_at.is_some() {
                // Nothing happens to a menu in the trash. So the last change is that someone put it there.
                let last = self
                    .storage
                    .history(Kind::Menu, id)
                    .await?
                    .pop()
                    .ok_or(Error::NotFound)?;
                check_own(&access, id, Action::RestoreMenu, &last.actor)?;
            }
            let chosen = self.check_visitors(&access, &now, Action::RestoreMenu).await?;
            self.take_from_trash(&access, &now, chosen).await
        })
    }

    /// It takes the right to publish for a menu that visitors see, or will see again. Gives the rows that say so, for the
    /// write to rest on.
    pub(super) async fn check_visitors(&self, access: &Access, now: &Loaded, action: Action) -> Result<Chosen> {
        let chosen = self.chosen_rows(now.menu.id).await?;
        if now.menu.published_at.is_some() && !chosen.is_empty() {
            access.check_seen_menu(action, now.menu.id)?;
        }
        Ok(Chosen(chosen))
    }

    pub(super) async fn put_in_trash(&self, access: &Access, now: &Loaded, chosen: Chosen) -> Result<MenuDetails> {
        let mut after = now.menu.clone();
        after.trashed_at = after.trashed_at.or(Some(self.now()));
        let guard = chosen.guard(now.menu.id);
        self.write_if(access, now, &after, "trash", Some(guard)).await
    }

    pub(super) async fn take_from_trash(&self, access: &Access, now: &Loaded, chosen: Chosen) -> Result<MenuDetails> {
        let mut after = now.menu.clone();
        after.trashed_at = None;
        let guard = chosen.guard(now.menu.id);
        self.write_if(access, now, &after, "restore", Some(guard)).await
    }

    /// Delete a menu in the trash for good. The locations that it was chosen for keep nothing of it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, and [`Error::Invalid`] when it isn't in the trash.
    pub async fn delete(&self, caller: &Caller, id: Id) -> Result<()> {
        until_written!(async {
            let (access, now) = self.load_for(caller, id, Action::DeleteMenu).await?;
            if now.menu.trashed_at.is_none() {
                return Err(Error::Invalid("move it to the trash first".into()));
            }
            let chosen = self.chosen_rows(id).await?;
            let mut builder = self.builder(access.actor(), chosen.iter().chain([&now.record]))?;
            builder.does(id, "delete");
            builder.delete(&now.record)?;
            for row in &chosen {
                let usual = Placement {
                    shows: Shows::Usual,
                    ..Placement::from_record(row)?
                };
                builder.update(row, usual.write_into(row.clone()))?;
            }
            // One that somebody chooses it for meanwhile would be left with nothing. The rows are read after the writes.
            builder.require(Guard::new(chosen_in(id), Vec::new(), conflict(Kind::Menu, id)))?;
            self.storage.apply(&builder.build()).await?;
            Ok(())
        })
    }
}
