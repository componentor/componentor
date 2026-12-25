//! A picture as someone sees it.

use std::collections::{BTreeMap, BTreeSet};

use super::trash::points_at;
use super::{Library, Loaded, PictureChange, kept_until};
use crate::access::{Access, Action, Caller, PictureSubject};
use crate::content::media::{CopyKind, ORIGINAL};
use crate::content::{Picture, PictureFile, PostStatus, all_with_ids};
use crate::files::FilePath;
use crate::operations::{Content, Host};
use crate::ports::Storage;
use crate::record::{Kind, Record};
use crate::{Actor, Error, Id, Result, Timestamp};

/// How many of the entries that use a picture are named.
const MOST_NAMED: usize = 20;

/// A picture in the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PictureView {
    /// The picture.
    pub picture: Picture,
    /// Goes up by one with every change.
    pub version: u64,
    /// When it was uploaded.
    pub created_at: Timestamp,
    /// When it last changed.
    pub changed_at: Timestamp,
    /// What the caller may do with it. Of [`Action::PICTURES`].
    pub allowed: Vec<Action>,
}

impl PictureView {
    pub(super) fn new(access: &Access, loaded: &Loaded) -> Self {
        Self {
            picture: loaded.picture.clone(),
            version: loaded.record.version,
            created_at: loaded.record.created_at,
            changed_at: loaded.record.updated_at,
            allowed: access.allowed_with(loaded.subject()),
        }
    }

    /// When the clean-up deletes it, if it's in the trash.
    #[must_use]
    pub fn gone_at(&self) -> Option<Timestamp> {
        self.picture.trashed_at.map(kept_until)
    }
}

/// What a picture is called, where it's only mentioned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PictureCalled {
    /// Its name. The last one, if it's gone.
    pub name: String,
    /// Whether it still exists. In the trash counts.
    pub is_there: bool,
}

/// An entry that uses a picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PictureUse {
    /// The entry.
    pub entry: Id,
    /// Its type, such as `page`.
    pub post_type: String,
    /// Its title. The newest there is.
    pub title: String,
    /// Where it stands.
    pub status: PostStatus,
    /// Whether it has changes that aren't published. Always `false` when the caller may not see that.
    pub is_changed: bool,
}

/// What uses a picture.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Uses {
    /// The first entries that the caller may read.
    pub entries: Vec<PictureUse>,
    /// How many more there are: those after the first, and those that the caller may not read. Above 1,000 it says
    /// 1,000.
    pub others: usize,
}

/// A file that a picture had before, and can get again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlierView {
    /// Its id, to bring it back by.
    pub id: Id,
    /// The file.
    pub file: PictureFile,
    /// When another file took its place.
    pub replaced_at: Timestamp,
    /// When it's deleted.
    pub gone_at: Timestamp,
}

/// Everything about one picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PictureDetails {
    /// The picture.
    pub view: PictureView,
    /// What uses it.
    pub used_in: Uses,
    /// Its earlier files, newest first. Empty for whoever may not replace it.
    pub earlier: Vec<EarlierView>,
    /// What was done to it, the last first.
    pub history: Vec<PictureChange>,
}

impl PictureDetails {
    /// Who uploaded it, and with what. `None` when that isn't known.
    #[must_use]
    pub fn uploaded_by(&self) -> Option<&Actor> {
        let first = self.history.last()?;
        (first.action.as_deref() == Some("upload")).then_some(&first.by)
    }
}

