//! What the templates show of a picture.

use componentor_core::content::media::{CopyKind, Hidden, PictureCopy, PictureFormat};
use componentor_core::content::{Picture, PictureFile};
use componentor_core::operations::Uses;
use componentor_core::operations::library::PictureView;
use componentor_core::ports::Clock as _;
use componentor_core::{Actor, Id, Timestamp};
use serde::Serialize;

use super::super::content::{Desk, Names, When, Who, caller, page_of as page_of_entry, state};
use super::super::visit::Visit;
use super::page_of;
use crate::media::Copies;
use crate::people::Person;

const DAY: i64 = 24 * 60 * 60 * 1000;

/// An image that stands still, in the sizes there are.
#[derive(Debug, Serialize)]
pub struct Shot {
    pub src: String,
    pub srcset: String,
    pub width: u32,
    pub height: u32,
}

/// The copies of `file` that stand still, from small to large.
fn still(file: &PictureFile) -> impl DoubleEndedIterator<Item = &PictureCopy> {
    file.copies.iter().filter(|copy| copy.kind != CopyKind::Moving)
}

impl Shot {
    fn new(copy: Option<&PictureCopy>, file: &PictureFile, copies: Copies<'_>) -> Self {
        let sizes: Vec<_> = still(file)
            .map(|copy| format!("{} {}w", copies.address(&copy.name), copy.width))
            .collect();
        Self {
            src: copy.map(|copy| copies.address(&copy.name)).unwrap_or_default(),
            srcset: if sizes.len() > 1 {
                sizes.join(", ")
            } else {
                String::new()
            },
            width: copy.map_or(file.width, |copy| copy.width),
            height: copy.map_or(file.height, |copy| copy.height),
        }
    }

    /// The smallest, for lists.
    pub fn small(file: &PictureFile, copies: Copies<'_>) -> Self {
        Self::new(still(file).next(), file, copies)
    }

    /// The largest, for a picture that has the page for itself.
    pub fn large(file: &PictureFile, copies: Copies<'_>) -> Self {
        Self::new(still(file).next_back(), file, copies)
    }
}

/// A picture in a list, or at the top of its own page.
#[derive(Debug, Serialize)]
#[allow(clippy::struct_excessive_bools)] // Each says something of its own about the picture.
pub struct One {
    pub id: String,
    pub link: String,
    pub name: String,
    pub description: String,
    pub caption: String,
    pub decorative: bool,
    /// What is read instead of it, where nothing else says what it is.
    pub alt: String,
    pub shot: Shot,
    pub who: Who,
    pub when: When,
    pub is_drawing: bool,
    pub moves: bool,
    pub is_tall: bool,
    /// Whether nobody has said what it shows.
    pub is_missing: bool,
    pub may_trash: bool,
    pub may_restore: bool,
}

impl One {
    pub fn new(visit: &Visit, person: &Person, names: &Names, view: &PictureView) -> laravel::Result<Self> {
        use componentor_core::access::Action;
        let Picture {
            id,
            name,
            description,
            decorative,
            caption,
            file,
            ..
        } = &view.picture;
        let in_trash = view.picture.trashed_at.is_some();
        let may = |action| view.allowed.contains(&action);
        Ok(Self {
            id: id.to_string(),
            link: page_of(*id),
            name: name.clone(),
            alt: if description.is_empty() { name } else { description }.clone(),
            description: description.clone(),
            caption: caption.clone(),
            decorative: *decorative,
            shot: Shot::small(file, Copies::of(view)),
            who: uploader(visit, person, names, view.picture.uploader)?,
            when: When::new(visit, view.created_at),
            is_drawing: file.format == PictureFormat::Svg,
            moves: moves(file),
            is_tall: file.height > file.width,
            is_missing: description.is_empty() && !decorative,
            may_trash: may(Action::TrashPicture) && !in_trash,
            may_restore: may(Action::RestorePicture) && in_trash,
        })
    }
}

pub fn moves(file: &PictureFile) -> bool {
    file.copies.iter().any(|copy| copy.kind == CopyKind::Moving)
}

fn uploader(visit: &Visit, person: &Person, names: &Names, uploader: Option<Id>) -> laravel::Result<Who> {
    let who = uploader.map(|uploader| names.who(visit, person, &Actor::user(uploader)));
    Ok(match who {
        Some(who) if !who.name.is_empty() || who.mark == "you" => who,
        // The name goes when someone is taken off the site.
        _ => Who {
            mark: "–".into(),
            name: visit.text("log-someone")?,
        },
    })
}

/// An entry or a menu that uses a picture, or the CSS of the site.
#[derive(Debug, Serialize)]
pub struct Page {
    pub title: String,
    /// Its page in the dashboard, for whoever may write in it.
    pub link: Option<String>,
    /// Where an entry stands. `None` for others.
    pub state: Option<&'static str>,
}

/// What uses a picture or an icon, or several.
#[derive(Debug, Default, Serialize)]
pub struct Used {
    pub pages: Vec<Page>,
    pub others: usize,
    pub count: usize,
}

impl Used {
    pub async fn new(visit: &Visit, person: &Person, desk: &Desk, uses: &Uses) -> laravel::Result<Self> {
        use componentor_core::access::Action;
        let mut pages = Vec::new();
        for used in &uses.entries {
            let entry = desk.content().get(&caller(person), used.entry).await.ok();
            let may_edit = entry.is_some_and(|entry| entry.allowed.contains(&Action::Edit));
            pages.push(Page {
                title: if used.title.is_empty() {
                    visit.text("no-title")?
                } else {
                    used.title.clone()
                },
                link: may_edit.then(|| page_of_entry(used.entry)),
                state: Some(state(used.status, used.is_changed)),
            });
        }
        pages.extend(uses.menus.iter().map(|(id, name)| Page {
            title: name.clone(),
            link: Some(format!("/dashboard/menus/{id}")),
            state: None,
        }));
        // Of the site's design, only its CSS can have a picture.
        if !uses.design.is_empty() {
            pages.push(Page {
                title: visit.text("css-of-site")?,
                link: None,
                state: None,
            });
        }
        Ok(Self {
            count: pages.len() + uses.others,
            others: uses.others,
            pages,
        })
    }
}

/// How many days are left until `until`. The last one counts until it's over.
pub fn days_left(host: &crate::api::ServerHost, until: Timestamp) -> i64 {
    let left = until.unix_millis() - host.now().unix_millis();
    (left.max(0) + DAY - 1) / DAY
}

pub const fn format_name(format: PictureFormat) -> &'static str {
    match format {
        PictureFormat::Jpeg => "JPEG",
        PictureFormat::Png => "PNG",
        PictureFormat::Webp => "WebP",
        PictureFormat::Gif => "GIF",
        PictureFormat::Svg => "SVG",
    }
}

/// What an original says that nobody sees, as `hidden_data()` in the templates knows it.
pub fn hidden(file: &PictureFile) -> Option<&'static str> {
    match &file.hidden[..] {
        [] => None,
        [Hidden::Place] => Some("place"),
        [Hidden::Camera] => Some("camera"),
        _ => Some("both"),
    }
}
