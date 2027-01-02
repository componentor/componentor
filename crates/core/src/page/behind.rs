//! What is behind what is inside a section or a container: a picture or a pattern, a video, and colors on top of them (record
//! 0005, step 7).
//!
//! It's a part of the [style](super::style), so it's changed, copied and undone like the rest of a style, and a version that
//! doesn't know it keeps it. From below it's the color, the gradient, the picture, the video, and what is on top of those.
//!
//! A picture that fills the place is a real `<img>`, so a browser finds it early, takes a copy that fits the window, and waits
//! with one that is far down. Only a pattern is one in the CSS, which has no other way to repeat it.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde_json::{Map, Value as Json};

use super::element::Film;
use super::extra::Extra;
use super::picture::{Drawn, Pictures};
use super::render::escape_all;
use super::style::{Fill, NOTHING, Said, Screens, Sheet, WIDTHS, get, put};
use super::{Element, Fetch, Look, Page};
use crate::design::Number;
use crate::{Id, css};

const PICTURE: &str = "backPicture";
const VIDEO: &str = "backVideo";
const OVERLAY: &str = "overlay";
/// How wide a picture that fills a place is, as `sizes` in HTML. On a phone the place is often higher than the picture, which is
/// wider than the window then.
fn sizes(screens: Screens) -> String {
    format!("(width<{}px) 200vw, 100vw", screens.phone)
}

/// Whether `text` says which video it is: an address, or one of the site's own.
pub(super) fn is_video(text: &str) -> bool {
    Film::read(text).is_some()
}

impl<'a> Said<'a> {
    /// What it says on each width that isn't `none`, each thing once, with the widths that it's for.
    fn each<T: PartialEq>(self, read: impl Fn(usize) -> Option<T>) -> Vec<(T, [bool; WIDTHS.len()])> {
        let mut found: Vec<(T, [bool; WIDTHS.len()])> = Vec::new();
        for index in 0..WIDTHS.len() {
            let Some(one) = read(index) else { continue };
            match found.iter_mut().find(|(other, _)| *other == one) {
                Some((_, widths)) => widths[index] = true,
                None => {
                    let mut widths = [false; WIDTHS.len()];
                    widths[index] = true;
                    found.push((one, widths));
                }
            }
        }
        found
    }

    /// Its picture, or what is seen of its video before that plays.
    fn picture(self, index: usize) -> Option<Id> {
        let own = || match Film::read(self.word(index, VIDEO)?)? {
            Film::Own(id) => Some(id),
            Film::Outside(_) => None,
        };
        self.word(index, PICTURE).and_then(|id| id.parse().ok()).or_else(own)
    }

    fn is_tile(self, index: usize) -> bool {
        self.word(index, "backFit") == Some("tile")
    }

    /// Where a picture is: one of nine places, or exactly.
    fn place(self, index: usize) -> String {
        let place = self.choice(index, "backPosition").unwrap_or("50% 50%");
        let (x, y) = place.split_once(' ').unwrap_or((place, place));
        let x = self.word(index, "backX").unwrap_or(x);
        let y = self.word(index, "backY").unwrap_or(y);
        format!("{x} {y}")
    }

    fn faint(self, index: usize) -> String {
        let part = self.get(index, "backOpacity").and_then(Json::as_f64);
        let is_said = self.has("backOpacity");
        match part {
            _ if !is_said => String::new(),
            part => format!(";opacity:{}", Number(part.unwrap_or(100.0) / 100.0)),
        }
    }
}

/// `css` on the widths that something is for, and nothing on the others.
fn on(widths: [bool; WIDTHS.len()], css: impl Fn(usize) -> String) -> [String; WIDTHS.len()] {
    let is_everywhere = widths.iter().all(|is_there| *is_there);
    std::array::from_fn(|index| match widths[index] {
        true if is_everywhere => css(index),
        // After a width that didn't show it.
        true => match css(index) {
            css if css.is_empty() => "display:block".into(),
            css => format!("display:block;{css}"),
        },
        false => "display:none".into(),
    })
}

/// The class for an element that has something behind it, and the HTML of that, which comes first in it. `at_once` is
/// whether it's probably on the screen at once.
pub(super) struct Behind {
    pub html: String,
    /// The website that the video is from.
    pub outside: Option<&'static str>,
    /// Whether there's a video of the site's own.
    pub is_own: bool,
}

/// What an element needs that can have something behind it.
pub(super) struct Place<'a> {
    pub said: Said<'a>,
    /// Whether it's probably on the screen at once.
    pub at_once: bool,
    /// A name that nothing else on the page has.
    pub key: &'a str,
    /// What the button says that shows a video, and what comes before the name of the website that it's from.
    pub words: [&'a str; 2],
}

