//! The menus that visitors see (record 0013).
//!
//! What an item leads to is looked up each time. So a link always has the title and the address that the page has now,
//! and there is none to a page that isn't there.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use super::{Spot, Visitors};
use crate::content::icon_set::{OwnIcon, icons_with_ids, own_icon};
use crate::content::menu::{
    Goes, LOCATIONS, Location, MenuItem, Opens, Placement, SeenBy, Shows, Usual, Viewer, entries, places,
};
use crate::content::{Menu, PostStatus, all, all_with_ids, media};
use crate::icons::{self, Icon};
use crate::page::{Pictures, is_link};
use crate::ports::Storage;
use crate::query::{Filter, Query, Target as Column};
use crate::record::{Kind, Scalar};
use crate::{Id, LanguageTag, Result};

/// An item of a menu, as visitors get it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// What it's called. `None` for the front page without a name of its own, which has one in each language.
    pub name: Option<String>,
    /// Where it leads. `None` for a heading, which always has something under it.
    pub to: Option<Target>,
    /// A short text about it.
    pub about: Option<String>,
    /// A picture of the media library. It can be gone.
    pub picture: Option<Id>,
    /// Its icon. One that is gone isn't there.
    pub icon: Option<Icon<'static>>,
    /// Whether the icon is shown without the name.
    pub icon_only: bool,
    /// Whether what is under it opens as a panel.
    pub is_panel: bool,
    /// Those under it.
    pub links: Vec<Self>,
}

/// Where a link leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// On the site, not encoded, or somewhere else as it was written.
    pub address: String,
    /// Whether the address is of something on this site, and still has to be encoded.
    pub is_ours: bool,
    /// Whether it opens in a new tab.
    pub new_tab: bool,
}

/// The entries that items lead to in one language, by their translation groups: what each is called and its address. The front page
/// has no name here when it has no title.
type Found = BTreeMap<Id, (Option<String>, String)>;

/// What each location shows, before anyone looks at it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Trees {
    trees: BTreeMap<String, Vec<MenuItem>>,
    /// Those that no one chose a menu for.
    usual: BTreeMap<String, Vec<Link>>,
    /// The address of the newest posts, for the end of a menu that no one chose, when nothing else leads there.
    pub posts: Option<String>,
}

impl Trees {
    /// Whether not everyone sees the same. Only then does it matter who looks.
    #[must_use]
    pub fn differ(&self) -> bool {
        let mut all = self.trees.values().flat_map(|tree| places(tree));
        all.any(|place| place.item.extras.seen_by != SeenBy::Everyone)
    }
}

/// Only what `viewer` sees. What is under a hidden item is hidden with it.
fn seen_by(viewer: &Viewer, items: Vec<MenuItem>) -> Vec<MenuItem> {
    let seen = items.into_iter().filter(|item| item.extras.seen_by.is_for(viewer));
    seen.map(|item| MenuItem {
        items: seen_by(viewer, item.items),
        ..item
    })
    .collect()
}

/// The pictures of the panels among these links.
fn pictures(links: &[Link]) -> BTreeSet<Id> {
    fn add(links: &[Link], found: &mut BTreeSet<Id>) {
        for link in links {
            found.extend(link.picture);
            add(&link.links, found);
        }
    }
    let mut found = BTreeSet::new();
    for link in links.iter().filter(|link| link.is_panel) {
        add(&link.links, &mut found);
    }
    found
}

