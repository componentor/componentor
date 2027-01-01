//! A new file: for a new picture, or in place of the one that a picture has.

use super::{Library, Loaded, PictureView};
use crate::access::{Access, Action, Caller, PictureSubject};
use crate::changeset::conflict;
use crate::content::media::{EarlierFile, PictureCopy, name_from};
use crate::content::{Picture, PictureFile};
use crate::files::FileKey;
use crate::operations::{Host, until_written};
use crate::ports::Storage;
use crate::query::{Filter, Query, Target};
use crate::record::{Kind, Record, Scalar};
use crate::{Error, Guard, Id, Result};

/// What an uploaded file is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Incoming {
    /// A new picture, from a file with this name.
    New(String),
    /// The picture that gets it in place of its own.
    For(Id),
    /// A video for this picture, which is then what is seen until the video plays.
    Film(Id),
}

/// What became of an uploaded file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    /// The picture that has it.
    pub view: PictureView,
    /// Whether the site had the same file already. Then the uploaded one isn't used, and its files can go.
    pub already: bool,
}

/// The pictures outside the trash whose file is this one.
fn same_file(hash: &str) -> Query {
    Query::new(Kind::Media)
        .column_eq("hash", Scalar::Text(hash.into()))
        .filter(Filter::IsNull(Target::Column("trashed_at".into())))
        .limit(1)
}

