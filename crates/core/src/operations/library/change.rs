//! What a picture is called and what describes it, the trash, and deleting for good.

use super::undo::check_own;
use super::{Library, Loaded, PictureView};
use crate::access::{Access, Action, Caller};
use crate::content::media::{check_name, delete};
use crate::operations::{Host, until_written};
use crate::ports::Storage;
use crate::record::{Kind, Record};
use crate::{Actor, Error, Guard, Id, Result};

/// What to change of a picture. What is `None` stays.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PictureEdit {
    /// What it's called.
    pub name: Option<String>,
    /// What it shows. A picture with a description isn't only decoration.
    pub description: Option<String>,
    /// Whether it's only decoration. Then its description is removed.
    pub decorative: Option<bool>,
    /// What is written under it.
    pub caption: Option<String>,
}

impl<S: Storage, H: Host> Library<'_, S, H> {
    /// Change a picture. `seen` is the version that the caller looked at. When someone else has changed the same
    /// parts since, nothing is done. Other parts don't matter.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, [`Error::ReadAgain`] when it has changed since, and
    /// [`Error::Invalid`] when a text is too long or the picture is in the trash.
    pub async fn change(&self, caller: &Caller, id: Id, seen: u64, edit: &PictureEdit) -> Result<PictureView> {
        let changed = until_written!(self.try_change(caller, id, seen, edit))?;
        changed.ok_or_else(|| {
            Error::ReadAgain("someone else has changed the same part since. Read the picture again".into())
        })
    }

    /// `None` when someone else changed the same parts.
    async fn try_change(&self, caller: &Caller, id: Id, seen: u64, edit: &PictureEdit) -> Result<Option<PictureView>> {
        let (access, before) = self.load_for(caller, id, Action::ChangePicture).await?;
        before.not_in_trash()?;
        let mut after = before.picture.clone();
        let mut parts: Vec<&str> = Vec::new();
        if let Some(name) = &edit.name {
            after.name = check_name(name)?;
            parts.push("name");
        }
        if let Some(caption) = &edit.caption {
            caption.trim().clone_into(&mut after.caption);
            parts.push("caption");
        }
        if edit.description.is_some() || edit.decorative.is_some() {
            let described = edit.description.as_deref().map(str::trim);
            if edit.decorative == Some(true) && described.is_some_and(|text| !text.is_empty()) {
                return Err(Error::Invalid(
                    "a picture that is only decoration has no description. Send one of the two".into(),
                ));
            }
            if let Some(text) = described {
                text.clone_into(&mut after.description);
            }
            after.decorative = edit
                .decorative
                .unwrap_or(after.decorative && after.description.is_empty());
            if after.decorative {
                after.description.clear();
            }
            parts.extend(["description", "decorative"]);
        }
        if seen != before.record.version {
            let was = self.storage.revision(Kind::Media, id, seen).await?;
            let Some(was) = was else {
                return Err(Error::ReadAgain(
                    "there's no such version of this picture. Read it again".into(),
                ));
            };
            let was = Record::from_snapshot(&was.snapshot)?;
            let wanted = after.write_into(before.record.clone());
            let clashes = |part: &&str| {
                let now = before.record.get(part);
                now != was.get(part) && now != wanted.get(part)
            };
            if parts.iter().any(clashes) {
                return Ok(None);
            }
        }
        self.write(&access, &before, &after, "change", Vec::new())
            .await
            .map(Some)
    }

    /// Move a picture to the trash. Visitors can't get it any more, and what uses it shows an empty place.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not. For an AI tool that is also when visitors see the picture, and
    /// it may not publish.
    pub async fn trash(&self, caller: &Caller, id: Id) -> Result<PictureView> {
        until_written!(async {
            let (access, before) = self.load_for(caller, id, Action::TrashPicture).await?;
            self.move_to_trash(&access, &before).await
        })
    }

    pub(super) async fn move_to_trash(&self, access: &Access, before: &Loaded) -> Result<PictureView> {
        let unseen = self.check_seen(access, before, Action::TrashPicture).await?;
        self.put_in_trash(access, before, unseen).await
    }

    /// Move a picture to the trash for someone who was asked about already, as long as the `guards` hold.
    pub(super) async fn put_in_trash(
        &self,
        access: &Access,
        before: &Loaded,
        guards: Vec<Guard>,
    ) -> Result<PictureView> {
        let mut after = before.picture.clone();
        after.trashed_at = after.trashed_at.or(Some(self.now()));
        self.write(access, before, &after, "trash", guards).await
    }

    /// Take a picture out of the trash. Everything that uses it shows it again.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not. An AI tool can only restore what it put there itself, and what
    /// visitors then see again only when it may publish.
    pub async fn restore(&self, caller: &Caller, id: Id) -> Result<PictureView> {
        until_written!(async {
            let (access, before) = self.load_for(caller, id, Action::RestorePicture).await?;
            if access.is_ai() && before.picture.trashed_at.is_some() {
                // Nothing happens to a picture in the trash. So the last change is that someone put it there.
                let last = self.changes(id).await?.into_iter().next().ok_or(Error::NotFound)?;
                check_own(&access, &before, Action::RestorePicture, &last.by)?;
            }
            self.take_from_trash(&access, &before).await
        })
    }

    pub(super) async fn take_from_trash(&self, access: &Access, before: &Loaded) -> Result<PictureView> {
        let mut after = before.picture.clone();
        after.trashed_at = None;
        let unseen = self.check_seen(access, before, Action::RestorePicture).await?;
        self.write(access, before, &after, "restore", unseen).await
    }

    /// Delete a picture in the trash for good, with its earlier files. The files themselves are only set aside to be
    /// deleted, which [`delete_unused_files`](Self::delete_unused_files) does.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, and [`Error::Invalid`] when it isn't in the trash.
    pub async fn delete(&self, caller: &Caller, id: Id) -> Result<()> {
        until_written!(async {
            let (access, before) = self.load_for(caller, id, Action::DeletePicture).await?;
            if before.picture.trashed_at.is_none() {
                return Err(Error::Invalid("move it to the trash first".into()));
            }
            self.delete_as(access.actor(), &before).await
        })
    }

    pub(super) async fn delete_as(&self, actor: Actor, before: &Loaded) -> Result<()> {
        let id = before.picture.id;
        let earlier = self.earlier(id).await?;
        let rows = std::iter::once(&before.record).chain(earlier.iter().map(|(_, row)| row));
        let mut builder = self.builder(actor, rows)?;
        builder.does(id, "delete");
        delete(self.storage, &mut builder, &before.record).await?;
        builder.leave(before.picture.file.key.clone());
        for (file, row) in earlier {
            builder.delete(&row)?;
            builder.leave(file.file.key);
        }
        self.storage.apply(&builder.build()).await?;
        Ok(())
    }
}
