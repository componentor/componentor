//! What moves on a page, and how (record 0005, decision 36).
//!
//! ```json
//! {"motion": {"seen": "from-below", "each": true, "speed": "speed.slow"}}
//! ```
//!
//! It's a part of the [style](super::style) of an element, beside the widths, so it's changed, compared, undone and written as
//! text like the rest of a style. What somebody chooses is one of a few presets, and how much, how fast and how late are tokens
//! of the site's [design](crate::design). None of it is CSS or a script of theirs.
//!
//! **What always holds:**
//!
//! - Nothing moves for whoever has asked for less motion. There's no way to turn that off, so there's no setting for it.
//! - Without the script, or in a browser that can't do it, everything stands where it belongs. Only the script hides
//!   something, right before it waits for it to be seen, and never what is in the window when the page opens.
//! - Only place, size and transparency change.
//! - Nothing that moves by itself takes more than [`LONGEST`]. What would take longer needs a button that stops it, as moving
//!   pictures have.
//!
//! The CSS and the script are in `crates/core/motion`, and a page has only the parts that something on it uses.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::sync::LazyLock;

use serde_json::{Map, Value as Json};

use super::element::template::{Around, Put};
use super::element::{CAROUSEL, Definition, Holds, css};
use super::style::{Property, Takes, property};
use crate::Id;
use crate::design::Group;

/// What motion is called in a style.
pub(super) const MOTION: &str = "motion";
/// The most milliseconds that anything moves by itself. After five seconds it would need a button that stops it (WCAG 2.2,
/// 2.2.2).
#[cfg(test)]
const LONGEST: u64 = 5_000;

const SEEN: &str = "seen";
const EACH: &str = "each";
const SCROLL: &str = "scroll";
const HOVER: &str = "hover";
const STRENGTH: &str = "strength";
const SPEED: &str = "speed";
const DELAY: &str = "delay";

/// Everything that can be said about how something moves, in the order that people choose it in.
pub(super) const ALL: &[Property] = &[
    property(
        SEEN,
        "$",
        Takes::Choice(&[
            ("fade", "--m-x:0;--m-y:0;--m-s:1"),
            ("from-below", "--m-x:0;--m-y:calc(var(--m-strength)*1.5rem);--m-s:1"),
            ("from-above", "--m-x:0;--m-y:calc(var(--m-strength)*-1.5rem);--m-s:1"),
            // Never further than there is room for beside the page.
            (
                "from-start",
                "--m-x:calc(min(var(--m-strength)*2rem,var(--edge))*var(--way)*-1);--m-y:0;--m-s:1",
            ),
            (
                "from-end",
                "--m-x:calc(min(var(--m-strength)*2rem,var(--edge))*var(--way));--m-y:0;--m-s:1",
            ),
            ("grow", "--m-x:0;--m-y:0;--m-s:calc(1 - var(--m-strength)*.08)"),
        ]),
    ),
    property(EACH, "", Takes::Yes),
    property(SCROLL, "", Takes::Choice(&[("slow", "")])),
    property(HOVER, "", Takes::Choice(&[("lift", ""), ("tint", ""), ("both", "")])),
    property(STRENGTH, "--m-strength:$", Takes::Token(Group::Strength)),
    property(SPEED, "--m-speed:$", Takes::Token(Group::Speed)),
    property(DELAY, "--m-delay:$", Takes::Token(Group::Delay)),
];

/// What something has when nobody has said it.
const USUAL: [(&str, &str); 3] = [
    (STRENGTH, "strength.medium"),
    (SPEED, "speed.calm"),
    (DELAY, "delay.none"),
];

fn called(name: &str) -> Option<&'static Property> {
    ALL.iter().find(|property| property.name == name)
}

/// What can be said about how an element of this kind moves. A few have nothing to show, are at the same place all the time, or
/// are lists of links that open others.
pub(super) fn taken_by(definition: &Definition) -> Vec<&'static Property> {
    let ty = definition.name.as_str();
    if ["core/progress", "core/spacer"].contains(&ty) {
        return Vec::new();
    }
    let is_taken = |property: &&Property| match property.name {
        // The slides are placed by what turns them.
        EACH => !matches!(definition.holds(), Holds::Nothing) && ty != CAROUSEL,
        // Also the picture behind what is in it.
        SCROLL => ["core/picture", "core/section", "core/container"].contains(&ty),
        HOVER => !["core/section", "core/menu", "core/content", "core/languages"].contains(&ty),
        _ => true,
    };
    ALL.iter().filter(is_taken).collect()
}

/// The motion in a style, as far as this kind of element can have it and this version can read it.
struct Moves<'a> {
    takes: Vec<&'static Property>,
    says: &'a Map<String, Json>,
}

impl<'a> Moves<'a> {
    fn of(definition: &Definition, style: &'a Map<String, Json>) -> Option<Self> {
        let says = style.get(MOTION)?.as_object()?;
        let takes = taken_by(definition);
        Some(Self { takes, says })
    }

