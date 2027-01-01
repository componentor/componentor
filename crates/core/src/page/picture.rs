//! Pictures on a page, and the HTML that visitors get for them (record 0009, decisions 3 to 5, 10 and 13).
//!
//! A page only says which picture it is. What its files are is looked up when it's shown, so a picture that is replaced
//! is another one everywhere at once.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde_json::{Value as Json, json};

use super::element::{self, FromPlugins};
use super::own_icons;
use super::render::escape_all;
use super::style::{self, NamedStyles};
use super::{Element, Icons, NO_PICTURE, Page};
use crate::Id;
use crate::content::icon_set::own_icon;
use crate::content::media::{CopyKind, PictureCopy};
use crate::content::{Picture, PictureFile};

/// The copy that a browser takes when it doesn't choose one itself isn't wider than this.
const USUAL_WIDTH: u32 = 1280;

/// The pictures that something uses, as they are now. Those that are gone for good are `None`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Pictures(BTreeMap<Id, Option<Picture>>);

impl Pictures {
    /// Where nothing is used.
    pub(crate) const NONE: Self = Self(BTreeMap::new());

    /// What became of the pictures `ids`, of which `there` are left.
    #[must_use]
    pub fn new(ids: impl IntoIterator<Item = Id>, there: impl IntoIterator<Item = Picture>) -> Self {
        let mut pictures: BTreeMap<_, _> = ids.into_iter().map(|id| (id, None)).collect();
        pictures.extend(there.into_iter().map(|picture| (picture.id, Some(picture))));
        Self(pictures)
    }

    /// The picture with `id`, also when it's in the trash.
    #[must_use]
    pub fn get(&self, id: Id) -> Option<&Picture> {
        self.0.get(&id)?.as_ref()
    }

    /// The file of a picture that isn't in the trash.
    #[must_use]
    pub fn file(&self, id: Id) -> Option<&PictureFile> {
        let picture = self.get(id).filter(|picture| picture.trashed_at.is_none())?;
        Some(&picture.file)
    }

    /// The ones that are gone for good.
    pub fn gone(&self) -> impl Iterator<Item = Id> {
        self.0
            .iter()
            .filter(|(_, picture)| picture.is_none())
            .map(|(id, _)| *id)
    }

    /// Read what [`to_json`](Self::to_json) wrote, for a program that shows pages without the database. What isn't said
    /// there is empty here, and one that can't be read is left out.
    #[must_use]
    pub fn from_json(json: &Json) -> Self {
        let one = |json: &Json| {
            let id: Id = json["id"].as_str()?.parse().ok()?;
            Some((id, Picture::from_public(id, json)))
        };
        Self(json.as_array().into_iter().flatten().filter_map(one).collect())
    }

    /// These, and what `more` says about others and the same.
    pub fn extend(&mut self, more: Self) {
        self.0.extend(more.0);
    }

    /// What a program needs to show each of them: its state, its size and where its copies are. Of one in the trash only
    /// the size is told. `named` adds what they are called.
    #[must_use]
    pub fn to_json(&self, named: bool) -> Json {
        let one = |(id, picture): (&Id, &Option<Picture>)| {
            let Some(picture) = picture else {
                return json!({ "id": id.to_string(), "state": "gone" });
            };
            let file = &picture.file;
            let is_there = picture.trashed_at.is_none();
            let mut json = json!({
                "id": id.to_string(),
                "state": if is_there { "there" } else { "trash" },
                "width": file.width,
                "height": file.height,
            });
            if is_there {
                json["copies"] = file.copies.iter().map(|copy| copy_to_json(file, copy)).collect();
            }
            if named {
                json["name"] = picture.name.clone().into();
            }
            json
        };
        self.0.iter().map(one).collect()
    }
}

fn copy_to_json(file: &PictureFile, copy: &PictureCopy) -> Json {
    json!({
        "address": file.address(copy), "kind": copy.kind.as_str(), "width": copy.width, "height": copy.height,
        "bytes": copy.bytes,
    })
}

