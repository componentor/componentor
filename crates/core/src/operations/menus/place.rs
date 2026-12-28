//! Where menus show. What is chosen here is seen at once.

use std::collections::BTreeMap;

use serde_json::{Value as Json, json};

use super::{Menus, chosen_in};
use crate::access::{Action, Caller};
use crate::changeset::conflict;
use crate::content::menu::{LOCATIONS, Location, Placement, Shows, Usual, location};
use crate::content::{Menu, all, all_with_ids, language};
use crate::operations::{Host, until_written};
use crate::ports::Storage;
use crate::record::{Kind, Record, Scalar};
use crate::{Error, Guard, LanguageTag, Query, Result};

/// What was chosen for a location.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chosen {
    /// What it is.
    pub shows: Shows,
    /// Whether visitors get it. A menu that was never published, or is in the trash, doesn't count.
    pub counts: bool,
}

/// A location, with what was chosen for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocationView {
    /// The location.
    pub location: &'static Location,
    /// For every language that has nothing of its own.
    pub everywhere: Chosen,
    /// For the languages that have something of their own.
    pub languages: BTreeMap<LanguageTag, Chosen>,
}

impl Chosen {
    const USUAL: Self = Self {
        shows: Shows::Usual,
        counts: true,
    };

    fn to_json(self) -> Json {
        json!({ "shows": self.shows.to_string(), "counts": self.counts })
    }
}

impl LocationView {
    /// It as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let mut json = self.everywhere.to_json();
        json["location"] = self.location.name.into();
        json["usual"] = match self.location.usual {
            Usual::Pages(_) => "pages",
            Usual::Nothing => "nothing",
        }
        .into();
        let languages = self.languages.iter().map(|(tag, chosen)| {
            let mut json = chosen.to_json();
            json["language"] = tag.as_str().into();
            json
        });
        json["languages"] = languages.collect();
        json
    }
}

impl<S: Storage, H: Host> Menus<'_, S, H> {
    /// The places for menus on this site, with what was chosen for each.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see menus.
    pub async fn locations(&self, caller: &Caller) -> Result<Vec<LocationView>> {
        self.access(caller).await?.check_menu(Action::UseMenu, None)?;
        let placements = self.placements().await?;
        let menus = placements.iter().filter_map(|placement| match placement.shows {
            Shows::Menu(menu) => Some(menu),
            _ => None,
        });
        let mut live = BTreeMap::new();
        for record in all_with_ids(self.storage, Kind::Menu, menus).await? {
            live.insert(record.id, Menu::from_record(&record)?.is_live());
        }
        let chosen = |placement: &Placement| Chosen {
            shows: placement.shows,
            counts: match placement.shows {
                Shows::Menu(menu) => live.get(&menu).copied().unwrap_or(false),
                _ => true,
            },
        };
        let views = LOCATIONS.iter().map(|location| {
            let mut view = LocationView {
                location,
                everywhere: Chosen::USUAL,
                languages: BTreeMap::new(),
            };
            for placement in placements.iter().filter(|one| one.location == location.name) {
                match &placement.language {
                    None => view.everywhere = chosen(placement),
                    Some(_) if placement.shows == Shows::Usual => {}
                    Some(tag) => {
                        view.languages.insert(tag.clone(), chosen(placement));
                    }
                }
            }
            view
        });
        Ok(views.collect())
    }

    /// Choose what a location shows, in one language or in all that have nothing of their own.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not publish menus, and [`Error::Invalid`] when there's no such
    /// location, language or menu, or the menu is in the trash.
    pub async fn place(
        &self,
        caller: &Caller,
        name: &str,
        language: Option<&LanguageTag>,
        shows: Shows,
    ) -> Result<Vec<LocationView>> {
        until_written!(self.try_place(caller, name, language, shows))?;
        self.locations(caller).await
    }

    async fn try_place(&self, caller: &Caller, name: &str, tag: Option<&LanguageTag>, shows: Shows) -> Result<()> {
        let menu = match shows {
            Shows::Menu(menu) => Some(menu),
            _ => None,
        };
        let access = self.access(caller).await?;
        access.check_menu(Action::PublishMenu, menu)?;
        if location(name).is_none() {
            let known: Vec<_> = LOCATIONS.iter().map(|location| location.name).collect();
            return Err(Error::Invalid(format!(
                "this site has no place for menus with that name. It has `{}`",
                known.join("` and `")
            )));
        }
        let query = Query::new(Kind::MenuLocation)
            .column_eq("location", Scalar::Text(name.to_owned()))
            .column_eq(
                "language",
                Scalar::Text(tag.map(LanguageTag::as_str).unwrap_or_default().to_owned()),
            );
        let before = self.storage.query(&query.limit(1)).await?.records.pop();
        let was = before.as_ref().map(Placement::from_record).transpose()?;
        if was.as_ref().map_or(Shows::Usual, |was| was.shows) == shows {
            return Ok(());
        }

        let mut builder = self.builder(access.actor(), &before)?;
        if let Some(tag) = tag {
            language::require(self.storage, &mut builder, tag).await?;
        }
        if let Some(menu) = menu {
            let found = self.storage.load(Kind::Menu, menu).await?;
            let found = found.ok_or_else(|| Error::Invalid("there's no such menu".into()))?;
            if Menu::from_record(&found)?.trashed_at.is_some() {
                return Err(Error::Invalid("this menu is in the trash. Restore it first".into()));
            }
            // Not deleted, and not in the trash, by someone who was quicker.
            builder.require(Guard::unchanged(&found))?;
        }
        let placement = Placement {
            id: match &was {
                Some(was) => was.id,
                None => builder.new_id()?,
            },
            location: name.to_owned(),
            language: tag.cloned(),
            shows,
        };
        builder.does(placement.id, "place");
        match &before {
            Some(before) => builder.update(before, placement.write_into(before.clone()))?,
            None => builder.insert(placement.to_record())?,
        };
        match self.storage.apply(&builder.build()).await {
            // Somebody else chose something for it at the same moment, for the first time.
            Err(Error::Duplicate { .. }) => Err(conflict(Kind::MenuLocation, placement.id)),
            applied => applied.map(|_| ()),
        }
    }

    /// The rows of the locations that a menu was chosen for.
    pub(super) async fn chosen_rows(&self, id: crate::Id) -> Result<Vec<Record>> {
        all(self.storage, chosen_in(id)).await
    }
}
