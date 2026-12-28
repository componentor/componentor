//! Making a menu, changing its draft, and publishing it.

use std::collections::BTreeSet;

use super::input::{ItemEdit, wanted};
use super::{Loaded, MenuDetails, MenuEdit, Menus, NewMenu, Version, changed_since};
use crate::access::{Action, Caller};
use crate::content::menu::{Goes, LOCATIONS, MenuItem, Step, Usual, check, check_menu_name, entries, merge, step};
use crate::content::{Menu, language};
use crate::operations::{Host, until_written};
use crate::ports::Storage;
use crate::record::Kind;
use crate::{Error, Id, Query, Result, visitors};

/// How many menus a site has at most, with those in the trash.
const MOST_MENUS: u64 = 200;

impl<S: Storage, H: Host> Menus<'_, S, H> {
    /// Make a menu. It's a draft, so visitors don't see it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, and [`Error::Invalid`] when something in it is wrong.
    pub async fn create(&self, caller: &Caller, new: &NewMenu) -> Result<MenuDetails> {
        let access = self.access(caller).await?;
        access.check_menu(Action::ChangeMenu, None)?;
        let name = check_menu_name(&new.name)?;
        if self.storage.count(&Query::new(Kind::Menu)).await? >= MOST_MENUS {
            return Err(Error::Invalid(format!("a site has {MOST_MENUS} menus at most")));
        }
        let mut builder = self.builder(access.actor(), [])?;
        let new_id = || builder.new_id();
        let mut items = wanted(&[], &new.items, &new_id)?;
        if new.from_pages {
            for page in self.usual_pages().await? {
                items.push(MenuItem {
                    id: new_id()?,
                    to: Goes::Entry(page),
                    names: std::collections::BTreeMap::new(),
                    items: Vec::new(),
                });
            }
        }
        self.groups_of(&access, &mut items, &BTreeSet::new()).await?;
        check(&items)?;
        self.check_languages(&items, &[]).await?;
        let menu = Menu {
            id: builder.new_id()?,
            name,
            items,
            live: Vec::new(),
            published_at: None,
            trashed_at: None,
        };
        builder.does(menu.id, "create");
        builder.insert(menu.to_record())?;
        self.finish(&access, builder).await
    }

    /// The pages that a location shows when nobody has chosen a menu.
    async fn usual_pages(&self) -> Result<Vec<Id>> {
        let limit = LOCATIONS.iter().find_map(|location| match location.usual {
            Usual::Pages(limit) => Some(limit),
            Usual::Nothing => None,
        });
        let main = language::main(self.storage).await?;
        let query = visitors::top_pages(&main, limit.unwrap_or(0).max(1));
        let pages = self.storage.rows(&query, &[]).await?;
        Ok(pages.into_iter().map(|page| page.id).collect())
    }

    /// Names are only in languages that the site has. Those from before are left alone, also when their language is gone.
    async fn check_languages(&self, items: &[MenuItem], before: &[MenuItem]) -> Result<()> {
        let tags = |items: &[MenuItem]| -> BTreeSet<_> {
            let places = crate::content::menu::places(items);
            let names = places.iter().flat_map(|place| place.item.names.keys().cloned());
            names.collect()
        };
        let known: BTreeSet<_> = language::list(self.storage)
            .await?
            .into_iter()
            .map(|one| one.tag)
            .collect();
        let had = tags(before);
        match tags(items)
            .iter()
            .find(|tag| !known.contains(tag) && !had.contains(tag))
        {
            Some(tag) => Err(Error::Invalid(format!("this site has no language `{tag}`"))),
            None => Ok(()),
        }
    }

    /// Change the draft of a menu. `seen` is the version that the caller looked at. What others did to other items since
    /// stays. When someone else has changed the same item in another way, nothing is done.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, [`Error::ReadAgain`] when the same has changed since, and
    /// [`Error::Invalid`] when something is wrong or the menu is in the trash.
    pub async fn change(&self, caller: &Caller, id: Id, seen: Version, edit: &MenuEdit) -> Result<MenuDetails> {
        until_written!(self.try_change(caller, id, seen, edit))
    }

    /// Change where one item leads and its names, as [`change`](Self::change) does with the whole menu.
    ///
    /// # Errors
    ///
    /// The same as [`change`](Self::change).
    pub async fn change_item(&self, caller: &Caller, id: Id, seen: Version, edit: &ItemEdit) -> Result<MenuDetails> {
        let (_, now) = self.load_for(caller, id, Action::ChangeMenu).await?;
        let mut items = ItemEdit::whole(&self.seen(&now, seen).await?.items);
        if !ItemEdit::put_over(&mut items, edit) {
            return Err(Error::Invalid("this menu had no such item".into()));
        }
        let edit = MenuEdit {
            name: None,
            items: Some(items),
        };
        self.change(caller, id, seen, &edit).await
    }

    async fn try_change(&self, caller: &Caller, id: Id, seen: Version, edit: &MenuEdit) -> Result<MenuDetails> {
        let (access, now) = self.load_for(caller, id, Action::ChangeMenu).await?;
        now.not_in_trash()?;
        let seen = self.seen(&now, seen).await?;
        let mut after = now.menu.clone();
        if let Some(name) = &edit.name {
            let name = check_menu_name(name)?;
            if now.menu.name != seen.name && now.menu.name != name && seen.name != name {
                return Err(changed_since());
            }
            if seen.name != name {
                after.name = name;
            }
        }
        if let Some(edits) = &edit.items {
            let builder = self.builder(access.actor(), [&now.record])?;
            let mut items = wanted(&seen.items, edits, &|| builder.new_id())?;
            let known: BTreeSet<Id> = entries(&seen.items).collect();
            self.groups_of(&access, &mut items, &known).await?;
            check(&items)?;
            self.check_languages(&items, &seen.items).await?;
            after.items = self.put_together(&seen.items, &items, &now.menu.items)?;
        }
        self.write(&access, &now, &after, "change").await
    }

    /// `now` with what was changed from `base` to `wanted`.
    pub(super) fn put_together(
        &self,
        base: &[MenuItem],
        wanted: &[MenuItem],
        now: &[MenuItem],
    ) -> Result<Vec<MenuItem>> {
        let together = merge(base, wanted, now).ok_or_else(changed_since)?;
        check(&together)?;
        Ok(together)
    }

    /// Move an item of the draft one step. Nothing happens when it can't go there.
    ///
    /// # Errors
    ///
    /// The same as [`change`](Self::change).
    pub async fn step(&self, caller: &Caller, id: Id, item: Id, to: Step) -> Result<MenuDetails> {
        until_written!(async {
            let (access, now) = self.load_for(caller, id, Action::ChangeMenu).await?;
            now.not_in_trash()?;
            let mut after = now.menu.clone();
            if let Some(items) = step(&after.items, item, to) {
                after.items = items;
            }
            self.write(&access, &now, &after, "change").await
        })
    }

    /// Put the draft live, as the caller saw it at `seen`. If someone has changed it since, nothing is done.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, and [`Error::ReadAgain`] when the draft has changed since.
    pub async fn publish(&self, caller: &Caller, id: Id, seen: Version) -> Result<MenuDetails> {
        until_written!(async {
            let (access, now) = self.load_for(caller, id, Action::PublishMenu).await?;
            now.not_in_trash()?;
            self.is_as_seen(&now, seen).await?;
            let mut after = now.menu.clone();
            after.live.clone_from(&after.items);
            if now.menu.has_changes() {
                after.published_at = Some(self.now());
            }
            self.write(&access, &now, &after, "publish").await
        })
    }

    /// Throw the draft away, as the caller saw it at `seen`. What visitors get is what is left.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, [`Error::ReadAgain`] when the draft has changed since, and
    /// [`Error::Invalid`] when it was never published.
    pub async fn discard(&self, caller: &Caller, id: Id, seen: Version) -> Result<MenuDetails> {
        until_written!(async {
            let (access, now) = self.load_for(caller, id, Action::DiscardMenu).await?;
            now.not_in_trash()?;
            if now.menu.published_at.is_none() {
                return Err(Error::Invalid(
                    "it was never published, so there's nothing else than the draft".into(),
                ));
            }
            self.is_as_seen(&now, seen).await?;
            let mut after = now.menu.clone();
            after.items.clone_from(&after.live);
            self.write(&access, &now, &after, "discard").await
        })
    }

    async fn is_as_seen(&self, now: &Loaded, version: Version) -> Result<()> {
        if self.seen(now, version).await?.items == now.menu.items {
            return Ok(());
        }
        Err(Error::ReadAgain(
            "someone has changed the draft since. Read the menu again".into(),
        ))
    }

    /// The menu as its draft will look, for a preview.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see it, and [`Error::NotFound`] when there's none.
    pub async fn preview(&self, caller: &Caller, id: Id) -> Result<MenuDetails> {
        let (access, loaded) = self.load_for(caller, id, Action::UseMenu).await?;
        loaded.not_in_trash()?;
        self.details(&access, &loaded).await
    }
}
