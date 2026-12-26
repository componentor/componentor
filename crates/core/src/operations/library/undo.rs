//! What was done to a picture, and taking it back: what describes it, that it was uploaded, and the trash (record 0009,
//! decision 22).
//!
//! An undo is a change like any other, named after what it comes down to. It keeps what others did to other parts.
//! Another file is brought back with [`bring_back`](Library::bring_back) instead, because earlier files don't last.

use serde_json::{Value as Json, json};

use super::{Library, Loaded, PictureView};
use crate::access::{Access, Action, Caller};
use crate::content::Picture;
use crate::operations::body::actor_to_json;
use crate::operations::{Host, until_written};
use crate::ports::Storage;
use crate::record::{Kind, Record};
use crate::{Actor, Error, Id, Result, RevisionInfo, Timestamp};

/// Something that was done to a picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PictureChange {
    /// Its id, to [undo](Library::undo) it by.
    pub change: Id,
    /// The version that the picture got with it.
    pub version: u64,
    /// What was done, such as `upload` or `change`.
    pub action: Option<String>,
    /// Who did it.
    pub by: Actor,
    /// When.
    pub at: Timestamp,
}

impl PictureChange {
    /// It as JSON, like a change of an entry.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({
            "change": self.change.to_string(),
            "action": self.action,
            "by": actor_to_json(&self.by),
            "at": self.at.unix_millis(),
            "version": self.version,
        })
    }

    pub(super) fn new(info: RevisionInfo) -> Self {
        Self {
            change: info.operation_id,
            version: info.number,
            action: info.action,
            by: info.actor,
            at: info.created_at,
        }
    }

    /// Whether it changed what describes the picture, and nothing else.
    #[must_use]
    pub fn is_about_texts(&self) -> bool {
        self.action.as_deref() == Some("change")
    }
}

/// `part` without the change from `before` to `after`. `None` when someone has changed it again since.
fn take_back<'a, T: PartialEq>(now: &'a T, before: &'a T, after: &'a T) -> Option<&'a T> {
    if before == after {
        return Some(now);
    }
    (now == after || now == before).then_some(before)
}

/// The texts of `now` without the change from `before` to `after`.
fn texts_without(now: &Picture, before: &Picture, after: &Picture) -> Option<Picture> {
    // A description and "only decoration" belong together: a picture has one of them at most.
    let says = |picture: &Picture| (picture.description.clone(), picture.decorative);
    let mut wanted = now.clone();
    wanted.name.clone_from(take_back(&now.name, &before.name, &after.name)?);
    wanted
        .caption
        .clone_from(take_back(&now.caption, &before.caption, &after.caption)?);
    (wanted.description, wanted.decorative) = take_back(&says(now), &says(before), &says(after))?.clone();
    Some(wanted)
}

impl<S: Storage, H: Host> Library<'_, S, H> {
    /// What was done to a picture, the last first.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see pictures, and [`Error::NotFound`] when there's none.
    pub async fn history(&self, caller: &Caller, id: Id) -> Result<Vec<PictureChange>> {
        self.load_for(caller, id, Action::UsePicture).await?;
        self.changes(id).await
    }

    pub(super) async fn changes(&self, id: Id) -> Result<Vec<PictureChange>> {
        let infos = self.storage.history(Kind::Media, id).await?;
        Ok(infos.into_iter().rev().map(PictureChange::new).collect())
    }

    /// Take back one change of a picture, by its id from the [history](Self::history). Undoing an upload moves the
    /// picture to the trash. An AI tool can do that with its own uploads also when it may not throw anything away, as long
    /// as nobody else has changed or used the picture.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not do what the undo comes down to, or when an AI tool wants to
    /// undo what someone else did, and [`Error::ReadAgain`] when someone has changed the same part since.
    pub async fn undo(&self, caller: &Caller, id: Id, change: Id) -> Result<PictureView> {
        until_written!(self.try_undo(caller, id, change))
    }

    async fn try_undo(&self, caller: &Caller, id: Id, change: Id) -> Result<PictureView> {
        let (access, now) = self.load_for(caller, id, Action::UsePicture).await?;
        let changes = self.changes(id).await?;
        let Some(place) = changes.iter().position(|one| one.change == change) else {
            return Err(Error::Invalid(
                "this picture has no such change. Read its history again".into(),
            ));
        };
        let (since, its) = (&changes[..place], &changes[place]);
        let action = match its.action.as_deref() {
            Some("upload" | "restore") => Action::TrashPicture,
            Some("trash") => Action::RestorePicture,
            Some("change") => Action::ChangePicture,
            _ => {
                return Err(Error::Invalid(
                    "this can't be undone here. A person can bring back an earlier file, in the dashboard".into(),
                ));
            }
        };
        check_own(&access, &now, action, &its.by)?;
        let again = || Error::ReadAgain("it was changed again since. Read the picture again".into());
        match action {
            Action::ChangePicture => {
                access.check_picture(action, now.subject())?;
                now.not_in_trash()?;
                let (before, after) = (
                    self.version(id, its.version - 1).await?,
                    self.version(id, its.version).await?,
                );
                let wanted = texts_without(&now.picture, &before, &after).ok_or_else(again)?;
                self.write(&access, &now, &wanted, "change", Vec::new()).await
            }
            // What came of someone else's work isn't thrown away with an upload.
            Action::TrashPicture if since.iter().any(|one| one.by != its.by) => Err(again()),
            Action::TrashPicture => {
                let may_not_throw_away = access.check_picture(action, now.subject()).is_err();
                if may_not_throw_away && its.action.as_deref() == Some("upload") {
                    return self.take_upload_back(&access, &now, its.at).await;
                }
                self.move_to_trash(&access, &now).await
            }
            // Only the last time it was put there counts.
            _ if !since.is_empty() => Err(again()),
            _ => self.take_from_trash(&access, &now).await,
        }
    }

    /// A picture as it was at `seen`, for whoever looks at pictures.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see pictures, and [`Error::NotFound`] when there's no such
    /// version.
    pub async fn as_seen(&self, caller: &Caller, id: Id, seen: u64) -> Result<Picture> {
        self.load_for(caller, id, Action::UsePicture).await?;
        self.version(id, seen).await
    }

    async fn version(&self, id: Id, number: u64) -> Result<Picture> {
        let kept = self.storage.revision(Kind::Media, id, number).await?;
        Picture::from_record(&Record::from_snapshot(&kept.ok_or(Error::NotFound)?.snapshot)?)
    }
}

/// An AI tool can take back what it did itself, and nothing that anyone else did.
pub(super) fn check_own(access: &Access, picture: &Loaded, action: Action, by: &Actor) -> Result<()> {
    let me = access.actor();
    if !access.is_ai() || (me.kind, &me.id) == (by.kind, &by.id) {
        return Ok(());
    }
    let reason = "an AI tool can only undo what it did itself".into();
    Err(access.refuse_picture(action, picture.subject(), reason))
}
