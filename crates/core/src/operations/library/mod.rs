//! The library of pictures: what people can do with it (record 0009, decisions 6 to 9, 16, 19 and 20).
//!
//! | Module | What it does |
//! |---|---|
//! | `view` | a picture as someone sees it, and which pages use it |
//! | `list` | lists and searches |
//! | `upload` | a new file, for a new picture or in place of an older one |
//! | `change` | names and descriptions, the trash, and deleting for good |
//! | `trash` | who put what in the trash, and emptying it |
//! | `undo` | what was done to a picture, and taking it back |
//! | `news` | what others hear about a change |
//! | `clean_up` | removes what has had its 30 days, and files that nobody uses |
//!
//! Whoever uploads writes the files first, and hands over what they are after that (decision 26). The order is always:
//!
//! 1. the key is [set aside](crate::ports::Storage::set_aside)
//! 2. the files are written under it
//! 3. a changeset takes the key and writes the row
//!
//! So a program can stop anywhere. What it leaves behind is a key that nobody took, and the clean-up finds it.

mod change;
mod clean_up;
mod list;
mod news;
mod trash;
mod undo;
mod upload;
mod view;

pub use change::PictureEdit;
pub use clean_up::CleanedUp;
pub use list::{Counts, FindPictures, FoundPictures, Neighbors};
pub use news::PictureNews;
pub use trash::{Emptied, ThrownAway};
pub use undo::PictureChange;
pub use upload::{Incoming, Saved};
pub use view::{EarlierView, PictureCalled, PictureDetails, PictureView};

use super::Host;
use crate::access::{Access, Action, Caller, PictureSubject};
use crate::content::media::EarlierFile;
use crate::content::{Picture, all, design};
use crate::ports::{Clock, Storage};
use crate::record::{Kind, Record, Scalar};
use crate::{Actor, ChangeSet, ChangeSetBuilder, Error, Guard, Id, Query, Result, Timestamp};

/// How long pictures stay in the trash, and earlier files can be brought back.
pub const DAYS_KEPT: i64 = 30;

const DAY: i64 = 24 * 60 * 60 * 1000;

/// When something that was put away at `since` can go.
fn kept_until(since: Timestamp) -> Timestamp {
    Timestamp::from_unix_millis(since.unix_millis().saturating_add(DAYS_KEPT * DAY))
}

/// The operations on pictures.
#[derive(Debug)]
pub struct Library<'a, S, H> {
    storage: &'a S,
    host: &'a H,
}

/// A picture as it was read.
struct Loaded {
    picture: Picture,
    record: Record,
}

impl Loaded {
    fn from(record: Record) -> Result<Self> {
        Ok(Self {
            picture: Picture::from_record(&record)?,
            record,
        })
    }

    const fn subject(&self) -> PictureSubject {
        PictureSubject {
            id: Some(self.picture.id),
            uploader: self.picture.uploader,
        }
    }

    fn not_in_trash(&self) -> Result<()> {
        if self.picture.trashed_at.is_some() {
            return Err(Error::Invalid("it's in the trash. Restore it first".into()));
        }
        Ok(())
    }
}

impl<'a, S: Storage, H: Host> Library<'a, S, H> {
    /// The operations on the pictures in `storage`.
    #[must_use]
    pub const fn new(storage: &'a S, host: &'a H) -> Self {
        Self { storage, host }
    }

    async fn access(&self, caller: &Caller) -> Result<Access> {
        Access::load(self.storage, caller).await
    }

    /// The picture `id`, when the caller may do `action` with it. Whoever may not see pictures isn't told whether
    /// it's there.
    async fn load_for(&self, caller: &Caller, id: Id, action: Action) -> Result<(Access, Loaded)> {
        let access = self.access(caller).await?;
        access.check_picture(Action::UsePicture, PictureSubject::default())?;
        let record = self.storage.load(Kind::Media, id).await?.ok_or(Error::NotFound)?;
        let loaded = Loaded::from(record)?;
        access.check_picture(action, loaded.subject())?;
        Ok((access, loaded))
    }

    /// The files that a picture had before, with their rows. The newest first.
    async fn earlier(&self, picture: Id) -> Result<Vec<(EarlierFile, Record)>> {
        let query = Query::new(Kind::MediaFile).column_eq("media_id", Scalar::Id(picture));
        let mut records = all(self.storage, query).await?;
        records.sort_by_key(|record| std::cmp::Reverse((record.created_at, record.id)));
        records
            .into_iter()
            .map(|record| Ok((EarlierFile::from_record(&record)?, record)))
            .collect()
    }

    /// A changeset by `actor`, after everything on `rows`.
    fn builder<'b>(
        &self,
        actor: Actor,
        rows: impl IntoIterator<Item = &'b Record>,
    ) -> Result<ChangeSetBuilder<'_, H, H>> {
        let clocks = rows.into_iter().flat_map(|row| row.clocks.values().copied());
        let hlc = self.host.tick(clocks.max())?;
        ChangeSet::builder(self.host, self.host, hlc, actor, self.host.origin())
    }

    /// Write `after` over `before`, as long as the `guards` hold, and give it as it is then.
    async fn write(
        &self,
        access: &Access,
        before: &Loaded,
        after: &Picture,
        action: &str,
        guards: Vec<Guard>,
    ) -> Result<PictureView> {
        let mut builder = self.builder(access.actor(), [&before.record])?;
        builder.does(after.id, action);
        // Its own values have nothing but its video, and no definitions of their own.
        builder.fields_are_checked(Kind::Media, after.id);
        builder.update(&before.record, after.write_into(before.record.clone()))?;
        for guard in guards {
            builder.require(guard)?;
        }
        let view = self
            .written(access, &builder)?
            .unwrap_or(PictureView::new(access, before));
        self.storage.apply(&builder.build()).await?;
        Ok(view)
    }

    /// The picture that `builder` writes.
    fn written(&self, access: &Access, builder: &ChangeSetBuilder<'_, H, H>) -> Result<Option<PictureView>> {
        let mut writes = builder.writes().iter().map(|write| &write.record);
        let record = writes.find(|record| record.kind == Kind::Media).cloned();
        let loaded = record.map(Loaded::from).transpose()?;
        Ok(loaded.map(|loaded| PictureView::new(access, &loaded)))
    }

    /// How many bytes all pictures take: with their copies, their earlier files and those in the trash.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see pictures.
    pub async fn space_used(&self, caller: &Caller) -> Result<u64> {
        let access = self.access(caller).await?;
        access.check_picture(Action::UsePicture, PictureSubject::default())?;
        self.storage.space_used().await
    }

    fn now(&self) -> Timestamp {
        Clock::now(self.host)
    }
}

/// Whether the CSS of the site has any of these pictures.
async fn is_in_design<S: Storage>(storage: &S, pictures: &[Id]) -> Result<bool> {
    let (design, _) = design::load(storage).await?;
    let there = design.pictures();
    Ok(pictures.iter().any(|picture| there.contains(picture)))
}
