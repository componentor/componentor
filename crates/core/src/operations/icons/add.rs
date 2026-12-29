//! Bringing icons.

use std::collections::BTreeMap;

use super::{Icons, SetView};
use crate::access::{Action, Caller};
use crate::content::icon_set::{MOST_ICONS, MOST_SETS, check_name, icons_with_ids};
use crate::content::{IconSet, OwnIcon, all, all_with_ids};
use crate::icons::Drawing;
use crate::operations::{Host, until_written};
use crate::ports::Storage;
use crate::record::Kind;
use crate::{Error, Id, Query, Result};

/// Where icons go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IntoSet {
    /// A new set with this name.
    New(String),
    /// A set that is there.
    Set(Id),
}

/// An icon that somebody brings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewIcon {
    /// What it's called.
    pub name: String,
    /// What is drawn.
    pub drawing: Drawing,
}

/// Why an icon was left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftOut {
    /// Another one that was brought together with it has the same name and is drawn in another way.
    SameName,
    /// The set has another icon with this name, and an AI tool can't change what visitors may see.
    IsThere,
    /// The set is full.
    NoRoom,
}

/// What came of bringing icons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added {
    /// The set, as it is now.
    pub set: SetView,
    /// The icons that are new, in the order that they came in.
    pub new: Vec<(Id, String)>,
    /// How many that were there already got another drawing.
    pub changed: usize,
    /// How many were there already, just as they are.
    pub same: usize,
    /// The names of those that were left out, and why.
    pub left_out: Vec<(String, LeftOut)>,
}

impl<S: Storage, H: Host> Icons<'_, S, H> {
    /// Whether the caller may bring icons. Asked before the files are read, and again when they are saved.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when they may not.
    pub async fn may_add(&self, caller: &Caller) -> Result<()> {
        self.access(caller).await?.check_icon(Action::AddIcon, None)
    }

    /// Put icons in a set. One with the name of an icon that the set has takes its place, also where it's shown. For an
    /// AI tool, such a one is left out instead.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, [`Error::NotFound`] when there's no such set, and
    /// [`Error::Invalid`] when the name can't be one, there is nothing to add, or the site has too many sets.
    pub async fn add(&self, caller: &Caller, into: &IntoSet, icons: &[NewIcon]) -> Result<Added> {
        until_written!(self.try_add(caller, into, icons))
    }

    async fn try_add(&self, caller: &Caller, into: &IntoSet, icons: &[NewIcon]) -> Result<Added> {
        let access = self.access(caller).await?;
        access.check_icon(Action::AddIcon, None)?;
        if icons.is_empty() {
            return Err(Error::Invalid("there are no icons to add".into()));
        }
        let before = match into {
            IntoSet::Set(id) => Some(self.storage.load(Kind::IconSet, *id).await?.ok_or(Error::NotFound)?),
            IntoSet::New(_) => None,
        };
        let mut builder = self.builder(&access, &before)?;
        let mut set = match (&before, into) {
            (Some(before), _) => IconSet::from_record(before)?,
            (None, IntoSet::New(name)) => {
                if self.storage.count(&Query::new(Kind::IconSet)).await? >= MOST_SETS as u64 {
                    return Err(Error::Invalid(format!("a site has at most {MOST_SETS} icon sets")));
                }
                IconSet {
                    id: builder.new_id()?,
                    name: check_name(name)?,
                    count: 0,
                }
            }
            (None, IntoSet::Set(_)) => return Err(Error::NotFound),
        };
        let there = match before {
            Some(_) => self.names(set.id).await?,
            None => Vec::new(),
        };
        set.count = there.len();
        let there: BTreeMap<_, _> = there.into_iter().map(|(name, id)| (name.to_lowercase(), id)).collect();
        let mut drawn: BTreeMap<String, &Drawing> = BTreeMap::new();
        let mut new = Vec::new();
        let mut left_out = Vec::new();
        let mut same = 0;
        let mut others = Vec::new();
        for icon in icons {
            let name = check_name(&icon.name)?;
            let key = name.to_lowercase();
            match drawn.get(&key) {
                Some(drawing) if **drawing == icon.drawing => continue,
                Some(_) => {
                    left_out.push((name, LeftOut::SameName));
                    continue;
                }
                None => {}
            }
            if let Some(id) = there.get(&key) {
                others.push((*id, name, &icon.drawing));
            } else if set.count >= MOST_ICONS {
                left_out.push((name, LeftOut::NoRoom));
                continue;
            } else {
                set.count += 1;
                new.push(OwnIcon {
                    id: builder.new_id()?,
                    set: set.id,
                    name,
                    drawing: Some(icon.drawing.clone()),
                });
            }
            drawn.insert(key, &icon.drawing);
        }
        let now = icons_with_ids(self.storage, others.iter().map(|(id, ..)| *id)).await?;
        let mut changed = Vec::new();
        for (id, name, drawing) in others {
            if now.get(&id).is_some_and(|icon| icon.drawing.as_ref() == Some(drawing)) {
                same += 1;
            } else if access.is_ai() {
                left_out.push((name, LeftOut::IsThere));
            } else {
                changed.push((id, drawing));
            }
        }
        let added = |set: IconSet| Added {
            set: SetView {
                set,
                allowed: access.allowed_with_icons(),
            },
            new: new.iter().map(|icon| (icon.id, icon.name.clone())).collect(),
            changed: changed.len(),
            same,
            left_out: left_out.clone(),
        };
        // An empty new set would say nothing about what went wrong.
        if new.is_empty() && changed.is_empty() {
            return Ok(added(set));
        }
        let is_new = before.is_none();
        builder.does(set.id, if is_new { "create" } else { "add" });
        match &before {
            Some(before) => {
                builder.update(before, set.write_into(before.clone()))?;
            }
            None => {
                builder.insert(set.to_record())?;
            }
        }
        for icon in &new {
            builder.insert(icon.to_record())?;
        }
        for record in all_with_ids(self.storage, Kind::Icon, changed.iter().map(|(id, _)| *id)).await? {
            let mut icon = OwnIcon::from_record(&record)?;
            icon.drawing = changed
                .iter()
                .find(|(id, _)| *id == record.id)
                .map(|(_, drawing)| (*drawing).clone());
            builder.update(&record, icon.write_into(record.clone()))?;
        }
        self.storage.apply(&builder.build()).await?;
        Ok(added(set))
    }

    /// Give a set another name.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, [`Error::NotFound`] when there's no such set, and
    /// [`Error::Invalid`] when the name can't be one.
    pub async fn rename(&self, caller: &Caller, id: Id, name: &str) -> Result<SetView> {
        until_written!(async {
            let access = self.access(caller).await?;
            access.check_icon(Action::ChangeIcon, Some(id))?;
            let name = check_name(name)?;
            let before = self.storage.load(Kind::IconSet, id).await?.ok_or(Error::NotFound)?;
            let mut set = IconSet::from_record(&before)?;
            if set.name != name {
                set.name = name;
                let mut builder = self.builder(&access, [&before])?;
                builder.does(id, "rename");
                builder.update(&before, set.write_into(before.clone()))?;
                self.storage.apply(&builder.build()).await?;
            }
            Ok(SetView {
                set,
                allowed: access.allowed_with_icons(),
            })
        })
    }

    /// Every icon of a set, with its drawing.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see icons.
    pub(super) async fn of_set(&self, set: Id) -> Result<Vec<crate::Record>> {
        let query = Query::new(Kind::Icon).column_eq("set_id", crate::Scalar::Id(set));
        all(self.storage, query).await
    }
}