/// A picture where it's used, with what is said about it there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed<'a> {
    /// The picture.
    pub id: Id,
    /// What it shows. Empty when nobody has said, and when it's only decoration.
    pub description: &'a str,
    /// Whether it's only decoration.
    pub decorative: bool,
    /// What is written under it.
    pub caption: &'a str,
    /// Whether it's wider than the text.
    pub wide: bool,
}

impl<'a> Placed<'a> {
    /// Read the settings of an element, or the value of an image field.
    #[must_use]
    pub fn read(value: &'a serde_json::Map<String, Json>) -> Option<Self> {
        let words = |name: &str| value.get(name).and_then(Json::as_str).unwrap_or_default();
        let decorative = value.get("decorative") == Some(&Json::Bool(true));
        Some(Self {
            id: Some(words("picture")).filter(|id| *id != NO_PICTURE)?.parse().ok()?,
            description: if decorative { "" } else { words("description") },
            decorative,
            caption: words("caption").trim(),
            wide: words("width") == element::WIDTHS[1],
        })
    }

    /// Whether nobody has said what it shows, or that it's only decoration.
    #[must_use]
    pub fn lacks_description(&self) -> bool {
        !self.decorative && self.description.trim().is_empty()
    }
}

/// What the HTML of a page depends on, besides the page.
#[derive(Debug, Clone, Copy)]
pub struct Look<'a> {
    /// The pictures on it.
    pub pictures: &'a Pictures,
    /// The icons of the site's own on it.
    pub icons: &'a Icons,
    /// How wide a picture is on each screen, as `sizes` in HTML: one that is as wide as the text, and a wider one.
    pub sizes: [&'a str; 2],
    /// What the button says that stops a moving picture. `None` for a place where nothing moves, such as a list.
    pub stop: Option<&'a str>,
    /// Whether the first picture is probably on the screen at once. The others are fetched when they are near it.
    pub first_at_once: bool,
    /// The language of the page, for the few words that an element says itself.
    pub language: &'a str,
    /// Whether each element has its id in `data-block`, for a preview that marks changes.
    pub ids: bool,
    /// The named styles of the site, which elements can have the look of.
    pub styles: &'a NamedStyles,
    /// The site around it.
    pub site: &'a super::Site,
    /// What it can show of the entry that it's about, and of others.
    pub given: &'a super::Given,
    /// What plugins give elements that isn't on the page.
    pub from_plugins: &'a FromPlugins,
    /// Whether it's above or below every page, and not about the one that somebody has opened.
    pub of_site: bool,
    /// Whether the picture of an entry grows into the one on its own page, when somebody goes there.
    pub grows: bool,
    /// What says which page a form was on. Without it, nothing can be sent.
    pub sends_from: Option<&'a str>,
}

impl<'a> Look<'a> {
    /// For a page that nothing is known about: a picture can fill the whole window.
    #[must_use]
    pub const fn plain(pictures: &'a Pictures) -> Self {
        Self {
            pictures,
            icons: &own_icons::NONE,
            sizes: ["100vw", "100vw"],
            stop: Some("Stop"),
            first_at_once: true,
            language: "en",
            ids: false,
            styles: &style::NONE,
            site: &super::site::NONE,
            given: &super::value::NOTHING,
            from_plugins: &element::given::NOTHING,
            of_site: false,
            grows: false,
            sends_from: None,
        }
    }
}

impl Element {
    /// The picture that this element shows, if it's one.
    #[must_use]
    pub fn picture(&self) -> Option<Placed<'_>> {
        self.definition()
            .filter(|definition| definition.setting("picture").is_some())
            .and_then(|_| Placed::read(&self.props))
    }
}

impl Page {
    /// The pictures on it, from top to bottom.
    pub fn pictures(&self) -> impl Iterator<Item = Placed<'_>> {
        self.elements().filter_map(Element::picture)
    }
}

