//! What was done to a menu, and taking it back.
//!
//! An undo is a change like any other, named after what it comes down to. It keeps what others did to other items.

use std::collections::BTreeMap;

use serde_json::{Value as Json, json};

use super::{Loaded, MenuDetails, Menus, changed_since};
use crate::access::{Access, Action, Caller};
use crate::content::Menu;
pub use crate::content::menu::Summary;
use crate::content::menu::compare;
use crate::operations::body::actor_to_json;
use crate::operations::{Host, until_written};
use crate::ports::Storage;
use crate::record::{Kind, Record};
use crate::{Actor, Error, Id, Result, RevisionInfo, Timestamp};

/// How many changes a history shows, the last ones.
const MOST_SHOWN: usize = 100;

/// Something that was done to a menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuChange {
    /// Its id, to [undo](Menus::undo) it by.
    pub change: Id,
    /// The version that the menu got with it.
    pub version: u64,
    /// What was done, such as `create`, `change` or `publish`.
    pub action: Option<String>,
    /// What it did to the items of the draft.
    pub did: Summary,
    /// Who did it.
    pub by: Actor,
    /// When.
    pub at: Timestamp,
}

impl MenuChange {
    /// It as JSON, like a change of an entry.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({
            "change": self.change.to_string(),
            "action": self.action,
            "by": actor_to_json(&self.by),
            "at": self.at.unix_millis(),
            "version": self.version,
            "did": {
                "added": self.did.added,
                "removed": self.did.removed,
                "moved": self.did.moved,
                "changed": self.did.changed,
            },
        })
    }
}