impl<S: Storage, H: Host> Library<'_, S, H> {
    /// A picture, with what uses it and what it was before.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see pictures, and [`Error::NotFound`] when there's none.
    pub async fn get(&self, caller: &Caller, id: Id) -> Result<PictureDetails> {
        let (access, loaded) = self.load_for(caller, id, Action::UsePicture).await?;
        let view = PictureView::new(&access, &loaded);
        let earlier = if view.allowed.contains(&Action::ReplacePicture) {
            self.earlier(id).await?
        } else {
            Vec::new()
        };
        Ok(PictureDetails {
            view,
            history: self.changes(id).await?,
            used_in: self.uses(&access, &[id]).await?,
            earlier: earlier
                .into_iter()
                .map(|(earlier, record)| EarlierView {
                    id: earlier.id,
                    file: earlier.file,
                    replaced_at: record.created_at,
                    gone_at: kept_until(record.created_at),
                })
                .collect(),
        })
    }

    /// What pictures are called, and whether they still exist, also those that are deleted for good.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see pictures.
    pub async fn called(
        &self,
        caller: &Caller,
        ids: impl IntoIterator<Item = Id>,
    ) -> Result<BTreeMap<Id, PictureCalled>> {
        let ids: BTreeSet<Id> = ids.into_iter().collect();
        let mut called = BTreeMap::new();
        if ids.is_empty() {
            return Ok(called);
        }
        self.access(caller)
            .await?
            .check_picture(Action::UsePicture, PictureSubject::default())?;
        let mut gone = ids.clone();
        for record in all_with_ids(self.storage, Kind::Media, ids).await? {
            let name = Picture::from_record(&record)?.name;
            gone.remove(&record.id);
            called.insert(record.id, PictureCalled { name, is_there: true });
        }
        for id in gone {
            let Some(last) = self.storage.history(Kind::Media, id).await?.pop() else {
                continue;
            };
            let Some(revision) = self.storage.revision(Kind::Media, id, last.number).await? else {
                continue;
            };
            let name = Picture::from_record(&Record::from_snapshot(&revision.snapshot)?)?.name;
            called.insert(id, PictureCalled { name, is_there: false });
        }
        Ok(called)
    }

    /// What uses any of these pictures. Each entry counts once.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see pictures.
    pub async fn used_in(&self, caller: &Caller, pictures: &[Id]) -> Result<Uses> {
        let access = self.access(caller).await?;
        access.check_picture(Action::UsePicture, PictureSubject::default())?;
        self.uses(&access, pictures).await
    }

    async fn uses(&self, access: &Access, pictures: &[Id]) -> Result<Uses> {
        let rows = self
            .storage
            .rows(&points_at(pictures), &["from_kind", "from_id"])
            .await?;
        // An entry and its working copy have the same id, and count once.
        let users: BTreeSet<Id> = rows.iter().filter_map(|row| row.id_in("from_id")).collect();
        let entries = rows.iter().filter(|row| {
            let kind = row.text("from_kind").unwrap_or_default();
            kind == Kind::Post.as_str() || kind == Kind::Draft.as_str()
        });
        let entries: BTreeSet<Id> = entries.filter_map(|row| row.id_in("from_id")).collect();
        let content = Content::new(self.storage, self.host);
        let mut named = Vec::new();
        for entry in entries.into_iter().take(MOST_NAMED) {
            let known = content.known(access, entry).await?;
            if let Some((known, version)) = known.and_then(|known| known.version.map(|version| (known, version))) {
                named.push(PictureUse {
                    entry,
                    status: known.status,
                    is_changed: version.has_draft(),
                    post_type: known.post_type,
                    title: known.title,
                });
            }
        }
        Ok(Uses {
            others: users.len() - named.len(),
            entries: named,
        })
    }

    /// Where the original is, and what to call it when it's saved. `earlier` is the one of an earlier file.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not change the picture or is an AI tool, and
    /// [`Error::NotFound`] when there's no such file.
    pub async fn original(&self, caller: &Caller, id: Id, earlier: Option<Id>) -> Result<(String, FilePath)> {
        let (access, loaded) = self.load_for(caller, id, Action::ChangePicture).await?;
        if access.is_ai() {
            // It can say where a photo was taken, which no copy does.
            let reason = "only people get the original. Look at a copy instead".into();
            return Err(access.refuse_picture(Action::ChangePicture, loaded.subject(), reason));
        }
        let name = loaded.picture.name.clone();
        let file = self.file(loaded, earlier).await?;
        Ok((file.format.file_name(&name), file.key.file(ORIGINAL)?))
    }

    /// What a copy is, and where it is. For those who may see the library, also when visitors can't get it,
    /// because the picture is in the trash or the file is an earlier one.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see pictures, and [`Error::NotFound`] when there's no such
    /// copy.
    pub async fn copy(&self, caller: &Caller, id: Id, earlier: Option<Id>, name: &str) -> Result<(CopyKind, FilePath)> {
        let action = if earlier.is_some() {
            Action::ReplacePicture
        } else {
            Action::UsePicture
        };
        let (_, loaded) = self.load_for(caller, id, action).await?;
        let file = self.file(loaded, earlier).await?;
        let copy = file.copy(name).ok_or(Error::NotFound)?;
        Ok((copy.kind, file.key.file(&copy.name)?))
    }

    async fn file(&self, loaded: Loaded, earlier: Option<Id>) -> Result<PictureFile> {
        let Some(earlier) = earlier else {
            return Ok(loaded.picture.file);
        };
        let files = self.earlier(loaded.picture.id).await?;
        let mut files = files.into_iter().map(|(file, _)| file);
        files
            .find(|file| file.id == earlier)
            .map(|found| found.file)
            .ok_or(Error::NotFound)
    }
}