/// The pictures in a page as it's stored, and the icons of the site's own, without reading all of it.
pub(crate) fn ids_in(page: &Json) -> [Vec<Id>; 2] {
    fn collect(elements: Option<&Json>, found: &mut [Vec<Id>; 2]) {
        for element in elements.and_then(Json::as_array).into_iter().flatten() {
            // Every element calls them that. So one is also in use on an element whose plugin is turned off.
            let setting = |name| element.pointer(name).and_then(Json::as_str);
            found[0].extend(
                setting("/props/picture")
                    .filter(|id| *id != NO_PICTURE)
                    .and_then(|id| id.parse::<Id>().ok()),
            );
            found[1].extend(setting("/props/icon").and_then(own_icon));
            for inside in element
                .get("slots")
                .and_then(Json::as_object)
                .into_iter()
                .flat_map(|slots| slots.values())
            {
                collect(Some(inside), found);
            }
        }
    }
    let mut found = [Vec::new(), Vec::new()];
    collect(page.get("root"), &mut found);
    found
}

/// When a browser gets a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fetch {
    /// Before anything else: it's probably what the page is about.
    First,
    /// With the page.
    WithPage,
    /// When it's near what is on the screen.
    Near,
}

/// A picture as HTML, without what is around it. `key` is a name for it that nothing else on the page has.
///
/// One in the trash leaves an empty place of the same shape, so that the page doesn't change when it comes back. Of one
/// that is gone for good there's nothing.
#[must_use]
pub fn picture_html(placed: &Placed<'_>, look: &Look<'_>, key: &str, fetch: Fetch) -> String {
    let mut html = String::new();
    let Some(picture) = look.pictures.get(placed.id) else {
        return html;
    };
    let file = &picture.file;
    let (width, height) = (file.width, file.height);
    if picture.trashed_at.is_some() {
        let _ = write!(
            html,
            "<svg class=\"empty\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\" aria-hidden=\"true\"></svg>"
        );
        return html;
    }
    let sizes = look.sizes[usize::from(placed.wide)];
    let img = |kind: CopyKind, class: &str| {
        let mut html = String::new();
        let copies: Vec<&PictureCopy> = file.copies.iter().filter(|copy| copy.kind == kind).collect();
        let usual = copies.iter().rfind(|copy| copy.width <= USUAL_WIDTH).or(copies.first());
        let Some(usual) = usual else {
            return html;
        };
        let _ = write!(html, "<img{class} src=\"{}\"", file.address(usual));
        if copies.len() > 1 {
            let set: Vec<_> = copies
                .iter()
                .map(|copy| format!("{} {}w", file.address(copy), copy.width))
                .collect();
            let _ = write!(html, " srcset=\"{}\" sizes=\"{sizes}\"", set.join(", "));
        }
        let _ = write!(html, " width=\"{width}\" height=\"{height}\" alt=\"");
        escape_all(placed.description, &mut html);
        html.push('"');
        html.push_str(match fetch {
            Fetch::First => " fetchpriority=\"high\"",
            Fetch::WithPage => "",
            Fetch::Near => " loading=\"lazy\"",
        });
        html.push_str(" decoding=\"async\">");
        html
    };
    let still = file.copies.iter().find(|copy| copy.kind == CopyKind::FirstFrame);
    let moves = file.copies.iter().any(|copy| copy.kind == CopyKind::Moving);
    match still.filter(|_| moves).zip(look.stop) {
        // A box to tick needs no script, and works with a keyboard. When it's ticked, the style shows the still picture
        // and not the moving one. Whoever wants less motion gets the still one to begin with, and no button.
        Some((still, stop)) => {
            let _ = write!(
                html,
                "<div class=\"moving\"><input class=\"stop\" type=\"checkbox\" id=\"stop-{key}\"><label for=\"stop-{key}\"><span>"
            );
            escape_all(stop, &mut html);
            let _ = write!(
                html,
                "</span></label><picture class=\"moves\"><source media=\"(prefers-reduced-motion: reduce)\" srcset=\"{}\">{}</picture>{}</div>",
                file.address(still),
                img(CopyKind::Moving, ""),
                img(CopyKind::FirstFrame, " class=\"still\""),
            );
        }
        None if file.copies.iter().any(|copy| copy.kind == CopyKind::Drawing) => {
            html.push_str(&img(CopyKind::Drawing, " class=\"drawing\""));
        }
        // A moving picture where nothing moves.
        None if still.is_some() => html.push_str(&img(CopyKind::FirstFrame, "")),
        None => html.push_str(&img(CopyKind::Still, "")),
    }
    html
}