impl<S: Storage, H: Host> Menus<'_, S, H> {
    /// What was done to a menu, the last first. The last 100 changes.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see menus, and [`Error::NotFound`] when there's none.
    pub async fn history(&self, caller: &Caller, id: Id) -> Result<Vec<MenuChange>> {
        self.load_for(caller, id, Action::UseMenu).await?;
        self.last_changes(id, MOST_SHOWN).await
    }

    /// The last thing that was done to a menu, as in its [history](Self::history), without reading the rest.
    ///
    /// # Errors
    ///
    /// The same as [`history`](Self::history).
    pub async fn last_change(&self, caller: &Caller, id: Id) -> Result<Option<MenuChange>> {
        self.load_for(caller, id, Action::UseMenu).await?;
        Ok(self.last_changes(id, 1).await?.pop())
    }

    /// The change that a menu got its version `number` with, to [undo](Self::undo) it by.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see menus, and [`Error::NotFound`] when there's none.
    pub async fn change_to(&self, caller: &Caller, id: Id, number: u64) -> Result<Id> {
        self.load_for(caller, id, Action::UseMenu).await?;
        let infos = self.storage.history(Kind::Menu, id).await?;
        let its = infos.into_iter().find(|info| info.number == number);
        Ok(its.ok_or(Error::NotFound)?.operation_id)
    }

    async fn last_changes(&self, id: Id, most: usize) -> Result<Vec<MenuChange>> {
        let mut infos = self.storage.history(Kind::Menu, id).await?;
        infos.reverse();
        // One more, for what the last of them began with.
        let numbers: Vec<u64> = infos.iter().take(most + 1).map(|info| info.number).collect();
        let mut menus = BTreeMap::new();
        for kept in self.storage.revisions_numbered(Kind::Menu, id, &numbers).await? {
            menus.insert(kept.number, Menu::from_record(&Record::from_snapshot(&kept.snapshot)?)?);
        }
        infos.truncate(most);
        let change = |info: RevisionInfo| {
            let items = |number: u64| menus.get(&number).map_or(&[][..], |menu| &menu.items);
            MenuChange {
                change: info.operation_id,
                version: info.number,
                did: compare(items(info.number.saturating_sub(1)), items(info.number)),
                action: info.action,
                by: info.actor,
                at: info.created_at,
            }
        };
        Ok(infos.into_iter().map(change).collect())
    }

    /// Take back one change of a menu, by its id from the [history](Self::history). Undoing that it was made moves it to
    /// the trash. An AI tool can do that with its own menus also when it may not throw anything away, as long as nobody
    /// else has changed the menu and it was never published.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not do what the undo comes down to, or when an AI tool wants to
    /// undo what someone else did, and [`Error::ReadAgain`] when someone has changed the same since.
    pub async fn undo(&self, caller: &Caller, id: Id, change: Id) -> Result<MenuDetails> {
        until_written!(self.try_undo(caller, id, change))
    }

    async fn try_undo(&self, caller: &Caller, id: Id, change: Id) -> Result<MenuDetails> {
        let (access, now) = self.load_for(caller, id, Action::UseMenu).await?;
        let history = self.storage.history(Kind::Menu, id).await?;
        let place = history.iter().position(|info| info.operation_id == change);
        let place =
            place.ok_or_else(|| Error::Invalid("this menu has no such change. Read its history again".into()))?;
        let (its, since) = (&history[place], &history[place + 1..]);
        let action = match its.action.as_deref() {
            Some("create" | "restore") => Action::TrashMenu,
            Some("trash") => Action::RestoreMenu,
            Some("publish") => Action::PublishMenu,
            Some("change" | "discard") => Action::ChangeMenu,
            _ => return Err(Error::Invalid("this can't be undone".into())),
        };
        check_own(&access, id, action, &its.actor)?;
        let again = || Error::ReadAgain("it was changed again since. Read the menu again".into());
        match action {
            // What came of someone else's work isn't thrown away with it.
            Action::TrashMenu if since.iter().any(|info| info.actor != its.actor) => Err(again()),
            Action::TrashMenu => {
                let chosen = self.check_visitors(&access, &now, action).await?;
                let is_unseen = now.menu.published_at.is_none() && chosen.is_nowhere();
                if its.action.as_deref() == Some("create") && is_unseen {
                    access.check_undo_making_menu(id)?;
                } else {
                    access.check_menu(action, Some(id))?;
                }
                self.put_in_trash(&access, &now, chosen).await
            }
            // Only the last time it was put there counts.
            Action::RestoreMenu if !since.is_empty() => Err(again()),
            Action::RestoreMenu => {
                access.check_menu(action, Some(id))?;
                let chosen = self.check_visitors(&access, &now, action).await?;
                self.take_from_trash(&access, &now, chosen).await
            }
            _ => {
                access.check_menu(action, Some(id))?;
                now.not_in_trash()?;
                let (before, after) = (self.kept(id, its.number - 1).await?, self.kept(id, its.number).await?);
                let wanted = self.without(&now, &before, &after)?;
                let name = if action == Action::PublishMenu {
                    "publish"
                } else {
                    "change"
                };
                self.write(&access, &now, &wanted, name).await
            }
        }
    }

    async fn kept(&self, id: Id, number: u64) -> Result<Menu> {
        self.at_version(id, number).await?.ok_or(Error::NotFound)
    }

    /// The menu without the change from `before` to `after`.
    fn without(&self, now: &Loaded, before: &Menu, after: &Menu) -> Result<Menu> {
        let mut wanted = now.menu.clone();
        if before.name != after.name {
            if now.menu.name != after.name {
                return Err(changed_since());
            }
            wanted.name.clone_from(&before.name);
        }
        if before.items != after.items {
            wanted.items = self.put_together(&after.items, &before.items, &now.menu.items)?;
        }
        let live = |menu: &Menu| (menu.live.clone(), menu.published_at);
        if live(before) != live(after) {
            if live(&now.menu) != live(after) {
                return Err(Error::ReadAgain(
                    "it was published again since. Read the menu again".into(),
                ));
            }
            (wanted.live, wanted.published_at) = live(before);
        }
        Ok(wanted)
    }
}

/// An AI tool can take back what it did itself, and nothing that anyone else did.
pub(super) fn check_own(access: &Access, id: Id, action: Action, by: &Actor) -> Result<()> {
    let me = access.actor();
    if !access.is_ai() || (me.kind, &me.id) == (by.kind, &by.id) {
        return Ok(());
    }
    let reason = "an AI tool can only undo what it did itself".into();
    Err(access.refuse_menu(action, Some(id), reason))
}
