//! Making a menu, changing its draft, and publishing it.

use std::collections::{BTreeMap, BTreeSet};

use super::input::{ItemEdit, wanted};
use super::{Loaded, MenuDetails, MenuEdit, Menus, NewMenu, Version, changed_since};
use crate::access::{Access, Action, Caller, PictureSubject, roles};
use crate::content::icon_set::{icons_with_ids, own_icon};
use crate::content::menu::{
    Extras, Goes, LOCATIONS, MenuItem, Step, Usual, Where, check, check_menu_name, copied, entries, merge, places,
    put_at, step,
};
use crate::content::{Menu, language, media};
use crate::operations::{Host, until_written};
use crate::ports::Storage;
use crate::record::Kind;
use crate::{ChangeSetBuilder, Error, Id, LanguageTag, Query, Result, visitors};

/// How many menus a site has at most, with those in the trash.
const MOST_MENUS: u64 = 200;

/// What items name that the site has to have.
#[derive(Default)]
struct Named {
    languages: BTreeSet<LanguageTag>,
    roles: BTreeSet<String>,
    pictures: BTreeSet<Id>,
    icons: BTreeSet<Id>,
}

impl Named {
    fn of(items: &[MenuItem]) -> Self {
        let mut named = Self::default();
        for place in places(items) {
            let (names, extras) = (&place.item.names, &place.item.extras);
            named.languages.extend(names.keys().chain(extras.about.keys()).cloned());
            named.roles.extend(extras.seen_by.roles().cloned());
            named.pictures.extend(extras.picture);
            named.icons.extend(extras.icon.as_deref().and_then(own_icon));
        }
        named
    }
}

