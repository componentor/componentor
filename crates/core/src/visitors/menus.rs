//! The menus that visitors see (record 0013).
//!
//! What an item leads to is looked up each time. So a link always has the title and the address that the page has now,
//! and there is none to a page that isn't there.

use std::collections::{BTreeMap, BTreeSet};

use super::{Spot, Visitors};
use crate::content::menu::{Goes, LOCATIONS, Location, MenuItem, Placement, Shows, Usual, entries};
use crate::content::{Menu, PostStatus, all, all_with_ids};
use crate::page::is_link;
use crate::ports::Storage;
use crate::query::{Filter, Query, Target};
use crate::record::{Kind, Scalar};
use crate::{Id, LanguageTag, Result};

/// A link in a menu, as visitors get it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// What it's called. `None` for the front page without a name of its own, which has one in each language.
    pub name: Option<String>,
    /// Where it leads: on the site, not encoded, or somewhere else as it was written.
    pub address: String,
    /// Whether the address is of something on this site, and still has to be encoded.
    pub is_ours: bool,
    /// Those under it.
    pub links: Vec<Self>,
}

/// The entries that items lead to in one language, by their translation groups: title and address.
type Found = BTreeMap<Id, (String, String)>;

impl<S: Storage> Visitors<'_, S> {
    /// The menu of each location, by its name. One that shows nothing isn't there. `instead` is a draft that somebody
    /// previews at a location.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn menus(
        &self,
        tag: &LanguageTag,
        instead: Option<(&str, &[MenuItem])>,
    ) -> Result<BTreeMap<&'static str, Vec<Link>>> {
        let chosen = self.chosen(tag).await?;
        let mut trees: BTreeMap<&'static str, &[MenuItem]> = BTreeMap::new();
        let mut menus = BTreeMap::new();
        for (location, tree) in &chosen {
            let tree = match (instead, tree) {
                (Some((name, draft)), _) if name == location.name => Some(draft),
                (_, Tree::Menu(menu)) => Some(menu.live.as_slice()),
                (_, Tree::Nothing) => None,
                (_, Tree::Usual) => {
                    if let Usual::Pages(limit) = location.usual {
                        let pages = self.pages(tag, limit).await?.into_iter();
                        let link = |(name, address)| Link {
                            name: Some(name),
                            address,
                            is_ours: true,
                            links: Vec::new(),
                        };
                        menus.insert(location.name, pages.map(link).collect());
                    }
                    None
                }
            };
            if let Some(tree) = tree {
                trees.insert(location.name, tree);
            }
        }
        let groups: BTreeSet<Id> = trees.values().flat_map(|tree| entries(tree)).collect();
        let found = self.found(groups, tag).await?;
        for (name, tree) in trees {
            menus.insert(name, self.links(tree, tag, &found));
        }
        menus.retain(|_, links: &mut Vec<Link>| !links.is_empty());
        Ok(menus)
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
                target: Target::Column("translation_group".into()),
                values: groups.iter().copied().map(Scalar::Id).collect(),
            })
            .column_eq("status", Scalar::Text(PostStatus::Publish.as_str().into()))
            .column_eq("language", Scalar::Text(tag.as_str().to_owned()))
            .limit(crate::query::MAX_LIMIT);
        let columns = ["type", "title", "slug", "parent_id", "translation_group"];
        let rows = self.storage.rows(&query, &columns).await?;
        let places = rows.iter().map(|row| Spot::of(row, tag.clone())).collect();
        for (row, address) in rows.iter().zip(self.addresses(places).await?) {
            if let (Some(address), Some(group)) = (address, row.id_in("translation_group")) {
                found.insert(group, (row.text("title").unwrap_or_default().to_owned(), address));
            }
        }
        Ok(found)
    }

    fn links(&self, items: &[MenuItem], tag: &LanguageTag, found: &Found) -> Vec<Link> {
        let mut links = Vec::new();
        for item in items {
            let under = self.links(&item.items, tag, found);
            let own = item.names.get(tag).cloned();
            let link = match &item.to {
                Goes::Entry(group) => found.get(group).map(|(title, address)| {
                    let name = own.unwrap_or_else(|| title.clone());
                    (Some(name), address.clone(), true)
                }),
                Goes::Front => self.front(tag).map(|address| (own, address, true)),
                // It was checked when it was written here. What came with a restore or an import wasn't.
                Goes::Address(address) if !is_link(address) => None,
                Goes::Address(address) => {
                    let other = || {
                        item.names
                            .get(&self.main)
                            .or_else(|| item.names.values().next())
                            .cloned()
                    };
                    Some((own.or_else(other), address.clone(), false))
                }
            };
            match link {
                Some((name, address, is_ours)) => links.push(Link {
                    name,
                    address,
                    is_ours,
                    links: under,
                }),
                // The pages under it are still there.
                None => links.extend(under),
            }
        }
        links
    }
}

/// What a location shows.
enum Tree {
    Menu(Menu),
    Nothing,
    Usual,
}
