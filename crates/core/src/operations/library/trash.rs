//! The trash as a whole: who put what there, and emptying it. One picture at a time is in `change`.

use std::collections::{BTreeMap, BTreeSet};

use super::clean_up::is_done;
use super::{Library, Loaded, PictureView, is_in_design};
use crate::access::{Access, Action, Caller, PictureSubject};
use crate::changeset::conflict;
use crate::content::menu::places;
use crate::content::{Menu, MenuItem, PostStatus, all};
use crate::operations::Host;
use crate::operations::uses::points_at;
use crate::ports::{ChangeQuery, Storage};
use crate::query::{Filter, MAX_LIMIT, Query, Target};
use crate::record::{Kind, Scalar};
use crate::{Actor, Guard, Id, Result, Timestamp};

/// How many pictures [`Library::empty_trash`] deletes in one call, so that no request takes forever.
const AT_ONCE: u32 = 100;
/// How many changes to read at a time when looking for who did something.
const CHANGES_AT_ONCE: u32 = 200;

/// What is worth knowing about a picture in the trash.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ThrownAway {
    /// Who put it there. `None` when that isn't kept any more.
    pub by: Option<Actor>,
    /// How many entries use it, and have an empty place now.
    pub used_in: usize,
}

/// What came of emptying the trash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Emptied {
    /// How many pictures are deleted for good.
    pub deleted: u64,
    /// Whether there are more that the caller may delete. Then they ask again.
    pub more: bool,
}

/// An entry that uses a picture.
struct Entry {
    id: Id,
    /// Whether it's the entry itself, and not only its working copy.
    live: bool,
}

/// The menus with any of these pictures in their draft or in what visitors get, by their names. A site has few menus, so
/// they are read as they are, and nothing else has to know which pictures are in them.
pub(super) async fn menus_with<S: Storage>(storage: &S, pictures: &[Id]) -> Result<Vec<Menu>> {
    let mut found = Vec::new();
    for record in all(storage, Query::new(Kind::Menu)).await? {
        let menu = Menu::from_record(&record)?;
        if has_any(&menu.items, pictures) || has_any(&menu.live, pictures) {
            found.push(menu);
        }
    }
    found.sort_by_cached_key(|menu| (menu.name.to_lowercase(), menu.id));
    Ok(found)
}

fn has_any(items: &[MenuItem], pictures: &[Id]) -> bool {
    let mut all = places(items).into_iter().filter_map(|place| place.item.extras.picture);
    all.any(|picture| pictures.contains(&picture))
}

