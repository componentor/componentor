//! A menu as someone sees it: where each item leads, and why visitors don't see it when they don't.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value as Json, json};

use super::{Loaded, Menus};
use crate::access::{Access, Action, Caller, roles};
use crate::content::icon_set::{OwnIcon, icons_with_ids, own_icon};
use crate::content::menu::{Goes, MenuItem, Placement, Shows, entries, places, texts_to_json};
use crate::content::{Menu, Post, PostStatus, all, all_with_ids, language, media};
use crate::operations::Host;
use crate::operations::entry::subject;
use crate::page::Pictures;
use crate::ports::Storage;
use crate::record::{Kind, Record, Scalar};
use crate::{Error, Filter, Id, LanguageTag, Query, Result, Target, Timestamp};

/// The version of a menu. It goes up by one with every change.
pub type Version = u64;

/// A location that a menu was chosen for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownIn {
    /// The name of the location.
    pub location: String,
    /// Only in this language. `None` for all that have no menu of their own.
    pub language: Option<LanguageTag>,
}

/// A menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuView {
    /// The menu.
    pub menu: Menu,
    /// Its version, to send along with a change.
    pub version: Version,
    /// When it last changed.
    pub changed_at: Timestamp,
    /// Where it was chosen.
    pub shown_in: Vec<ShownIn>,
    /// What the caller may do with it. Of [`Action::MENUS`].
    pub allowed: Vec<Action>,
}

/// Why visitors don't see an item that leads to an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftOut {
    /// The entry isn't published.
    NotPublished,
    /// The entry is in the trash.
    InTrash,
    /// The entry was deleted for good.
    Deleted,
}

impl LeftOut {
    /// Its name in the API.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotPublished => "not_published",
            Self::InTrash => "in_trash",
            Self::Deleted => "deleted",
        }
    }
}

/// The entry that an item leads to: its version in the main language, or else another one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeadsTo {
    /// The entry's id. The menu's own when the entry is deleted.
    pub entry: Id,
    /// Its type, such as `page`. Empty when it's deleted.
    pub post_type: String,
    /// The titles, by language. Those that the caller may not see aren't there.
    pub titles: BTreeMap<LanguageTag, String>,
    /// The title in the main language, or else of the version that this is.
    pub title: String,
    /// Why visitors never see it. `None` when they do, in one language at least.
    pub left_out: Option<LeftOut>,
    /// The languages of the site that visitors don't see it in, when they see it in another.
    pub missing_in: Vec<LanguageTag>,
}

/// Everything about one menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuDetails {
    /// The menu.
    pub view: MenuView,
    /// The entries that its draft leads to, by their translation groups.
    pub entries: BTreeMap<Id, LeadsTo>,
    /// The pictures in its draft.
    pub pictures: Pictures,
    /// The icons in its draft that the site has itself. One that is gone isn't there.
    pub icons: BTreeMap<Id, OwnIcon>,
    /// The roles in its draft that the site doesn't have any more. Nobody has them, so nobody sees what is only for
    /// them.
    pub gone_roles: BTreeSet<String>,
}

/// What a menu is called, where it's only mentioned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuCalled {
    /// Its name, or the name of a location.
    pub name: String,
    /// The menu, if it still exists. In the trash counts.
    pub menu: Option<Id>,
    /// Whether this is a location and not a menu.
    pub is_location: bool,
}

impl MenuView {
    pub(super) fn new(access: &Access, loaded: &Loaded, placements: &[Placement]) -> Self {
        let id = loaded.menu.id;
        let here = placements.iter().filter(|placement| placement.shows == Shows::Menu(id));
        let mut shown_in: Vec<_> = here
            .map(|placement| ShownIn {
                location: placement.location.clone(),
                language: placement.language.clone(),
            })
            .collect();
        let mut allowed = access.allowed_with_menus();
        if loaded.menu.published_at.is_some() && !shown_in.is_empty() {
            let is_seen = |action| matches!(action, Action::TrashMenu | Action::RestoreMenu);
            allowed.retain(|action| !is_seen(*action) || access.check_seen_menu(*action, id).is_ok());
        }
        shown_in.sort_by(|one, other| (&one.location, &one.language).cmp(&(&other.location, &other.language)));
        Self {
            menu: loaded.menu.clone(),
            version: loaded.record.version,
            changed_at: loaded.record.updated_at,
            shown_in,
            allowed,
        }
    }

    /// Where it stands: `draft`, `changed`, `published` or `trash`.
    #[must_use]
    pub fn state(&self) -> &'static str {
        match (&self.menu.trashed_at, &self.menu.published_at) {
            (Some(_), _) => "trash",
            (None, None) => "draft",
            (None, Some(_)) if self.menu.has_changes() => "changed",
            (None, Some(_)) => "published",
        }
    }

    /// It as JSON, without its items.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let shown_in = self.shown_in.iter().map(|place| {
            json!({
                "location": place.location,
                "language": place.language.as_ref().map(LanguageTag::as_str),
            })
        });
        json!({
            "id": self.menu.id.to_string(),
            "version": self.version,
            "name": self.menu.name,
            "state": self.state(),
            "published_at": self.menu.published_at.map(Timestamp::unix_millis),
            "changed_at": self.changed_at.unix_millis(),
            "shown_in": shown_in.collect::<Json>(),
            "allowed": self.allowed.iter().map(|action| action.as_str()).collect::<Json>(),
        })
    }
}

