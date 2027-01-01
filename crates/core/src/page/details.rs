//! Small things about how an element looks that are more than one line of CSS (record 0005, step 7): a frame with a gap, a
//! picture that goes out to the edge of the window, and icons in place of the points of a list.

use std::fmt::Write as _;

use super::extra::Extra;
use super::picture::Look;
use super::style::{NOTHING, Said, Screens, Sheet, WIDTHS, add, css_value};
use crate::icons::Icon;

/// The parts of a frame.
pub(super) const FRAME: [&str; 3] = ["frameWidth", "frameColor", "frameGap"];
const MARGINS: [(&str, &str); 4] = [
    ("marginBlockStart", "margin-block-start"),
    ("marginBlockEnd", "margin-block-end"),
    ("marginInlineStart", "margin-inline-start"),
    ("marginInlineEnd", "margin-inline-end"),
];

/// A frame around an element with a gap between the two. It's drawn outside of the element, which makes room for it on every side
/// where nobody has chosen a margin. `index` is the width.
pub(super) fn frame(said: Said<'_>, index: usize, css: &mut String) {
    let length = |name: &str| said.word(index, name).unwrap_or("0");
    let (width, gap) = (length("frameWidth"), length("frameGap"));
    let color = said
        .get(index, "frameColor")
        .and_then(|color| css_value("borderColor", color));
    let color = color.unwrap_or_else(|| "var(--color-line)".into());
    if !css.is_empty() {
        css.push(';');
    }
    let _ = write!(css, "outline:{width} solid {color};outline-offset:{gap}");
    if said.definition.name == "core/picture" {
        // It's as round as the picture in it.
        css.push_str(";border-radius:var(--round,var(--radius-m))");
    }
    let room = match (width, gap) {
        ("0", _) => "0".to_owned(),
        (width, "0") => width.to_owned(),
        (width, gap) => format!("calc({width} + {gap})"),
    };
    for (name, margin) in MARGINS {
        if said.get(index, name).is_none() {
            let _ = write!(css, ";{margin}:{room}");
        }
    }
}

/// The classes for a picture that goes out to the edge of the window.
pub(super) fn reach(said: Said<'_>, sheet: &mut Sheet<'_>, classes: &mut String) {
    let sides: [Option<&str>; WIDTHS.len()] = std::array::from_fn(|index| match said.word(index, "reach") {
        Some("half-start") => Some("0"),
        Some("half-end") => Some("50%"),
        _ => None,
    });
    if sides.iter().all(Option::is_none) {
        return;
    }
    sheet.extra(Extra::Reach);
    for (side, class) in sides.iter().zip(["r-wide", "r-tablet", "r-phone"]) {
        if side.is_some() {
            add(class, classes);
        }
    }
    let css = [0, 1].map(|index| sides[index].map(|side| format!("--reach:{side}")).unwrap_or_default());
    let [wide, tablet] = css;
    sheet.each_width(&[wide, tablet.clone(), tablet], classes);
}

/// The icon before each point of a list. It's the same on every width.
pub(super) fn bullet<'a>(said: Said<'_>, look: &Look<'a>) -> Option<Icon<'a>> {
    let icon = (0..WIDTHS.len()).find_map(|index| said.word(index, BULLET))?;
    look.icons.find(icon).filter(|_| icon != NOTHING)
}

/// How wide a picture with a width of its own is, as `sizes` in HTML. None when it's as wide as what it's in.
pub(super) fn sizes(said: Said<'_>, usual: &str, screens: Screens) -> Option<String> {
    let on: [Option<String>; WIDTHS.len()] = std::array::from_fn(|index| {
        if said.word(index, "reach").is_some_and(|side| side != "inside") {
            return Some(if index == 2 { "100vw" } else { "50vw" }.into());
        }
        let lengths = ["width", "maxWidth"].map(|name| said.word(index, name));
        // The others depend on what is around it.
        let length = lengths
            .into_iter()
            .flatten()
            .find(|text| ["px", "rem"].iter().any(|unit| text.ends_with(unit)));
        length.map(|length| format!("min({length}, 100vw)"))
    });
    if on.iter().all(Option::is_none) {
        return None;
    }
    let mut sizes = String::new();
    let [wide, tablet, phone] = on.map(|one| one.unwrap_or_default());
    // `usual` can have conditions of its own, so it can only be the last.
    let is_usual = wide.is_empty();
    if !phone.is_empty() && (phone != tablet || is_usual) {
        let _ = write!(sizes, "(width<{}px) {phone}, ", screens.phone);
    }
    if !tablet.is_empty() && (tablet != wide || is_usual) {
        let _ = write!(sizes, "(width<{}px) {tablet}, ", screens.tablet);
    }
    sizes.push_str(if is_usual { usual } else { &wide });
    Some(sizes)
}

pub(super) const BULLET: &str = "bullet";