    fn get(&self, name: &str) -> Option<&'a Json> {
        let property = self.takes.iter().find(|property| property.name == name)?;
        self.says.get(name).filter(|value| property.read(value).is_some())
    }

    fn word(&self, name: &str) -> Option<&'a str> {
        self.get(name)?.as_str()
    }

    /// One of the values that the CSS counts with.
    fn write(&self, name: &str, css: &mut String) {
        let usual = USUAL
            .iter()
            .find(|(one, _)| *one == name)
            .map(|(_, usual)| Json::from(*usual));
        if let Some((property, value)) = called(name).zip(self.get(name).cloned().or(usual)) {
            property.write(&value, css);
        }
    }
}

/// What moves on a page that is being written.
#[derive(Debug, Default)]
pub(super) struct Motion {
    is_seen: bool,
    is_hovered: bool,
    is_slow: bool,
    /// The entries whose picture grows into the next page. A browser wants each name once.
    grown: BTreeSet<Id>,
}

impl Motion {
    /// The classes for how an element moves, and what the CSS of them counts with.
    pub fn of(&mut self, definition: &Definition, style: &Map<String, Json>) -> (Vec<&'static str>, String) {
        let (mut classes, mut css) = (Vec::new(), String::new());
        let Some(moves) = Moves::of(definition, style) else {
            return (classes, css);
        };
        if let Some(seen) = moves.get(SEEN) {
            self.is_seen = true;
            classes.push("m-seen");
            if moves.get(EACH).is_some() {
                let mut puts = definition.template.puts().into_iter();
                let is_list = puts.any(|put| matches!(put, Put::Around(Around::Entries | Around::Rows)));
                classes.push(if is_list { "m-rows" } else { "m-each" });
            }
            moves.write(SPEED, &mut css);
            moves.write(DELAY, &mut css);
            if let Some(property) = called(SEEN) {
                property.write(seen, &mut css);
            }
        }
        if let Some(hover) = moves.word(HOVER) {
            self.is_hovered = true;
            if hover != "tint" {
                classes.push("m-lift");
            }
            if hover != "lift" {
                classes.push("m-tint");
            }
        }
        if moves.get(SCROLL).is_some() {
            self.is_slow = true;
            classes.push("m-slow");
        }
        if !classes.is_empty() {
            moves.write(STRENGTH, &mut css);
        }
        (classes, css)
    }

    /// The class for the picture of an entry, when it's the first one on the page.
    pub fn grow(&mut self, entry: Id) -> Option<String> {
        self.grown.insert(entry).then(|| grown(entry).0)
    }

    /// Whether something waits to be seen.
    pub const fn waits(&self) -> bool {
        self.is_seen
    }

    /// The CSS of what moves here.
    pub fn write(&self, css: &mut String) {
        let [seen, hover, slow] = &*CSS;
        for (is_used, part) in [(self.is_seen, seen), (self.is_hovered, hover), (self.is_slow, slow)] {
            if is_used {
                css.push_str(part);
            }
        }
        for entry in &self.grown {
            css.push_str(&grown(*entry).1);
        }
    }
}

/// Whether what the picture in this style is in has to be a frame, that it moves in.
pub(super) fn is_slow(definition: &Definition, style: &Map<String, Json>) -> bool {
    Moves::of(definition, style).is_some_and(|moves| moves.get(SCROLL).is_some())
}

/// How much of the color of its text is laid over an element when somebody points at it, as the token of the strength.
pub(super) fn tint(definition: &Definition, style: &Map<String, Json>) -> Option<String> {
    let moves = Moves::of(definition, style)?;
    moves.word(HOVER).filter(|hover| *hover != "lift")?;
    // A picture lets more of what is behind it through instead.
    (definition.name != "core/picture").then(|| moves.word(STRENGTH).unwrap_or(USUAL[0].1).to_owned())
}
/// The most of it, for the usual strength. `hover.css` says the same.
pub(super) const TINT: f64 = 0.1;

/// The class for the picture of an entry, and the CSS that gives it the same name on every page, so that a browser can let one
/// become the other.
pub(super) fn grown(entry: Id) -> (String, String) {
    let class = format!("v-{entry}");
    let css = format!(".{class} img{{view-transition-name:{class}}}");
    (class, css)
}

/// What visitors get between two pages of a site with this design. Both of them have to say it.
#[must_use]
pub fn between_pages(design: &crate::design::Design) -> String {
    if design.between_pages() == crate::design::NOTHING {
        return String::new();
    }
    let mut css = String::from("@media (prefers-reduced-motion:no-preference){@view-transition{navigation:auto}");
    let _ = write!(
        css,
        "::view-transition-old(root),::view-transition-new(root){{animation-duration:var(--speed-quick)}}\
         ::view-transition-group(*){{animation-duration:var(--speed-calm)}}}}"
    );
    css
}

static CSS: LazyLock<[String; 3]> = LazyLock::new(|| {
    [
        include_str!("../../../motion/seen.css"),
        include_str!("../../../motion/hover.css"),
        include_str!("../../../motion/slow.css"),
    ]
    // The files are built in, so a mistake in one is found by the first test.
    .map(|file| css::read(&css::without_notes(file), None).unwrap_or_else(|error| panic!("the CSS of motion: {error}")))
});

/// The script that waits for things to be seen. It's one for all pages, and only on those where something waits.
pub(super) static SCRIPT: LazyLock<String> =
    LazyLock::new(|| super::extra::on_one_line(include_str!("../../../motion/seen.js")));

#[cfg(test)]
mod tests;
