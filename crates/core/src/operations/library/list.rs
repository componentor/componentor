//! Lists of pictures.

use super::{Library, Loaded, PictureView};
use crate::access::{Action, Caller, PictureSubject};
use crate::content::Picture;
use crate::operations::Host;
use crate::operations::find::{MAX_LOOKED_AT, Rows, Way, page_size, search_for, way_and_place, write_place};
use crate::operations::matches::folded;
use crate::ports::Storage;
use crate::query::{Cursor, Filter, Query, Target};
use crate::record::{Kind, Scalar};
use crate::{Error, Id, Result};

/// Which pictures to list.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FindPictures {
    /// Only those with this in their name or description, in any case.
    pub search: Option<String>,
    /// Only those that lack a description, and aren't only decoration.
    pub without_description: bool,
    /// Only those that this person uploaded.
    pub uploader: Option<Id>,
    /// Those in the trash, the last one put there first. Otherwise all others, the last one uploaded first.
    pub trash: bool,
    /// How many, 1 to 100. 20 when nobody says.
    pub limit: Option<u32>,
    /// Where the page before this one ended, from [`FoundPictures::next`].
    pub after: Option<String>,
    /// Where the page after this one began, from [`FoundPictures::previous`]. Not together with `after`.
    pub before: Option<String>,
}

/// One page of a list.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FoundPictures {
    /// The pictures. Can be fewer than asked for while there are more.
    pub pictures: Vec<PictureView>,
    /// Where the next page starts. `None` when this is the last.
    pub next: Option<String>,
    /// Where the page before this one ends. `None` when this is the first.
    pub previous: Option<String>,
}

/// How many pictures there are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Counts {
    /// Outside the trash.
    pub all: u64,
    /// Of those, how many lack a description and aren't only decoration.
    pub without_description: u64,
    /// In the trash.
    pub trash: u64,
}

/// The pictures next to one in the library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Neighbors {
    /// The one that was uploaded after it.
    pub newer: Option<Id>,
    /// The one that was uploaded before it.
    pub older: Option<Id>,
}

fn has(picture: &Picture, search: &str) -> bool {
    let wanted = folded(search);
    [&picture.name, &picture.description]
        .iter()
        .any(|text| folded(text).contains(&wanted))
}

impl<S: Storage, H: Host> Library<'_, S, H> {
    /// How many pictures there are.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`](crate::Error::Refused) when the caller may not see pictures.
    pub async fn counts(&self, caller: &Caller) -> Result<Counts> {
        let access = self.access(caller).await?;
        access.check_picture(Action::UsePicture, PictureSubject::default())?;
        let all = FindPictures::default();
        let without_description = FindPictures {
            without_description: true,
            ..all.clone()
        };
        let trash = FindPictures {
            trash: true,
            ..all.clone()
        };
        Ok(Counts {
            all: self.storage.count(&query(&all, None)).await?,
            without_description: self.storage.count(&query(&without_description, None)).await?,
            trash: self.storage.count(&query(&trash, None)).await?,
        })
    }

    /// The pictures before and after one that isn't in the trash.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`](crate::Error::Refused) when the caller may not see pictures.
    pub async fn neighbors(&self, caller: &Caller, view: &PictureView) -> Result<Neighbors> {
        let access = self.access(caller).await?;
        access.check_picture(Action::UsePicture, PictureSubject::default())?;
        let next = async |way: Way| {
            let place = (view.created_at, view.picture.id);
            let mut query = query(&FindPictures::default(), None);
            query = query.order_by("created_at", way == Way::Down).limit(1);
            query = query.after(Cursor(vec![Scalar::Timestamp(place.0), Scalar::Id(place.1)]));
            let rows = self.storage.rows(&query, &[]).await?;
            Ok::<_, Error>(rows.first().map(|row| row.id))
        };
        Ok(Neighbors {
            newer: next(Way::Up).await?,
            older: next(Way::Down).await?,
        })
    }

    /// List or search the pictures.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`](crate::Error::Refused) when the caller may not see pictures, and
    /// [`Error::Invalid`](crate::Error::Invalid) when what is asked for makes no sense.
    pub async fn list(&self, caller: &Caller, find: &FindPictures) -> Result<FoundPictures> {
        let access = self.access(caller).await?;
        access.check_picture(Action::UsePicture, PictureSubject::default())?;
        let limit = page_size(find.limit)?;
        let (way, from) = way_and_place(find.after.as_deref(), find.before.as_deref())?;
        let search = find.search.as_deref().map(search_for).transpose()?.flatten();

        // Nothing changes in the trash, so the last change is when it was put there.
        let column = if find.trash { "updated_at" } else { "created_at" };
        let mut rows = Rows::new(query(find, search.as_deref()), column, way, from);
        let mut pictures = Vec::new();
        let (mut last, mut first, mut more, mut looked_at) = (None, None, false, 0);
        while let Some(place) = rows.first(self.storage).await? {
            if pictures.len() == limit || looked_at == MAX_LOOKED_AT {
                more = true;
                break;
            }
            looked_at += 1;
            last = Some(place);
            let Some(record) = rows.take() else { break };
            let loaded = Loaded::from(record)?;
            // Databases disagree about upper and lower case, so this has the last word.
            if search.as_deref().is_none_or(|search| has(&loaded.picture, search)) {
                first = first.or(Some(place));
                pictures.push(PictureView::new(&access, &loaded));
            }
        }
        let (last, first) = (last.map(write_place), first.map(write_place));
        Ok(match way {
            Way::Down => FoundPictures {
                pictures,
                next: last.filter(|_| more),
                previous: find.after.clone().and_then(|after| first.or(Some(after))),
            },
            Way::Up => {
                pictures.reverse();
                FoundPictures {
                    pictures,
                    next: first.or_else(|| find.before.clone()),
                    previous: last.filter(|_| more),
                }
            }
        })
    }
}

fn query(find: &FindPictures, search: Option<&str>) -> Query {
    let trashed = Target::Column("trashed_at".into());
    let mut query = Query::new(Kind::Media).filter(if find.trash {
        Filter::IsNotNull(trashed)
    } else {
        Filter::IsNull(trashed)
    });
    if find.without_description {
        query = query
            .column_eq("description", Scalar::Text(String::new()))
            .column_eq("decorative", Scalar::Bool(false));
    }
    if let Some(uploader) = find.uploader {
        query = query.column_eq("uploader_id", Scalar::Id(uploader));
    }
    if let Some(search) = search {
        let may = |column: &str| Filter::MayContain {
            column: column.into(),
            text: search.into(),
        };
        query = query.filter(Filter::Any(vec![may("name"), may("description")]));
    }
    query
}