impl Place<'_> {
    pub fn behind(&self, look: &Look<'_>, sheet: &mut Sheet<'_>) -> Option<Behind> {
        let says = self.said;
        if ![PICTURE, VIDEO, OVERLAY].iter().any(|name| says.has(name)) {
            return None;
        }
        let all = 0..WIDTHS.len();
        let mut inside = String::new();
        self.pictures(says, look, sheet, &mut inside);
        let films = says.each(|index| {
            let film = Film::read(says.word(index, VIDEO)?)?;
            // A picture of the site can have lost its video.
            let is_there = |film: &Film<'_>| match film {
                Film::Own(id) => look.pictures.film(*id).is_some(),
                Film::Outside(_) => true,
            };
            Some(film).filter(is_there)
        });
        let mut outside = None;
        // Whoever builds sees the picture. Nothing moves there, and nobody asks anybody for a video.
        for (film, widths) in films.iter().filter(|_| !look.ids) {
            let mut classes = "b-film".to_owned();
            if says.word(first_with(says, *film), "backPause") == Some("hidden") {
                classes.push_str(" b-alone");
            }
            sheet.each_width(&on(*widths, |_| String::new()), &mut classes);
            outside = outside.or(film.outside());
            self.film(says, *film, &classes, look.pictures, &mut inside);
        }
        let fills = all.clone().map(|index| says.word(index, OVERLAY).and_then(Fill::read));
        let fills: Vec<_> = fills
            .map(|fill| fill.map_or_else(|| NOTHING.to_owned(), |fill| fill.css()))
            .collect();
        if fills.iter().any(|fill| fill != NOTHING) {
            let mut classes = String::new();
            sheet.each_width(
                &std::array::from_fn(|index| format!("background-image:{}", fills[index])),
                &mut classes,
            );
            let _ = write!(inside, "<div class=\"{classes}\"></div>");
        }
        if inside.is_empty() {
            return None;
        }
        sheet.extra(Extra::Behind);
        let slow = if super::motion::is_slow(says.definition, says.style) {
            " m-frame"
        } else {
            ""
        };
        let mut html = format!("<div class=\"b-back{slow}\" aria-hidden=\"true\">{inside}</div>");
        if !films.is_empty() && !look.ids {
            sheet.extra(Extra::Film);
            let key = self.key;
            let _ = write!(
                html,
                "<input class=\"b-stop stop\" type=\"checkbox\" id=\"film-{key}\"><label class=\"b-label\" for=\"film-{key}\"><span>"
            );
            escape_all(look.stop.unwrap_or("Stop"), &mut html);
            html.push_str("</span></label>");
            if let Some(site) = films.iter().find_map(|(film, _)| film.site()) {
                let [show, from] = self.words;
                html.push_str("<button class=\"b-ask\" type=\"button\">");
                escape_all(show, &mut html);
                html.push_str(" <small>");
                escape_all(from, &mut html);
                let _ = write!(html, " {site}</small></button>");
            }
        }
        let is_own = films.iter().any(|(film, _)| film.outside().is_none());
        Some(Behind { html, outside, is_own })
    }

    fn pictures(&self, says: Said<'_>, look: &Look<'_>, sheet: &mut Sheet<'_>, html: &mut String) {
        let shown = |index: usize| says.picture(index).filter(|id| look.pictures.file(*id).is_some());
        // The same one can be a pattern on one width, and fill the place on another.
        for (id, widths) in says.each(|index| shown(index).filter(|_| says.is_tile(index))) {
            let Some(address) = look.pictures.address(id) else {
                continue;
            };
            let css = |index| {
                let width = says.word(index, "backWidth").unwrap_or("auto");
                let repeat = says.choice(index, "backRepeat").unwrap_or("repeat");
                // The address is made of an id and the name of a copy, never of what somebody wrote.
                format!(
                    "background:url({address}) {}/{width} auto {repeat}{}",
                    says.place(index),
                    says.faint(index)
                )
            };
            let mut classes = String::new();
            sheet.each_width(&on(widths, css), &mut classes);
            let _ = write!(html, "<div class=\"{classes}\"></div>");
        }
        let fills = |index: usize| shown(index).filter(|_| !says.is_tile(index));
        let widths: [bool; WIDTHS.len()] = std::array::from_fn(|index| fills(index).is_some());
        let Some(widest) = (0..WIDTHS.len()).find_map(fills) else {
            return;
        };
        let css = |index| {
            let fit = says.choice(index, "backFit").unwrap_or("cover");
            format!(
                "object-fit:{fit};object-position:{}{}",
                says.place(index),
                says.faint(index)
            )
        };
        let mut classes = String::new();
        sheet.each_width(&on(widths, css), &mut classes);
        // One that some widths don't have is only fetched where it's seen.
        let is_first = self.at_once && widths.iter().all(|is_there| *is_there);
        let screens = look.styles.screens();
        let sizes = sizes(screens);
        let draw = |id: Id| Drawn::still(look.pictures, id, &sizes);
        let Some(drawn) = draw(widest) else { return };
        let img = drawn.img(&classes, if is_first { Fetch::First } else { Fetch::Near });
        let mut sources = String::new();
        for index in (1..WIDTHS.len()).rev() {
            let other = fills(index).filter(|id| fills(index - 1) != Some(*id) || !sources.is_empty());
            if let Some((drawn, below)) = other.and_then(draw).zip(screens.below(index)) {
                let _ = write!(sources, "<source media=\"(width<{below}px)\"{}>", drawn.set());
            }
        }
        if sources.is_empty() {
            html.push_str(&img);
        } else {
            let _ = write!(html, "<picture>{sources}{img}</picture>");
        }
    }

    fn film(&self, says: Said<'_>, film: Film<'_>, classes: &str, pictures: &Pictures, html: &mut String) {
        let index = first_with(says, film);
        let seconds = |name: &str| {
            says.get(index, name)
                .and_then(Json::as_f64)
                .filter(|second| *second > 0.0)
        };
        let (from, to) = (seconds("backStart"), seconds("backEnd"));
        // An end before the start would be a video that never plays.
        let to = to.filter(|to| *to > from.unwrap_or_default());
        let mut data = String::new();
        for (name, second) in [("from", from), ("to", to)] {
            if let Some(second) = second {
                let _ = write!(data, " data-{name}=\"{second}\"");
            }
        }
        match film {
            Film::Outside(video) => {
                let player = video.behind(from, to);
                let _ = write!(html, "<div class=\"{classes}\" data-src=\"");
                escape_all(&player, html);
                // Then the other website hears of everybody who opens the page, which is for whoever builds it to choose.
                if says.word(index, "backPlays") == Some("by-itself") {
                    data.push_str(" data-by-itself=\"\"");
                }
                let _ = write!(html, "\"{data}></div>");
            }
            Film::Own(id) => {
                if let Some(address) = pictures.film(id) {
                    let repeats = if data.is_empty() { " loop" } else { "" };
                    let _ = write!(
                        html,
                        "<video class=\"{classes}\" src=\"{address}\" muted playsinline{repeats} preload=\"none\"{data}></video>"
                    );
                }
            }
        }
    }
}