impl MenuDetails {
    /// It as JSON, with the items of the draft.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let mut json = self.view.to_json();
        json["items"] = self.items(&self.view.menu.items);
        json
    }

    fn items(&self, items: &[MenuItem]) -> Json {
        items.iter().map(|item| self.item(item)).collect()
    }

    fn item(&self, item: &MenuItem) -> Json {
        let mut json = json!({ "id": item.id.to_string() });
        match &item.to {
            Goes::Front => json["front"] = true.into(),
            Goes::Heading => json["heading"] = true.into(),
            Goes::Address(address) => json["address"] = address.clone().into(),
            Goes::Entry(group) => {
                if let Some(entry) = self.entries.get(group) {
                    json["entry"] = entry.entry.to_string().into();
                    json["type"] = entry.post_type.clone().into();
                    json["title"] = entry.title.clone().into();
                    json["left_out"] = entry.left_out.map(LeftOut::as_str).into();
                    json["missing_in"] = entry.missing_in.iter().map(LanguageTag::as_str).collect();
                }
            }
        }
        json["names"] = texts_to_json(&item.names);
        item.extras.write_into(&mut json);
        let gone: Vec<_> = item
            .extras
            .seen_by
            .roles()
            .filter(|role| self.gone_roles.contains(*role))
            .collect();
        if !gone.is_empty() {
            json["gone_roles"] = json!(gone);
        }
        let own_icon = item.extras.icon.as_deref().and_then(own_icon);
        if own_icon.is_some_and(|icon| !self.icons.contains_key(&icon)) {
            json["icon_gone"] = true.into();
        }
        json["items"] = self.items(&item.items);
        json
    }
}

