//! A picture as JSON. It's made here and not in the core, because only the server knows the addresses of its files.

use componentor_core::Id;
use componentor_core::content::PictureFile;
use componentor_core::operations::Uses;
use componentor_core::operations::library::{EarlierView, FoundPictures, PictureDetails, PictureView};
use serde_json::{Value as Json, json};

/// Where the copies of a file are.
#[derive(Debug, Clone, Copy)]
pub enum Copies<'a> {
    /// Where visitors get them too.
    Public(&'a PictureFile),
    /// Where only people who work here get them: the picture is in the trash.
    InTrash(Id),
    /// The same for a file that the picture had before.
    Earlier(Id, Id),
}

impl<'a> Copies<'a> {
    #[must_use]
    pub const fn of(view: &'a PictureView) -> Self {
        if view.picture.trashed_at.is_some() {
            Self::InTrash(view.picture.id)
        } else {
            Self::Public(&view.picture.file)
        }
    }

    /// The address of the copy with this name.
    #[must_use]
    pub fn address(self, name: &str) -> String {
        match self {
            Self::Public(file) => format!("/media/{}/{name}", file.key.as_str()),
            Self::InTrash(id) => format!("/api/v1/media/{id}/copies/{name}"),
            Self::Earlier(id, earlier) => format!("/api/v1/media/{id}/copies/{name}?earlier={earlier}"),
        }
    }
}

fn file(file: &PictureFile, copies: Copies<'_>) -> Json {
    let copy = |copy: &componentor_core::content::media::PictureCopy| {
        json!({
            "address": copies.address(&copy.name),
            "kind": copy.kind.as_str(),
            "width": copy.width,
            "height": copy.height,
            "bytes": copy.bytes,
        })
    };
    json!({
        "film": file.film.as_ref().map(copy),
        "format": file.format.as_str(),
        "bytes": file.bytes,
        "stored_bytes": file.stored_bytes(),
        "width": file.width,
        "height": file.height,
        "hidden": file.hidden.iter().map(|hidden| hidden.as_str()).collect::<Vec<_>>(),
        "copies": file.copies.iter().map(copy).collect::<Json>(),
    })
}

/// A picture in the library.
#[must_use]
pub fn picture(view: &PictureView) -> Json {
    let picture = &view.picture;
    let trash = view
        .gone_at()
        .zip(picture.trashed_at)
        .map(|(gone_at, since)| json!({ "since": since.unix_millis(), "gone_at": gone_at.unix_millis() }));
    json!({
        "id": picture.id.to_string(),
        "version": view.version,
        "name": picture.name,
        "description": picture.description,
        "decorative": picture.decorative,
        "caption": picture.caption,
        "uploaded_by": picture.uploader.map(|id| id.to_string()),
        "uploaded_at": view.created_at.unix_millis(),
        "changed_at": view.changed_at.unix_millis(),
        "trash": trash,
        "file": file(&picture.file, Copies::of(view)),
        "allowed": view.allowed.iter().map(|action| action.as_str()).collect::<Vec<_>>(),
    })
}

/// A page of a list.
#[must_use]
pub fn found(found: &FoundPictures) -> Json {
    json!({
        "pictures": found.pictures.iter().map(picture).collect::<Json>(),
        "next": found.next,
        "previous": found.previous,
    })
}

/// What uses a picture, an icon or a font, or any of several.
#[must_use]
pub fn uses(uses: &Uses) -> Json {
    let entry = |used: &componentor_core::operations::EntryUse| {
        json!({
            "id": used.entry.to_string(),
            "type": used.post_type,
            "title": used.title,
            "status": used.status.as_str(),
            "unpublished_changes": used.is_changed,
        })
    };
    let menu = |(id, name): &(Id, String)| json!({ "id": id.to_string(), "name": name });
    json!({
        "entries": uses.entries.iter().map(entry).collect::<Json>(),
        "menus": uses.menus.iter().map(menu).collect::<Json>(),
        "design": uses.design,
        "others": uses.others,
    })
}

/// A file that a picture had before.
#[must_use]
pub fn earlier(id: Id, earlier: &EarlierView) -> Json {
    json!({
        "id": earlier.id.to_string(),
        "file": file(&earlier.file, Copies::Earlier(id, earlier.id)),
        "replaced_at": earlier.replaced_at.unix_millis(),
        "gone_at": earlier.gone_at.unix_millis(),
    })
}

/// Everything about one picture.
#[must_use]
pub fn details(details: &PictureDetails) -> Json {
    let id = details.view.picture.id;
    json!({
        "picture": picture(&details.view),
        "used_in": uses(&details.used_in),
        "earlier": details.earlier.iter().map(|one| earlier(id, one)).collect::<Json>(),
    })
}
