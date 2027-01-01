//! The parts of an accordion, as HTML (record 0005, step 7): a heading that opens what is under it, with what every browser has for
//! that. So it works without scripts and with the keyboard, and the search of the browser finds what is folded away.

use std::fmt::Write as _;

use serde_json::{Map, Value as Json};

use super::BlockId;
use super::render::escape_all;
use crate::icons::{self, Icon};

/// The level of the headings when nobody has said it: they are mostly under one of level 2.
const USUAL_LEVEL: u64 = 3;
/// The icon when nobody has chosen one. It turns when it opens.
const USUAL_ICON: &str = "down";

/// The level of the headings in an accordion with these settings.
pub(super) fn level(props: &Map<String, Json>) -> u64 {
    let level = props.get("level").and_then(Json::as_u64).unwrap_or(USUAL_LEVEL);
    level.clamp(2, 6)
}

/// What the parts of an accordion have from it.
#[derive(Debug)]
pub(super) struct Folds<'a> {
    level: u64,
    /// What those are called that only one of is open at a time.
    name: Option<String>,
    first_is_open: bool,
    others_are_open: bool,
    /// When it's closed, and when it's open.
    icons: [Option<Icon<'a>>; 2],
    written: usize,
}

impl<'a> Folds<'a> {
    /// `key` is a name that nothing else on the page has.
    pub fn new(props: &Map<String, Json>, key: String, [icon, open]: [Option<Icon<'a>>; 2]) -> Self {
        let says = |name: &str| props.get(name).and_then(Json::as_str).unwrap_or_default();
        let is_one = says("together") == "one";
        let has_icon = says("icon-at") != "none";
        let icon = icon.or_else(|| icons::find(USUAL_ICON).map(Icon::Ours));
        Self {
            level: level(props),
            name: is_one.then_some(key),
            first_is_open: ["first", "all"].contains(&says("open")),
            // A browser would close them again, and never the same ones.
            others_are_open: says("open") == "all" && !is_one,
            icons: if has_icon { [icon, open] } else { [None, None] },
            written: 0,
        }
    }

    /// The attributes of the next part: what is open, and which others close when it's opened.
    pub fn write_state(&mut self, is_built: bool, html: &mut String) {
        let is_open = if self.written == 0 {
            self.first_is_open
        } else {
            self.others_are_open
        };
        self.written += 1;
        if let Some(name) = self.name.as_ref().filter(|_| !is_built) {
            let _ = write!(html, " name=\"fold-{name}\"");
        }
        html.push_str(if is_open || is_built { " open=\"\"" } else { "" });
    }

    #[inline(never)]
    pub fn write_heading(&self, is_built: bool, text: &str, id: BlockId, html: &mut String) {
        let tag = if is_built { "div" } else { "summary" };
        let level = self.level;
        let _ = write!(html, "<{tag} class=\"fold\"><h{level} class=\"title\"><span>");
        escape_all(text, html);
        let _ = write!(html, "</span></h{level}>");
        let classes = match &self.icons {
            [_, Some(_)] => ["icon is-closed", "icon is-opened"],
            _ => ["icon is-turned", ""],
        };
        for (index, (icon, class)) in self.icons.iter().zip(classes).enumerate() {
            if let Some(icon) = icon {
                html.push_str(&icon.html(&format!("i-{id}-{index}"), class));
            }
        }
        let _ = write!(html, "</{tag}>");
    }
}