impl<S: Storage, H: Host> Library<'_, S, H> {
    /// Whether the caller may upload this. Asked before the file is received, and again when it's saved.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when they may not, and [`Error::NotFound`] or [`Error::Invalid`] when the picture
    /// can't get another file.
    pub async fn may_upload(&self, caller: &Caller, incoming: &Incoming) -> Result<()> {
        self.check_upload(caller, incoming).await.map(|_| ())
    }

    async fn check_upload(&self, caller: &Caller, incoming: &Incoming) -> Result<(Access, Option<Loaded>)> {
        match incoming {
            Incoming::New(_) => {
                let access = self.access(caller).await?;
                access.check_picture(Action::UploadPicture, PictureSubject::default())?;
                Ok((access, None))
            }
            Incoming::For(id) | Incoming::Film(id) => {
                let (access, loaded) = self.load_for(caller, *id, Action::ReplacePicture).await?;
                loaded.not_in_trash()?;
                Ok((access, Some(loaded)))
            }
        }
    }

    /// Finish an upload whose file the site has already, before any work is done with it (decision 16). `hash` is
    /// the SHA-256 of the file. `None` when it's new.
    ///
    /// A new picture is then the one that has the file. A picture that had the file before gets it back.
    ///
    /// # Errors
    ///
    /// The same as [`may_upload`](Self::may_upload).
    pub async fn save_known(&self, caller: &Caller, incoming: &Incoming, hash: &str) -> Result<Option<Saved>> {
        until_written!(self.try_known(caller, incoming, hash))
    }

    async fn try_known(&self, caller: &Caller, incoming: &Incoming, hash: &str) -> Result<Option<Saved>> {
        let (access, before) = self.check_upload(caller, incoming).await?;
        if matches!(incoming, Incoming::Film(_)) {
            return Ok(None);
        }
        let already = |view| Some(Saved { view, already: true });
        let Some(before) = before else {
            let found = self.storage.query(&same_file(hash)).await?.records.pop();
            let found = found.map(Loaded::from).transpose()?;
            return Ok(found.and_then(|found| already(PictureView::new(&access, &found))));
        };
        if before.picture.file.hash == hash {
            return Ok(already(PictureView::new(&access, &before)));
        }
        let mut earlier = self.earlier(before.picture.id).await?.into_iter();
        let Some(same) = earlier.find(|(earlier, _)| earlier.file.hash == hash) else {
            return Ok(None);
        };
        let view = self.swap(&access, &before, &same.0, &same.1).await?;
        Ok(already(view))
    }

    /// Save a file whose original and copies are written, and whose key is set aside. With `room`, only if all
    /// pictures take at most that many bytes then.
    ///
    /// # Errors
    ///
    /// The same as [`may_upload`](Self::may_upload), and [`Error::NoRoom`] when there's no room for it.
    /// [`Error::NotFound`] also says that the key isn't set aside any more.
    pub async fn save(
        &self,
        caller: &Caller,
        incoming: &Incoming,
        file: &PictureFile,
        room: Option<u64>,
    ) -> Result<Saved> {
        until_written!(async {
            // Someone may have uploaded the same file a moment ago.
            if let Some(known) = self.try_known(caller, incoming, &file.hash).await? {
                return Ok(known);
            }
            let (access, before) = self.check_upload(caller, incoming).await?;
            let mut builder = self.builder(access.actor(), before.iter().map(|before| &before.record))?;
            match (&before, incoming) {
                (Some(before), _) => {
                    builder.does(before.picture.id, "replace");
                    builder.fields_are_checked(Kind::Media, before.picture.id);
                    put_away(&mut builder, &before.picture)?;
                    let mut after = before.picture.clone();
                    after.file = file.clone();
                    builder.update(&before.record, after.write_into(before.record.clone()))?;
                }
                (None, Incoming::New(name)) => {
                    let id = builder.new_id()?;
                    builder.does(id, "upload");
                    let picture = Picture {
                        id,
                        name: name_from(name, file.format),
                        description: String::new(),
                        decorative: false,
                        caption: String::new(),
                        uploader: Some(access.user()),
                        trashed_at: None,
                        file: file.clone(),
                    };
                    builder.insert(picture.to_record())?;
                    // Two people with the same file at the same moment: the second one finds the first one's.
                    let refused = conflict(Kind::Media, id);
                    builder.require(Guard::new(same_file(&file.hash), vec![id], refused))?;
                }
                (None, Incoming::For(_) | Incoming::Film(_)) => return Err(Error::NotFound),
            }
            builder.take(file.key.clone(), room);
            let view = self.written(&access, &builder)?.ok_or(Error::NotFound)?;
            self.storage.apply(&builder.build()).await?;
            Ok(Saved { view, already: false })
        })
    }

    /// The key of the file that a picture has now, for a video that is to lie beside it.
    ///
    /// # Errors
    ///
    /// The same as [`may_upload`](Self::may_upload).
    pub async fn film_place(&self, caller: &Caller, id: Id) -> Result<FileKey> {
        let (_, before) = self.check_upload(caller, &Incoming::Film(id)).await?;
        before.map(|before| before.picture.file.key).ok_or(Error::NotFound)
    }

    /// Give a picture the video that was written beside its file `key`, or take away the one that it has.
    ///
    /// # Errors
    ///
    /// The same as [`may_upload`](Self::may_upload), [`Error::NoRoom`] when all of them would take more than `room` bytes, and
    /// [`Error::ReadAgain`] when the picture has got another file meanwhile.
    pub async fn save_film(
        &self,
        caller: &Caller,
        id: Id,
        film: Option<(&FileKey, &PictureCopy)>,
        room: Option<u64>,
    ) -> Result<PictureView> {
        until_written!(async {
            let (access, before) = self.load_for(caller, id, Action::ReplacePicture).await?;
            before.not_in_trash()?;
            let mut after = before.picture.clone();
            after.file.film = None;
            if let Some((key, film)) = film {
                if *key != after.file.key {
                    return Err(Error::ReadAgain(
                        "the picture has got another file since. Send the video again".into(),
                    ));
                }
                let needed = self.storage.space_used().await?.saturating_add(film.bytes);
                if let Some(most) = room.filter(|most| needed > *most) {
                    return Err(Error::NoRoom { needed, most });
                }
                after.file.film = Some(film.clone());
            }
            self.write(&access, &before, &after, "film", Vec::new()).await
        })
    }

    /// Give a picture an earlier file again. The one that it has now becomes an earlier one, with 30 days of its own.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, and [`Error::NotFound`] when the file is gone.
    pub async fn bring_back(&self, caller: &Caller, id: Id, earlier: Id) -> Result<PictureView> {
        until_written!(async {
            let (access, before) = self.load_for(caller, id, Action::ReplacePicture).await?;
            before.not_in_trash()?;
            let mut files = self.earlier(id).await?.into_iter();
            let (file, row) = files.find(|(file, _)| file.id == earlier).ok_or(Error::NotFound)?;
            self.swap(&access, &before, &file, &row).await
        })
    }

    async fn swap(&self, access: &Access, before: &Loaded, file: &EarlierFile, row: &Record) -> Result<PictureView> {
        let mut builder = self.builder(access.actor(), [&before.record, row])?;
        builder.does(before.picture.id, "bring_back");
        builder.fields_are_checked(Kind::Media, before.picture.id);
        put_away(&mut builder, &before.picture)?;
        builder.delete(row)?;
        let mut after = before.picture.clone();
        after.file = file.file.clone();
        builder.update(&before.record, after.write_into(before.record.clone()))?;
        let view = self.written(access, &builder)?.ok_or(Error::NotFound)?;
        self.storage.apply(&builder.build()).await?;
        Ok(view)
    }
}

/// Keep the file that `picture` has now as an earlier one.
fn put_away<C: crate::ports::Clock, R: crate::ports::Rng>(
    builder: &mut crate::ChangeSetBuilder<'_, C, R>,
    picture: &Picture,
) -> Result<()> {
    let earlier = EarlierFile {
        id: builder.new_id()?,
        picture: picture.id,
        file: picture.file.clone(),
    };
    builder.insert(earlier.to_record())?;
    Ok(())
}
