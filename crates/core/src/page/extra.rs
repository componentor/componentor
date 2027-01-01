//! The parts of the CSS and the scripts that only some pages need. A page has those that something on it uses, and no byte of
//! the others.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use super::element::css;
use super::motion;

/// One of them, in the order that they are written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Extra {
    /// Slides that turn. First, because it copies what the others look for.
    Carousel,
    /// A number that counts.
    Counter,
    /// Something waits to be seen.
    Seen,
    /// A background that is more than a color or a gradient.
    Behind,
    /// A video there.
    Film,
    /// A picture that goes out to the edge of the window.
    Reach,
    /// A drawing with a width of its own, or a picture with a height of its own.
    Sized,
    /// Icons in place of the points of a list.
    Bullets,
}

/// The CSS and the script of one. Either can be empty.
struct Part {
    css: String,
    script: String,
}

macro_rules! part {
    ($css:literal, $script:expr) => {
        // The files are built in, so a mistake in one is found by the first test.
        Part {
            css: css::read(&css::without_notes(include_str!(concat!("../../looks/", $css))), None)
                .unwrap_or_else(|error| panic!("the CSS of {}: {error}", $css)),
            script: $script,
        }
    };
}

/// A script on one line, as visitors get it.
pub(super) fn on_one_line(script: &str) -> String {
    let lines = script.lines().map(str::trim);
    lines.filter(|line| !line.starts_with("//")).collect()
}

static CAROUSEL: LazyLock<String> = LazyLock::new(|| on_one_line(include_str!("../../looks/carousel.js")));
static COUNTER: LazyLock<String> = LazyLock::new(|| on_one_line(include_str!("../../looks/counter.js")));
static BEHIND: LazyLock<Part> = LazyLock::new(|| part!("behind.css", String::new()));
static FILM: LazyLock<Part> = LazyLock::new(|| part!("film.css", on_one_line(include_str!("../../looks/film.js"))));

static REACH: LazyLock<Part> = LazyLock::new(|| part!("reach.css", String::new()));
static SIZED: LazyLock<Part> = LazyLock::new(|| part!("sized.css", String::new()));
static BULLETS: LazyLock<Part> = LazyLock::new(|| part!("bullets.css", String::new()));

impl Extra {
    fn part(self) -> Option<&'static Part> {
        match self {
            // Their CSS is that of the element.
            Self::Seen | Self::Carousel | Self::Counter => None,
            Self::Behind => Some(&BEHIND),
            Self::Film => Some(&FILM),
            Self::Reach => Some(&REACH),
            Self::Sized => Some(&SIZED),
            Self::Bullets => Some(&BULLETS),
        }
    }

    fn script(self) -> &'static str {
        match self {
            Self::Seen => &motion::SCRIPT,
            Self::Carousel => &CAROUSEL,
            Self::Counter => &COUNTER,
            other => other.part().map_or("", |part| &part.script),
        }
    }
}

/// The CSS of these.
pub(super) fn css_of(all: &BTreeSet<Extra>, css: &mut String) {
    for part in all.iter().filter_map(|extra| extra.part()) {
        css.push_str(&part.css);
    }
}

/// The scripts of these as one, which is empty when none of them has any.
pub(super) fn script_of(all: &BTreeSet<Extra>) -> String {
    // Each in a block of its own, so that they can call things the same.
    let scripts: Vec<_> = all
        .iter()
        .map(|extra| extra.script())
        .filter(|script| !script.is_empty())
        .collect();
    let script = match scripts[..] {
        [one] => one.to_owned(),
        _ => scripts.iter().map(|script| format!("{{{script}}}")).collect(),
    };
    if all.contains(&Extra::Behind) {
        // What is behind what comes in one after the other is there from the start.
        return script.replace(".m-each > *", ".m-each > :not([class^=b-])");
    }
    script
}
