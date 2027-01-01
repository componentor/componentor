//! How much room a header takes when it stays at the top of the window, so that nothing that a link leads to comes behind it.
//!
//! A style sheet can't ask how high something is, and a page has no script. So it's worked out here from what the header is
//! made of, in lengths of the site's design. It's rather too much than too little: then there's a little more air above what
//! somebody came for, and never less than all of it.

use std::fmt::Write as _;

use serde_json::Value as Json;

use super::element::LIST_ITEM;
use super::style::{self, WIDTHS, css_value};
use super::{Element, Look, Page};

/// How high a line is that can be pressed.
const PRESSED: &str = "2.75rem";
/// How many letters there's room for on a line, for each width of a window.
const LETTERS: [usize; WIDTHS.len()] = [60, 40, 16];

impl Page {
    /// The CSS that keeps this page, which is above another and stays there, from covering what a link leads to.
    #[must_use]
    pub fn room_above(&self, look: &Look<'_>) -> String {
        let mut css = String::from("@layer page{");
        for index in 0..WIDTHS.len() {
            let all = sum(self.root.iter().map(|element| height(element, look, index)));
            // Whatever is in it, there's room under it.
            let rule = format!("html{{scroll-padding-block-start:min({all} + .5rem,60vh)}}");
            let _ = match look.styles.screens().below(index) {
                None => write!(css, "{rule}"),
                Some(below) => write!(css, "@media (width<{below}px){{{rule}}}"),
            };
        }
        css.push('}');
        css
    }
}

fn sum(all: impl Iterator<Item = String>) -> String {
    let all: Vec<String> = all.collect();
    match all.len() {
        0 => "0px".into(),
        1 => all.concat(),
        _ => format!("({})", all.join(" + ")),
    }
}

fn highest(all: impl Iterator<Item = String>) -> String {
    let all: Vec<String> = all.collect();
    match all.len() {
        0 => "0px".into(),
        1 => all.concat(),
        _ => format!("max({})", all.join(",")),
    }
}

fn height(element: &Element, look: &Look<'_>, index: usize) -> String {
    let inside = || element.children().map(|child| height(child, look, index));
    let Some(definition) = element.definition() else {
        return sum(inside());
    };
    let named = look.styles.look_of(element.style.get(style::NAMED), &element.ty);
    let says = |name: &str| style::counts(definition, &element.style, named, index, name);
    let length = |name: &str| says(name).and_then(|value| css_value(name, value));
    if says("hidden") == Some(&Json::Bool(true)) {
        return "0px".into();
    }
    let is_narrow = index + 1 == WIDTHS.len();
    let size = |usual: &str| length("fontSize").unwrap_or_else(|| usual.to_owned());
    let words = |usual: &str| {
        let letters = element.plain().unwrap_or_default().chars().count();
        let lines = letters.div_ceil(LETTERS[index]).max(1);
        format!("{lines} * 1.75 * {}", size(usual))
    };
    let count = element.children().count();
    let own = if count > 0 && element.ty != LIST_ITEM {
        let columns = says("columns").and_then(Json::as_u64).unwrap_or(1).max(1);
        let is_row = says("direction").is_some_and(|value| value == "row");
        let wraps = says("wrap").is_some() || says("columnWidth").is_some();
        let gap = length("gap").unwrap_or_else(|| "0px".into());
        let rows = match (is_row, wraps && is_narrow) {
            (true, false) => 1,
            _ => count.div_ceil(usize::try_from(columns).unwrap_or(1)),
        };
        let all = if rows == count {
            sum(inside())
        } else {
            format!("{rows} * {}", highest(inside()))
        };
        format!("({all} + {} * {gap})", rows - 1)
    } else {
        match element.ty.as_str() {
            "core/logo" => format!("max({PRESSED},{} * 2.25)", size("1.125rem")),
            "core/menu" if element.props.get("look").is_some_and(|look| look == "column") => {
                let links = element.props.get("menu").and_then(Json::as_str).unwrap_or_default();
                format!("{} * {PRESSED}", look.site.menu(links).len().max(1))
            }
            "core/menu" | "core/link" => PRESSED.into(),
            // One that has no room has its words on two lines.
            "core/button" => if is_narrow { "4.5rem" } else { "3rem" }.into(),
            "core/icon" => size("2rem"),
            "core/divider" => "1px".into(),
            "core/spacer" => length("height").unwrap_or_else(|| "4rem".into()),
            "core/heading" => words("var(--size-3xl)"),
            "core/picture" | "core/video" => "20rem".into(),
            _ => words("var(--size-m)"),
        }
    };
    let around = [
        "paddingBlockStart",
        "paddingBlockEnd",
        "marginBlockStart",
        "marginBlockEnd",
    ];
    let own = match length("minHeight") {
        Some(least) => format!("max({own},{least})"),
        None => own,
    };
    sum(std::iter::once(own).chain(around.into_iter().filter_map(length)))
}

#[cfg(test)]
mod tests {
    use crate::page::tests::Dice;
    use crate::page::{Elements, Look, Page, Pictures};

    #[test]
    fn a_header_takes_the_room_of_what_is_in_it() {
        let room = |text: &str| {
            let page = Page::from_new_text(text, &Elements::built_in(), &Dice::new(1)).unwrap();
            let css = page.room_above(&Look::plain(&Pictures::default()));
            assert_eq!(css.matches('(').count(), css.matches(')').count(), "{css}");
            assert_eq!(css.matches('{').count(), css.matches('}').count(), "{css}");
            css
        };
        let line = room(
            "<section style=\"paddingBlock: space.4\"><container style=\"direction: row\"><logo/><menu/></container></section>",
        );
        // What stands beside each other takes the highest of them, and the room around it.
        assert!(
            line.contains("max(2.75rem,1.125rem * 2.25),2.75rem)")
                && line.contains("+ var(--space-4) + var(--space-4)"),
            "{line}"
        );
        let two = room("<section style=\"paddingBlock: 0; gap: 7px\"><logo/><menu/></section>");
        assert!(two.contains("+ 1 * 7px"), "{two}");
        assert!(room("<section><logo style=\"hidden: true\"/></section>").contains("(0px"));
        assert_eq!(line.matches("scroll-padding-block-start").count(), 3);
    }
}
