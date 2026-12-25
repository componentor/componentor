//! One picture: what it shows, where it's used, and the file behind it.

use componentor_core::access::Action;
use componentor_core::content::media::CopyKind;
use componentor_core::operations::library::{EarlierView, PictureView};
use componentor_core::{Actor, ActorKind, Id};
use fluent_bundle::FluentArgs;
use laravel::config::config;
use laravel::prelude::*;
use serde::Serialize;

use super::super::content::{Desk, Names, When, caller, no, user_of};
use super::super::visit::Visit;
use super::view::{One, Shot, Used, days_left, format_name, hidden};
use super::{LIBRARY, page_of};
use crate::api::ServerHost;
use crate::config::pictures::Pictures;
use crate::media::Copies;

/// The file of a picture.
#[derive(Debug, Serialize)]
struct File {
    /// Another one when the file is replaced.
    key: String,
    #[serde(flatten)]
    shot: Shot,
    /// The size of the original, in pixels.
    pixels: (u32, u32),
    /// The largest copy that moves.
    moving: Option<String>,
    format: &'static str,
    size: String,
    hidden: Option<&'static str>,
    copies: Vec<Copy>,
}

#[derive(Debug, Serialize)]
struct Copy {
    width: u32,
    size: String,
    moves: bool,
}

impl File {
    fn new(visit: &Visit, view: &PictureView) -> Self {
        let file = &view.picture.file;
        let copies = Copies::of(view);
        let moving = file.copies.iter().rfind(|copy| copy.kind == CopyKind::Moving);
        Self {
            key: file.key.as_str().to_owned(),
            shot: Shot::large(file, copies),
            pixels: (file.width, file.height),
            moving: moving.map(|copy| copies.address(&copy.name)),
            format: format_name(file.format),
            size: visit.language.size(file.bytes),
            hidden: hidden(file),
            copies: file
                .copies
                .iter()
                .map(|copy| Copy {
                    width: copy.width,
                    size: visit.language.size(copy.bytes),
                    moves: copy.kind == CopyKind::Moving,
                })
                .collect(),
        }
    }
}

/// A file that the picture had before.
#[derive(Debug, Serialize)]
struct Earlier {
    id: String,
    shot: Shot,
    when: When,
    days: i64,
}

impl Earlier {
    fn new(visit: &Visit, host: &ServerHost, picture: Id, earlier: &EarlierView) -> Self {
        Self {
            id: earlier.id.to_string(),
            shot: Shot::small(&earlier.file, Copies::Earlier(picture, earlier.id)),
            when: When::new(visit, earlier.replaced_at),
            days: days_left(host, earlier.gone_at),
        }
    }
}

/// What an AI tool wrote about the picture, when nobody has changed anything since.
#[derive(Debug, Serialize)]
struct Written {
    change: String,
    by: String,
}

pub async fn show(
    Params(id): Params<String>,
    host: Inject<ServerHost>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    visit.follow().await?;
    let Ok(id) = id.parse::<Id>() else {
        return visit.missing().await;
    };
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let (library, me) = (desk.library(), caller(person));
    let found = match library.get(&me, id).await {
        Ok(found) => found,
        Err(error) => return no(&visit, error, LIBRARY).await,
    };
    let view = &found.view;
    // What an AI tool did is marked, and what it wrote last can be taken back right here.
    let is_tool = |by: &&Actor| by.kind == ActorKind::McpClient;
    let uploaded_with = found.uploaded_by().filter(is_tool);
    let written = found
        .history
        .first()
        .filter(|last| last.is_about_texts() && is_tool(&&last.by));
    let acted_for = [uploaded_with, written.map(|last| &last.by)].into_iter().flatten();
    let names = Names::of(acted_for.filter_map(user_of).chain(view.picture.uploader)).await?;
    let whose = |by: &Actor| {
        let tool = by.tool.clone().unwrap_or_default();
        let name = user_of(by).map(|user| names.get(user)).unwrap_or_default();
        visit.text_with(
            "connection-of",
            &FluentArgs::from_iter([("tool", tool), ("name", name)]),
        )
    };
    let in_trash = view.picture.trashed_at.is_some();
    let around = if in_trash {
        None
    } else {
        Some(library.neighbors(&me, view).await?)
    };
    let may = |action| view.allowed.contains(&action);
    let earlier = found
        .earlier
        .iter()
        .map(|one| Earlier::new(&visit, desk.host(), id, one))
        .collect::<Vec<_>>();
    let data = data! {
        base => LIBRARY,
        one => One::new(&visit, person, &names, view)?,
        uploaded_with => uploaded_with.map(whose).transpose()?,
        written => written.map(|last| Ok::<_, laravel::Error>(Written {
            change: last.change.to_string(),
            by: whose(&last.by)?,
        })).transpose()?,
        version => view.version,
        may_change => may(Action::ChangePicture) && !in_trash,
        may_replace => may(Action::ReplacePicture) && !in_trash,
        largest => config().section::<Pictures>().megabytes,
        may_trash => may(Action::TrashPicture) && !in_trash,
        may_restore => may(Action::RestorePicture) && in_trash,
        may_delete => may(Action::DeletePicture) && in_trash,
        original => may(Action::ChangePicture).then(|| format!("/api/v1/media/{id}/original")),
        newer => around.and_then(|around| around.newer).map(page_of),
        older => around.and_then(|around| around.older).map(page_of),
        in_trash, days => view.gone_at().map_or(0, |until| days_left(desk.host(), until)),
        file => File::new(&visit, view),
        used => Used::new(&visit, person, &desk, &found.used_in).await?,
        // One in the trash comes back first.
        earlier => if in_trash { Vec::new() } else { earlier },
    };
    visit.page("media.picture", data).await
}