impl<S: Storage> Visitors<'_, S> {
    /// The menus with these names: a location, or the id of one that a page shows by itself. A menu that visitors can't see
    /// isn't there. `instead` is a draft that somebody previews: its id, its items and its location.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn trees(
        &self,
        tag: &LanguageTag,
        names: &BTreeSet<&str>,
        instead: Option<(Id, &[MenuItem], &str)>,
    ) -> Result<Trees> {
        let mut found = Trees::default();
        let ids: BTreeSet<Id> = names.iter().filter_map(|name| name.parse().ok()).collect();
        let own = if ids.is_empty() {
            Vec::new()
        } else {
            all_with_ids(self.storage, Kind::Menu, ids).await?
        };
        for record in own {
            let menu = Menu::from_record(&record)?;
            if menu.is_live() {
                found.trees.insert(menu.id.to_string(), menu.live);
            }
        }
        if let Some((id, draft, _)) = instead.filter(|(id, ..)| names.contains(id.to_string().as_str())) {
            found.trees.insert(id.to_string(), draft.to_vec());
        }
        let instead = instead.map(|(_, items, location)| (location, items));
        let is_wanted = |location: &Location| names.contains(location.name);
        if !LOCATIONS.iter().any(is_wanted) {
            return Ok(found);
        }
        for (location, tree) in self.chosen(tag).await? {
            if !is_wanted(location) {
                continue;
            }
            let tree = match (instead, tree) {
                (Some((name, draft)), _) if name == location.name => draft.to_vec(),
                (_, Tree::Menu(menu)) => menu.live,
                (_, Tree::Nothing) => continue,
                (_, Tree::Usual) => {
                    if let Usual::Pages(limit) = location.usual {
                        let pages = self.pages(tag, limit).await?.into_iter();
                        let link = |(name, address)| Link {
                            name,
                            to: Some(Target {
                                address,
                                is_ours: true,
                                new_tab: false,
                            }),
                            about: None,
                            picture: None,
                            icon: None,
                            icon_only: false,
                            is_panel: false,
                            links: Vec::new(),
                        };
                        found.usual.insert(location.name.to_owned(), pages.map(link).collect());
                        if self.fronts.contains_key(tag) && self.has_posts(tag).await? {
                            found.posts = self.posts(tag);
                        }
                    }
                    continue;
                }
            };
            found.trees.insert(location.name.to_owned(), tree);
        }
        Ok(found)
    }

    /// Each menu by its name, as `viewer` sees it, with the pictures of the panels. One that shows nothing isn't there.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn menus(
        &self,
        tag: &LanguageTag,
        shown: Trees,
        viewer: &Viewer,
    ) -> Result<(BTreeMap<String, Vec<Link>>, Pictures)> {
        let trees: BTreeMap<_, _> = shown
            .trees
            .into_iter()
            .map(|(name, tree)| (name, seen_by(viewer, tree)))
            .collect();
        let groups: BTreeSet<Id> = trees.values().flat_map(|tree| entries(tree)).collect();
        let found = self.found(groups, tag).await?;
        let icons = trees.values().flat_map(|tree| places(tree));
        let icons = icons.filter_map(|place| own_icon(place.item.extras.icon.as_deref()?));
        let icons = icons_with_ids(self.storage, icons).await?;
        let mut menus = shown.usual;
        for (name, tree) in trees {
            menus.insert(name, self.links(&tree, tag, &found, &icons));
        }
        menus.retain(|_, links| !links.is_empty());
        let used: BTreeSet<Id> = menus.values().flat_map(|links| pictures(links)).collect();
        let used = if used.is_empty() {
            Pictures::default()
        } else {
            media::with_ids(self.storage, used).await?
        };
        Ok((menus, used))
    }

    /// What was chosen for each location. A menu that visitors can't see doesn't count, as if nobody had chosen it.
    async fn chosen(&self, tag: &LanguageTag) -> Result<Vec<(&'static Location, Tree)>> {
        let rows = all(self.storage, Query::new(Kind::MenuLocation)).await?;
        let rows: Vec<Placement> = rows.iter().map(Placement::from_record).collect::<Result<_>>()?;
        let is_for = |row: &&Placement| row.language.as_ref().is_none_or(|language| language == tag);
        let wanted = rows.iter().filter(is_for).filter_map(|row| match row.shows {
            Shows::Menu(menu) => Some(menu),
            _ => None,
        });
        let mut menus = BTreeMap::new();
        for record in all_with_ids(self.storage, Kind::Menu, wanted).await? {
            let menu = Menu::from_record(&record)?;
            if menu.is_live() {
                menus.insert(menu.id, menu);
            }
        }
        let locations = LOCATIONS.iter().map(|location| {
            let row = |language: Option<&LanguageTag>| {
                rows.iter()
                    .find(|row| row.location == location.name && row.language.as_ref() == language)
            };
            let tree = [row(Some(tag)), row(None)]
                .into_iter()
                .flatten()
                .find_map(|row| match row.shows {
                    Shows::Menu(menu) => menus.get(&menu).cloned().map(Tree::Menu),
                    Shows::Nothing => Some(Tree::Nothing),
                    Shows::Usual => None,
                });
            (location, tree.unwrap_or(Tree::Usual))
        });
        Ok(locations.collect())
    }

    /// The published version in this language of each entry.
    async fn found(&self, groups: BTreeSet<Id>, tag: &LanguageTag) -> Result<Found> {
        let mut found = Found::new();
        if groups.is_empty() {
            return Ok(found);
        }
        let query = Query::new(Kind::Post)
            .filter(Filter::In {
                target: Column::Column("translation_group".into()),
                values: groups.iter().copied().map(Scalar::Id).collect(),
            })
            .column_eq("status", Scalar::Text(PostStatus::Publish.as_str().into()))
            .column_eq("language", Scalar::Text(tag.as_str().to_owned()))
            .limit(crate::query::MAX_LIMIT);
        let columns = ["type", "title", "slug", "parent_id", "translation_group"];
        let rows = self.storage.rows(&query, &columns).await?;
        let places = rows.iter().map(|row| Spot::of(row, tag.clone())).collect();
        let addresses = self.addresses(places).await?;
        let there = rows.iter().zip(&addresses);
        let there: Vec<_> = there
            .filter_map(|(row, address)| Some((row, address.as_deref()?)))
            .collect();
        for ((row, address), name) in there.iter().zip(self.names(there.iter().copied()).await?) {
            if let Some(group) = row.id_in("translation_group") {
                found.insert(group, (name, (*address).to_owned()));
            }
        }
        Ok(found)
    }

    fn links(&self, items: &[MenuItem], tag: &LanguageTag, found: &Found, icons: &BTreeMap<Id, OwnIcon>) -> Vec<Link> {
        let mut links = Vec::new();
        for item in items {
            let under = self.links(&item.items, tag, found, icons);
            let extras = &item.extras;
            let own = item.names.get(tag).cloned();
            // What has no title to fall back on is called what it is in another language.
            let other = || {
                let names = &item.names;
                names.get(&self.main).or_else(|| names.values().next()).cloned()
            };
            let target = |address: &String, is_ours| {
                Some(Target {
                    address: address.clone(),
                    is_ours,
                    new_tab: extras.new_tab,
                })
            };
            let link = match &item.to {
                Goes::Entry(group) => found
                    .get(group)
                    .map(|(name, address)| (own.or_else(|| name.clone()), target(address, true))),
                Goes::Front => self.front(tag).map(|address| (own, target(&address, true))),
                // It was checked when it was written here. What came with a restore or an import wasn't.
                Goes::Address(address) if !is_link(address) => None,
                Goes::Address(address) => {
                    let address = self.sent_on(address).unwrap_or_else(|| address.clone());
                    Some((own.or_else(other), target(&address, false)))
                }
                Goes::Heading if under.is_empty() => continue,
                Goes::Heading => Some((own.or_else(other), None)),
            };
            match link {
                Some((name, to)) => {
                    let icon = extras.icon.as_deref().and_then(|icon| drawn(icon, icons));
                    links.push(Link {
                        icon_only: extras.icon_only && icon.is_some(),
                        name,
                        to,
                        about: extras.about.get(tag).cloned(),
                        picture: extras.picture,
                        icon,
                        is_panel: extras.opens == Opens::Panel && !under.is_empty(),
                        links: under,
                    });
                }
                // The pages under it are still there.
                None => links.extend(under),
            }
        }
        links
    }
}

/// How an icon looks. `None` when it's gone, and then the item has only its name.
fn drawn(icon: &str, own: &BTreeMap<Id, OwnIcon>) -> Option<Icon<'static>> {
    match own_icon(icon) {
        Some(id) => own
            .get(&id)?
            .drawing
            .clone()
            .map(|drawing| Icon::Own(Cow::Owned(drawing))),
        None => icons::find(icon).map(Icon::Ours),
    }
}

/// What a location shows.
enum Tree {
    Menu(Menu),
    Nothing,
    Usual,
}