impl<S: Storage, H: Host> Menus<'_, S, H> {
    /// Every menu, by name: those in the trash, or all others.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see menus.
    pub async fn list(&self, caller: &Caller, trash: bool) -> Result<Vec<MenuView>> {
        let access = self.access(caller).await?;
        access.check_menu(Action::UseMenu, None)?;
        let placements = self.placements().await?;
        let mut views = Vec::new();
        for record in all(self.storage, Query::new(Kind::Menu)).await? {
            let loaded = Loaded::from(record)?;
            if loaded.menu.trashed_at.is_some() == trash {
                views.push(MenuView::new(&access, &loaded, &placements));
            }
        }
        views.sort_by_cached_key(|view| (view.menu.name.to_lowercase(), view.menu.id));
        Ok(views)
    }

    /// One menu, with its draft and where each item leads.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see menus, and [`Error::NotFound`] when there's none.
    pub async fn get(&self, caller: &Caller, id: Id) -> Result<MenuDetails> {
        let (access, loaded) = self.load_for(caller, id, Action::UseMenu).await?;
        self.details(&access, &loaded).await
    }

    pub(super) async fn details(&self, access: &Access, loaded: &Loaded) -> Result<MenuDetails> {
        let all = places(&loaded.menu.items);
        let extras = || all.iter().map(|place| &place.item.extras);
        let mut gone_roles: BTreeSet<String> = extras().flat_map(|extras| extras.seen_by.roles()).cloned().collect();
        if !gone_roles.is_empty() {
            for role in roles::list(self.storage).await? {
                gone_roles.remove(&role.name);
            }
        }
        let own_icons = extras().filter_map(|extras| own_icon(extras.icon.as_deref()?));
        Ok(MenuDetails {
            view: MenuView::new(access, loaded, &self.placements().await?),
            entries: self.led_to(access, entries(&loaded.menu.items)).await?,
            pictures: media::with_ids(self.storage, extras().filter_map(|extras| extras.picture)).await?,
            icons: icons_with_ids(self.storage, own_icons).await?,
            gone_roles,
        })
    }

    /// The entries with these translation groups.
    pub(super) async fn led_to(
        &self,
        access: &Access,
        groups: impl Iterator<Item = Id>,
    ) -> Result<BTreeMap<Id, LeadsTo>> {
        let groups: BTreeSet<Id> = groups.collect();
        if groups.is_empty() {
            return Ok(BTreeMap::new());
        }
        let mut versions: BTreeMap<Id, Vec<Post>> = BTreeMap::new();
        for post in self.versions_of(&groups).await? {
            versions.entry(post.translation_group).or_default().push(post);
        }
        let main = language::main(self.storage).await?;
        let languages = language::list(self.storage).await?;
        let languages: Vec<_> = languages.into_iter().map(|language| language.tag).collect();
        let found = groups.into_iter().map(|group| {
            let versions = versions.remove(&group).unwrap_or_default();
            (group, leads_to(access, group, &versions, &main, &languages))
        });
        Ok(found.collect())
    }

    async fn versions_of(&self, groups: &BTreeSet<Id>) -> Result<Vec<Post>> {
        let query = Query::new(Kind::Post).filter(Filter::In {
            target: Target::Column("translation_group".into()),
            values: groups.iter().copied().map(Scalar::Id).collect(),
        });
        let found = all(self.storage, query).await?;
        found.iter().map(Post::from_record).collect()
    }

    /// What menus and locations are called, also those that are deleted for good. The ids are of either.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see menus.
    pub async fn called(&self, caller: &Caller, ids: impl IntoIterator<Item = Id>) -> Result<BTreeMap<Id, MenuCalled>> {
        let ids: BTreeSet<Id> = ids.into_iter().collect();
        let mut called = BTreeMap::new();
        if ids.is_empty() {
            return Ok(called);
        }
        self.access(caller).await?.check_menu(Action::UseMenu, None)?;
        for record in all_with_ids(self.storage, Kind::Menu, ids.iter().copied()).await? {
            let menu = Menu::from_record(&record)?;
            let one = MenuCalled {
                name: menu.name,
                menu: Some(menu.id),
                is_location: false,
            };
            called.insert(menu.id, one);
        }
        for record in all_with_ids(self.storage, Kind::MenuLocation, ids.iter().copied()).await? {
            let one = MenuCalled {
                name: Placement::from_record(&record)?.location,
                menu: None,
                is_location: true,
            };
            called.insert(record.id, one);
        }
        for id in ids {
            if called.contains_key(&id) {
                continue;
            }
            let Some(last) = self.storage.history(Kind::Menu, id).await?.pop() else {
                continue;
            };
            let Some(revision) = self.storage.revision(Kind::Menu, id, last.number).await? else {
                continue;
            };
            let name = Menu::from_record(&Record::from_snapshot(&revision.snapshot)?)?.name;
            let one = MenuCalled {
                name,
                menu: None,
                is_location: false,
            };
            called.insert(id, one);
        }
        Ok(called)
    }

    /// The translation group of each entry that somebody gave by an id. One that the menu had already can be the group
    /// itself, whose entries are gone.
    pub(super) async fn groups_of(&self, access: &Access, wanted: &mut [MenuItem], known: &BTreeSet<Id>) -> Result<()> {
        let given: BTreeSet<Id> = entries(wanted).filter(|id| !known.contains(id)).collect();
        let found = all_with_ids(self.storage, Kind::Post, given.iter().copied()).await?;
        let mut groups = BTreeMap::new();
        for record in &found {
            let post = Post::from_record(record)?;
            if access.check(Action::Read, &subject(&post)).is_ok() {
                groups.insert(post.id, post.translation_group);
            }
        }
        if let Some(unknown) = given.iter().find(|id| !groups.contains_key(id)) {
            return Err(Error::Invalid(format!("there's no entry {unknown} to put in a menu")));
        }
        replace(wanted, &groups);
        Ok(())
    }
}

fn replace(items: &mut [MenuItem], groups: &BTreeMap<Id, Id>) {
    for item in items {
        if let Goes::Entry(id) = &mut item.to
            && let Some(group) = groups.get(id)
        {
            *id = *group;
        }
        replace(&mut item.items, groups);
    }
}

fn leads_to(access: &Access, group: Id, versions: &[Post], main: &LanguageTag, languages: &[LanguageTag]) -> LeadsTo {
    let best = versions
        .iter()
        .min_by_key(|post| (post.status == PostStatus::Trash, post.language != *main, post.id));
    let is_seen = |post: &&Post| post.status == PostStatus::Publish;
    let left_out = match best {
        _ if versions.iter().any(|post| is_seen(&post)) => None,
        None => Some(LeftOut::Deleted),
        Some(best) if best.status == PostStatus::Trash => Some(LeftOut::InTrash),
        Some(_) => Some(LeftOut::NotPublished),
    };
    let may_see = |post: &&Post| access.check(Action::Read, &subject(post)).is_ok();
    let title = best.filter(may_see).map(|post| post.title.clone());
    let there: BTreeSet<_> = versions.iter().filter(is_seen).map(|post| &post.language).collect();
    LeadsTo {
        entry: best.map_or(group, |post| post.id),
        post_type: best.map(|post| post.post_type.clone()).unwrap_or_default(),
        titles: versions
            .iter()
            .filter(|post| post.status != PostStatus::Trash)
            .filter(may_see)
            .map(|post| (post.language.clone(), post.title.clone()))
            .collect(),
        title: title.unwrap_or_default(),
        left_out,
        missing_in: if left_out.is_some() {
            Vec::new()
        } else {
            let missing = languages.iter().filter(|tag| !there.contains(tag));
            missing.cloned().collect()
        },
    }
}