impl Element {
    /// The pictures that its style shows, on any width.
    pub(super) fn pictures_behind(&self) -> impl Iterator<Item = Id> {
        ids_behind(&self.style)
    }
}

/// The widest screen that has this video, which says how it plays.
fn first_with(says: Said<'_>, film: Film<'_>) -> usize {
    (0..WIDTHS.len())
        .find(|index| says.word(*index, VIDEO).and_then(Film::read) == Some(film))
        .unwrap_or_default()
}

/// The pictures in a style as it's stored, and the videos of the site's own, which are among them.
pub(super) fn ids_behind(style: &Map<String, Json>) -> impl Iterator<Item = Id> {
    let widths = WIDTHS.iter().filter_map(|width| style.get(*width)?.as_object());
    widths.flat_map(|says| {
        [PICTURE, VIDEO]
            .into_iter()
            .filter_map(|name| says.get(name)?.as_str()?.parse().ok())
    })
}

impl Page {
    /// Every picture that it uses: those in elements, those behind others and those in CSS.
    pub fn picture_ids(&self) -> impl Iterator<Item = Id> {
        let behind = self.elements().flat_map(Element::pictures_behind);
        let in_css = self.elements().filter_map(Element::css).flat_map(css::pictures_in);
        self.pictures().map(|placed| placed.id).chain(behind).chain(in_css)
    }

    /// Take the pictures `gone` away from behind its elements. What is on top of them and inside the elements stays.
    pub(crate) fn lose_behind(&mut self, gone: &BTreeSet<Id>) {
        fn lose(elements: &mut [Element], gone: &BTreeSet<Id>) {
            for element in elements {
                for width in WIDTHS {
                    for name in [PICTURE, VIDEO] {
                        let name = format!("{width}.{name}");
                        let id = get(&element.style, &name).and_then(|id| id.as_str()?.parse::<Id>().ok());
                        if id.is_some_and(|id| gone.contains(&id)) {
                            put(&mut element.style, &name, None);
                        }
                    }
                }
                element.slots.values_mut().for_each(|inside| lose(inside, gone));
            }
        }
        lose(&mut self.root, gone);
    }
}