impl<S: Storage, H: Host> Library<'_, S, H> {
    /// Check that the caller may do `action`, which moves a picture to the trash or back, also when visitors see it.
    /// For an AI tool that may not publish, this gives what must still be true when it's written: that no visitor does.
    pub(super) async fn check_seen(&self, access: &Access, picture: &Loaded, action: Action) -> Result<Vec<Guard>> {
        let Err(refused) = access.check_seen_picture(action, picture.subject()) else {
            return Ok(Vec::new());
        };
        access.check_picture(action, picture.subject())?;
        self.unseen(picture.picture.id).await?.ok_or(refused)
    }

    /// The entries that use a picture, with what is true as long as the same ones do. `None` when anything else uses it,
    /// or more than can be counted here.
    async fn entries_with(&self, picture: Id) -> Result<Option<(Vec<Entry>, Guard)>> {
        let uses = points_at(Kind::Media, &[picture]);
        let rows = self.storage.rows(&uses, &["from_kind", "from_id"]).await?;
        if rows.len() >= MAX_LIMIT as usize {
            // There can be more than these, so nobody can be sure.
            return Ok(None);
        }
        let mut entries = Vec::new();
        for row in &rows {
            let kind = row.text("from_kind").unwrap_or_default();
            let live = kind == Kind::Post.as_str();
            match row.id_in("from_id") {
                Some(id) if live || kind == Kind::Draft.as_str() => entries.push(Entry { id, live }),
                _ => return Ok(None),
            }
        }
        let same = rows.iter().map(|row| row.id).collect();
        Ok(Some((entries, Guard::new(uses, same, conflict(Kind::Media, picture)))))
    }

    /// Move a picture to the trash for the AI tool that uploaded it `at` this time and takes that back, without the
    /// permission to throw away. So nobody else may have had anything to do with it since.
    pub(super) async fn take_upload_back(
        &self,
        access: &Access,
        picture: &Loaded,
        at: Timestamp,
    ) -> Result<PictureView> {
        let (action, subject) = (Action::TrashPicture, picture.subject());
        access.check_undo_upload(subject)?;
        let others = || {
            let reason = "someone else uses it by now, so it takes the permission to move things to the trash";
            access.refuse_picture(action, subject, reason.into())
        };
        let (entries, same) = self.entries_with(picture.picture.id).await?.ok_or_else(others)?;
        let entries: BTreeSet<_> = entries.into_iter().map(|entry| entry.id).collect();
        for entry in entries {
            // Whoever changed an entry with the picture in it has it as part of their work now.
            for kind in [Kind::Post, Kind::Draft] {
                let changes = self.storage.history(kind, entry).await?;
                if changes
                    .iter()
                    .any(|one| one.created_at >= at && one.actor != access.actor())
                {
                    return Err(others());
                }
            }
        }
        let mut guards = vec![same];
        if let Err(refused) = access.check_live_picture(action, subject) {
            guards.extend(self.unseen(picture.picture.id).await?.ok_or(refused)?);
        }
        self.put_in_trash(access, picture, guards).await
    }

    /// What is true as long as nothing that visitors see uses a picture. `None` when something does.
    async fn unseen(&self, picture: Id) -> Result<Option<Vec<Guard>>> {
        let Some((entries, same)) = self.entries_with(picture).await? else {
            return Ok(None);
        };
        if is_in_design(self.storage, &[picture]).await? {
            return Ok(None);
        }
        let menus = menus_with(self.storage, &[picture]).await?;
        if menus
            .iter()
            .any(|menu| menu.is_live() && has_any(&menu.live, &[picture]))
        {
            return Ok(None);
        }
        let entries: Vec<_> = entries
            .iter()
            .filter(|entry| entry.live)
            .map(|entry| Scalar::Id(entry.id))
            .collect();
        if entries.is_empty() {
            return Ok(Some(vec![same]));
        }
        let live = PostStatus::ALL.into_iter().filter(|status| status.is_live());
        let live = Query::new(Kind::Post)
            .filter(Filter::In {
                target: Target::Column("id".into()),
                values: entries,
            })
            .filter(Filter::In {
                target: Target::Column("status".into()),
                values: live.map(|status| Scalar::Text(status.as_str().into())).collect(),
            })
            .limit(1);
        if !self.storage.rows(&live, &[]).await?.is_empty() {
            return Ok(None);
        }
        Ok(Some(vec![
            same,
            Guard::new(live, Vec::new(), conflict(Kind::Media, picture)),
        ]))
    }

    /// Who put these pictures in the trash, and how many entries miss them.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`](crate::Error::Refused) when the caller may not see pictures.
    pub async fn thrown_away(&self, caller: &Caller, pictures: &[Id]) -> Result<BTreeMap<Id, ThrownAway>> {
        let access = self.access(caller).await?;
        access.check_picture(Action::UsePicture, PictureSubject::default())?;
        let mut found: BTreeMap<Id, ThrownAway> = BTreeMap::new();
        if pictures.is_empty() {
            return Ok(found);
        }
        let rows = self
            .storage
            .rows(&points_at(Kind::Media, pictures), &["to_id", "from_id"])
            .await?;
        let users: BTreeSet<_> = rows
            .iter()
            .filter_map(|row| Some((row.id_in("to_id")?, row.id_in("from_id")?)))
            .collect();
        for (picture, _) in users {
            found.entry(picture).or_default().used_in += 1;
        }
        for menu in menus_with(self.storage, pictures).await? {
            let all = places(&menu.items).into_iter().chain(places(&menu.live));
            let its: BTreeSet<_> = all.filter_map(|place| place.item.extras.picture).collect();
            for picture in pictures.iter().filter(|picture| its.contains(picture)) {
                found.entry(*picture).or_default().used_in += 1;
            }
        }

        // Nothing happens to a picture in the trash. So the last thing that did is that someone put it there.
        let mut left: BTreeSet<Id> = pictures.iter().copied().collect();
        let mut before = None;
        while !left.is_empty() {
            let query = ChangeQuery {
                entities: Some(left.iter().copied().collect()),
                named: true,
                before,
                newest_first: true,
                limit: CHANGES_AT_ONCE,
                ..ChangeQuery::default()
            };
            let changes = self.storage.changes(&query).await?;
            let Some(last) = changes.last() else { break };
            before = Some(last.seq);
            for change in changes {
                if left.remove(&change.event.entity_id) && change.event.action.as_deref() == Some("trash") {
                    found.entry(change.event.entity_id).or_default().by = Some(change.event.actor);
                }
            }
        }
        Ok(found)
    }

    /// Delete everything in the trash for good that the caller may delete, a hundred pictures at a time. What someone
    /// restores at the same moment stays.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`](crate::Error::Refused) when the caller may not see pictures.
    pub async fn empty_trash(&self, caller: &Caller) -> Result<Emptied> {
        let access = self.access(caller).await?;
        access.check_picture(Action::UsePicture, PictureSubject::default())?;
        let trashed = Filter::IsNotNull(Target::Column("trashed_at".into()));
        let mut query = Query::new(Kind::Media).filter(trashed).limit(AT_ONCE);
        let mut done = Emptied::default();
        loop {
            let page = self.storage.query(&query).await?;
            for record in page.records {
                let loaded = Loaded::from(record)?;
                if access.check_picture(Action::DeletePicture, loaded.subject()).is_err() {
                    continue;
                }
                if done.deleted == u64::from(AT_ONCE) {
                    done.more = true;
                    return Ok(done);
                }
                done.deleted += u64::from(is_done(self.delete_as(access.actor(), &loaded).await)?);
            }
            let Some(next) = page.next else { return Ok(done) };
            query = query.after(next);
        }
    }
}