impl<S: Storage, H: Host> Menus<'_, S, H> {
    /// Make a menu. It's a draft, so visitors don't see it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, and [`Error::Invalid`] when something in it is wrong.
    pub async fn create(&self, caller: &Caller, new: &NewMenu) -> Result<MenuDetails> {
        let access = self.access(caller).await?;
        access.check_menu(Action::ChangeMenu, None)?;
        let builder = self.builder(access.actor(), [])?;
        let new_id = || builder.new_id();
        let mut items = wanted(&[], &new.items, &new_id)?;
        if new.from_pages {
            for page in self.usual_pages().await? {
                items.push(MenuItem {
                    id: new_id()?,
                    to: Goes::Entry(page),
                    names: BTreeMap::new(),
                    extras: Extras::default(),
                    items: Vec::new(),
                });
            }
        }
        self.groups_of(&access, &mut items, &BTreeSet::new()).await?;
        check(&items)?;
        self.check_names(&access, &items, &[]).await?;
        self.make(&access, builder, &new.name, items).await
    }

    /// Make a menu with the items that another one has in its draft. It shows nowhere, whatever the other one does.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, and [`Error::Invalid`] when the menu is in the trash.
    pub async fn copy(&self, caller: &Caller, id: Id, name: &str) -> Result<MenuDetails> {
        let (access, of) = self.load_for(caller, id, Action::UseMenu).await?;
        access.check_menu(Action::ChangeMenu, None)?;
        of.not_in_trash()?;
        let builder = self.builder(access.actor(), [])?;
        let items = copied(&of.menu.items, &|| builder.new_id())?;
        self.make(&access, builder, name, items).await
    }

    async fn make(
        &self,
        access: &Access,
        mut builder: ChangeSetBuilder<'_, H, H>,
        name: &str,
        items: Vec<MenuItem>,
    ) -> Result<MenuDetails> {
        let name = check_menu_name(name)?;
        if self.storage.count(&Query::new(Kind::Menu)).await? >= MOST_MENUS {
            return Err(Error::Invalid(format!("a site has {MOST_MENUS} menus at most")));
        }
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
        self.finish(access, builder).await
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

    /// The languages, roles, pictures and icons that the items name are there. Those from before are left alone, also when they
    /// are gone since.
    async fn check_names(&self, access: &Access, items: &[MenuItem], before: &[MenuItem]) -> Result<()> {
        let (now, had) = (Named::of(items), Named::of(before));
        let known: BTreeSet<_> = language::list(self.storage)
            .await?
            .into_iter()
            .map(|one| one.tag)
            .collect();
        if let Some(tag) = now
            .languages
            .difference(&had.languages)
            .find(|tag| !known.contains(tag))
        {
            return Err(Error::Invalid(format!("this site has no language `{tag}`")));
        }
        let roles: Vec<_> = now.roles.difference(&had.roles).collect();
        if !roles.is_empty() {
            let known = roles::list(self.storage).await?;
            if let Some(role) = roles.iter().find(|role| known.iter().all(|one| one.name != ***role)) {
                let names: Vec<_> = known.iter().map(|one| one.name.as_str()).collect();
                let names = names.join("`, `");
                return Err(Error::Invalid(format!(
                    "this site has no role {role:?}. It has `{names}`"
                )));
            }
        }
        let pictures: Vec<_> = now.pictures.difference(&had.pictures).copied().collect();
        if !pictures.is_empty() {
            access.check_picture(Action::UsePicture, PictureSubject::default())?;
            let found = media::with_ids(self.storage, pictures.iter().copied()).await?;
            let is_there = |id: &Id| found.get(*id).is_some_and(|picture| picture.trashed_at.is_none());
            if let Some(id) = pictures.iter().find(|id| !is_there(id)) {
                return Err(Error::Invalid(format!("there's no picture {id} in the media library")));
            }
        }
        let icons: Vec<_> = now.icons.difference(&had.icons).copied().collect();
        if !icons.is_empty() {
            access.check_icon(Action::UseIcon, None)?;
            let found = icons_with_ids(self.storage, icons.iter().copied()).await?;
            if let Some(id) = icons.iter().find(|id| !found.contains_key(id)) {
                return Err(Error::Invalid(format!("this site has no icon {id}")));
            }
        }
        Ok(())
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

    /// Change one item, as [`change`](Self::change) does with the whole menu.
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
            self.check_names(&access, &items, &seen.items).await?;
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

    /// Put something new in the draft, in the menu as it is now. Gives the id of the new item too.
    ///
    /// # Errors
    ///
    /// The same as [`change`](Self::change). What it should be beside or under can be gone, which is
    /// [`Error::ReadAgain`].
    pub async fn add(&self, caller: &Caller, id: Id, at: Where, new: &ItemEdit) -> Result<(MenuDetails, Id)> {
        until_written!(async {
            let (access, now) = self.load_for(caller, id, Action::ChangeMenu).await?;
            let builder = self.builder(access.actor(), [&now.record])?;
            let mut items = wanted(&[], std::slice::from_ref(new), &|| builder.new_id())?;
            self.groups_of(&access, &mut items, &BTreeSet::new()).await?;
            self.put_new(&access, &now, at, items).await
        })
    }

    /// Put a copy of an item right after it, with everything under it. Gives the id of the copy too.
    ///
    /// # Errors
    ///
    /// The same as [`add`](Self::add).
    pub async fn copy_item(&self, caller: &Caller, id: Id, item: Id) -> Result<(MenuDetails, Id)> {
        until_written!(async {
            let (access, now) = self.load_for(caller, id, Action::ChangeMenu).await?;
            let builder = self.builder(access.actor(), [&now.record])?;
            let of = places(&now.menu.items).into_iter().find(|place| place.item.id == item);
            let of = std::slice::from_ref(of.ok_or_else(changed_since)?.item);
            let items = copied(of, &|| builder.new_id())?;
            self.put_new(&access, &now, Where::Below(item), items).await
        })
    }

    async fn put_new(
        &self,
        access: &Access,
        now: &Loaded,
        at: Where,
        mut new: Vec<MenuItem>,
    ) -> Result<(MenuDetails, Id)> {
        now.not_in_trash()?;
        let new = new.pop().ok_or(Error::NotFound)?;
        let made = new.id;
        let mut after = now.menu.clone();
        after.items = put_at(&now.menu.items, at, new).ok_or_else(changed_since)?;
        check(&after.items)?;
        self.check_names(access, &after.items, &now.menu.items).await?;
        Ok((self.write(access, now, &after, "change").await?, made))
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
