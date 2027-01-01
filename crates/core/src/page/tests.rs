//! Rules that hold for any page and any edit, checked with random ones.

use std::cell::Cell;
use std::collections::BTreeSet;

use serde_json::{Value as Json, json};

use super::flat::{Flat, place};
use super::style::Takes;
use super::{
    At, BlockId, Edit, Elements, FORMAT, Look, MAX_BYTES, MAX_DEPTH, MAX_ELEMENTS, MAX_WORDS, Mark, MarkKind, Page,
    Pictures, What, Word, words,
};
use crate::content::media::{CopyKind, PictureCopy, PictureFormat};
use crate::content::{Picture, PictureFile};
use crate::files::FileKey;
use crate::ports::Rng;
use crate::{Error, Id, Result, Timestamp};

/// SplitMix64, so that a failing seed fails again.
pub(super) struct Dice(Cell<u64>);

impl Dice {
    pub fn new(seed: u64) -> Self {
        Self(Cell::new(seed.wrapping_mul(0xD1B5_4A32_D192_ED03)))
    }

    pub fn next(&self) -> u64 {
        self.0.set(self.0.get().wrapping_add(0x9E37_79B9_7F4A_7C15));
        let mut word = self.0.get();
        word = (word ^ (word >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        word = (word ^ (word >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        word ^ (word >> 31)
    }

    pub fn below(&self, end: usize) -> usize {
        usize::try_from(self.next() % end.max(1) as u64).unwrap()
    }

    pub fn one<'a, T>(&self, list: &'a [T]) -> &'a T {
        &list[self.below(list.len())]
    }
}

impl Rng for Dice {
    fn fill_bytes(&self, buffer: &mut [u8]) -> Result<()> {
        buffer.iter_mut().for_each(|byte| *byte = self.next().to_le_bytes()[3]);
        Ok(())
    }
}

/// Texts that would do harm, or be damaged, if they were put in HTML as they are.
pub(super) const TEXTS: [&str; 12] = [
    "",
    "Fresh bread every day",
    "<script>alert(1)</script>",
    "\"><img src=x onerror=alert(1)>",
    "' onmouseover='alert(1)",
    "</p><style>*{display:none}</style>",
    "&lt;b&gt; & &amp;",
    "Blåbær 🫐👩‍👩‍👧 blåbærsyltetøy",
    "one\ntwo\tthree",
    "\u{202e}desrever",
    "<!-- --> ]]> <![CDATA[",
    "{{ 1 + 1 }} ${1} `x`",
];

const LINKS: [&str; 5] = [
    "https://example.com/?a=1&b=\"2\"",
    "/about",
    "#top",
    "mailto:post@example.com?subject='hi'",
    "https://example.com/<script>",
];

/// One that stands still, one that moves, a drawing, one in the trash and one that is gone.
pub(super) const PICTURES: [&str; 5] = [
    "01010101-0101-0101-0101-010101010101",
    "02020202-0202-0202-0202-020202020202",
    "03030303-0303-0303-0303-030303030303",
    "04040404-0404-0404-0404-040404040404",
    "05050505-0505-0505-0505-050505050505",
];

pub(super) fn pictures() -> Pictures {
    let copy = |name: &str, kind, width| PictureCopy {
        name: name.into(),
        kind,
        width,
        height: width / 2,
        bytes: 10,
    };
    let picture = |number: u8, copies: Vec<PictureCopy>| Picture {
        id: Id::from_bytes([number; 16]),
        name: "a.jpg".into(),
        description: String::new(),
        decorative: false,
        caption: String::new(),
        uploader: None,
        trashed_at: (number == 4).then(|| Timestamp::from_unix_millis(1)),
        file: PictureFile {
            key: FileKey::parse(&number.to_string().repeat(43)).unwrap(),
            format: PictureFormat::Jpeg,
            bytes: 100,
            width: 1600,
            height: 800,
            hash: "ab".repeat(32),
            film: (number == 1).then(|| copy("film-ab.mp4", CopyKind::Film, 1280)),
            copies,
            hidden: vec![],
        },
    };
    let still = || {
        [320, 640, 1280, 1600]
            .map(|width| copy(&format!("{width}.webp"), CopyKind::Still, width))
            .to_vec()
    };
    let moving = vec![
        copy("still.webp", CopyKind::FirstFrame, 1600),
        copy("1600.webp", CopyKind::Moving, 1600),
    ];
    let there = [
        picture(1, still()),
        picture(2, moving),
        picture(3, vec![copy("drawing.svg", CopyKind::Drawing, 1600)]),
        picture(4, still()),
    ];
    Pictures::new(PICTURES.map(|id| id.parse().unwrap()), there)
}

/// A page as it's stored, on a site with our own elements.
pub(super) fn stored(json: &Json) -> Result<Page> {
    Page::from_json(json, &Elements::built_in())
}

/// A page that somebody sends to be saved there.
pub(super) fn new_page(json: &Json, dice: &Dice) -> Result<Page> {
    Page::from_new_json(json, &Elements::built_in(), dice)
}

pub(super) fn html(page: &Page) -> String {
    page.to_html(&Look::plain(&pictures()))
}

fn html_with_ids(page: &Page) -> String {
    page.to_html(&Look {
        ids: true,
        ..Look::plain(&pictures())
    })
}

fn random_marks(dice: &Dice, text: &str) -> Vec<Json> {
    let length = text.chars().count();
    let mut marks = Vec::new();
    for kind in ["bold", "italic", "link"] {
        let mut from = 0;
        while length > 0 && dice.below(3) > 0 {
            from += dice.below(length);
            let to = from + 1 + dice.below(6);
            if to > length {
                break;
            }
            let mut mark = json!({ "type": kind, "from": from, "to": to });
            if kind == "link" {
                mark["href"] = json!(dice.one(&LINKS));
            }
            marks.push(mark);
            from = to;
        }
    }
    marks
}

fn random_element(dice: &Dice, depth: usize, unknown: bool) -> Json {
    let text = || {
        let text = *dice.one(&TEXTS);
        json!({ "text": text, "marks": random_marks(dice, text) })
    };
    let several =
        |most: usize, make: &dyn Fn() -> Json| -> Vec<Json> { (0..dice.below(most)).map(|_| make()).collect() };
    let list = |depth: usize| -> Json {
        let item = || {
            let mut item = json!({ "type": "core/list-item", "props": text() });
            if depth < 6 && dice.below(4) == 0 {
                item["slots"] = json!({ "default": [random_list(dice, depth + 2)] });
            }
            item
        };
        json!({
            "type": "core/list", "props": { "ordered": dice.below(2) == 0 }, "slots": { "default": several(4, &item) },
        })
    };
    let kinds = if unknown { 14 } else { 13 };
    let mut element = match dice.below(kinds) {
        6 | 7 => {
            let inside = || random_element(dice, depth + 1, unknown);
            let inside = if depth < 5 { several(4, &inside) } else { Vec::new() };
            let ty = *dice.one(&["core/section", "core/container", "core/grid"]);
            json!({ "type": ty, "slots": { "default": inside } })
        }
        8 => json!({ "type": *dice.one(&["core/button", "core/link"]), "props": {
            "text": *dice.one(&TEXTS), "link": *dice.one(&LINKS), "icon": *dice.one(&["", "arrow", "bread"]),
        } }),
        9 => json!({ "type": "core/icon", "props": { "icon": "wheat", "description": *dice.one(&TEXTS) } }),
        10 => json!({ "type": "core/video", "props": {
            "video": *dice.one(&["https://vimeo.com/76979871", "https://youtu.be/dQw4w9WgXcQ"]),
            "title": *dice.one(&TEXTS),
        } }),
        11 => json!({ "type": *dice.one(&["core/spacer", "core/divider"]) }),
        12 => match dice.below(3) {
            0 => json!({ "type": "core/logo", "props": { "picture": PICTURES[dice.below(5)] } }),
            1 => json!({ "type": "core/logo" }),
            _ => json!({ "type": "core/menu", "props": {
                "menu": *dice.one(&["header", "footer", PICTURES[0]]), "look": *dice.one(&["line", "column"]),
                "label": *dice.one(&TEXTS),
            } }),
        },
        0 => {
            let mut props = text();
            props["level"] = json!(1 + dice.below(6));
            json!({ "type": "core/heading", "props": props })
        }
        1 | 2 => json!({ "type": "core/paragraph", "props": text() }),
        3 => list(depth),
        4 => {
            let inside = || json!({ "type": "core/paragraph", "props": text() });
            json!({ "type": "core/quote", "slots": { "default": several(3, &inside) } })
        }
        5 => json!({ "type": "core/picture", "props": {
            "picture": PICTURES[dice.below(5)], "description": *dice.one(&TEXTS), "decorative": dice.below(3) == 0,
            "caption": *dice.one(&TEXTS), "width": *dice.one(&["text", "wide"]),
        } }),
        _ => {
            let inside = || {
                if depth < 5 {
                    random_element(dice, depth + 1, true)
                } else {
                    json!({ "type": "core/paragraph", "props": text() })
                }
            };
            json!({
                "type": *dice.one(&["acme/slider", "core/tabs", "core/paragraph"]), "version": 7,
                "props": { "html": "<script>alert(1)</script>", "speed": 3, "nested": { "a": [null, true] } },
                "style": { "base": { "paddingBlock": "space.8" } },
                "slots": { "default": several(3, &inside), "aside": several(2, &inside) },
            })
        }
    };
    if element.get("style").is_none() && dice.below(2) == 0 {
        element["style"] = random_style(dice, element["type"].as_str().unwrap_or_default(), false);
    }
    element
}

/// A style that an element of the type can have. For a change some of it is taken away.
pub(super) fn random_style(dice: &Dice, ty: &str, for_change: bool) -> Json {
    let set = Elements::built_in();
    let mut style = json!({});
    let Some(definition) = set.newest(ty) else { return style };
    let moves = super::motion::taken_by(definition);
    for turn in 0..dice.below(8) {
        // How it moves goes everywhere that the rest goes.
        let is_motion = turn > 4 && !moves.is_empty();
        let property = *dice.one(if is_motion { &moves } else { &definition.properties });
        let value = match property.takes {
            Takes::Color => json!(*dice.one(&["color.accent", "#7A4A1F", "#0008", "transparent"])),
            Takes::Length { from, may_be_negative } => match from.filter(|_| dice.below(2) == 0) {
                Some(group) => dice
                    .one(&crate::design::standard_names(group).collect::<Vec<_>>())
                    .as_str()
                    .into(),
                None if may_be_negative => json!("-0.50rem"),
                None => json!(*dice.one(&["12px", "0", "33.333333%", "1.5rem"])),
            },
            Takes::Token(group) => dice
                .one(&crate::design::standard_names(group).collect::<Vec<_>>())
                .as_str()
                .into(),
            Takes::Choice(choices) => dice.one(choices).0.into(),
            Takes::Number {
                least,
                most,
                is_whole: true,
                ..
            } => Json::from((least + (most - least) / 2.0) as i64),
            Takes::Number { least, .. } => json!(least + 0.123_456),
            Takes::Yes => json!(true),
            Takes::Fill => json!(*dice.one(&[
                "linear(120deg, color.accent, #7A4A1F/50% 80%)",
                "radial(60% 40% at top, #0008, transparent), color.surface",
                "none"
            ])),
            Takes::Picture => json!(*dice.one(&[PICTURES[0], PICTURES[1], "none"])),
            Takes::Video => json!(*dice.one(&["https://youtu.be/dQw4w9WgXcQ", PICTURES[2], "none"])),
            Takes::Icon => json!(*dice.one(&["check", "none"])),
        };
        let width = if is_motion {
            "motion"
        } else {
            *dice.one(&["base", "tablet", "phone"])
        };
        style[width][property.name] = if for_change && dice.below(3) == 0 {
            Json::Null
        } else {
            value
        };
    }
    // The two words beside the widths go everywhere that the rest goes.
    let words = [
        ("called", ["Opening \"hours\" & <more>", "Åpningstider"]),
        ("named", ["primary-button", "2nd"]),
        ("class", ["card", "card is-wide"]),
        (
            "css",
            [
                "color: red;\n&:hover > a, &.x { content: \"a'<b>\"; }",
                "a::before { content: \"&amp;\"; }",
            ],
        ),
    ];
    for (name, says) in words {
        if dice.below(5) == 0 {
            style[name] = if for_change && dice.below(3) == 0 {
                Json::Null
            } else {
                json!(*dice.one(&says))
            };
        }
    }
    style
}

fn random_list(dice: &Dice, depth: usize) -> Json {
    loop {
        let element = random_element(dice, depth, false);
        if element["type"] == "core/list" {
            return element;
        }
    }
}

/// A page with elements that this version doesn't know among them, as a newer version could leave.
pub(super) fn random_page(dice: &Dice) -> Page {
    let mut root: Vec<Json> = (0..dice.below(8)).map(|_| random_element(dice, 1, true)).collect();
    root.iter_mut()
        .for_each(|element| super::complete(element, &Elements::built_in(), dice, 1).unwrap());
    stored(&json!({ "format": FORMAT, "root": root })).unwrap()
}

/// Any edit at all: some can be done and some can't.
pub(super) fn random_edit(dice: &Dice, page: &Page) -> Edit {
    let ids: Vec<BlockId> = page.elements().map(super::Element::id).collect();
    let id = || {
        if ids.is_empty() || dice.below(20) == 0 {
            BlockId::generate(dice).unwrap()
        } else {
            *dice.one(&ids)
        }
    };
    let at = || match dice.below(4) {
        0 => At::After(id()),
        1 => At::Before(id()),
        2 => At::StartOf((dice.below(2) == 0).then(id)),
        _ => At::EndOf((dice.below(2) == 0).then(id)),
    };
    let text = *dice.one(&TEXTS);
    let marks = || super::text::marks_from_json(Some(&random_marks(dice, text).into())).unwrap();
    match dice.below(12) {
        0 | 1 => {
            let block = match dice.below(4) {
                0 => json!({ "type": "core/list-item", "props": { "text": text } }),
                _ => random_element(dice, 1, false),
            };
            Edit::Insert { block, at: at() }
        }
        2 | 3 => Edit::ReplaceText {
            block: id(),
            text: text.into(),
            marks: marks(),
        },
        4 => Edit::SetMarks {
            block: id(),
            marks: marks(),
        },
        5 => {
            let settings = match dice.below(5) {
                0 => json!({ "level": dice.below(8) }),
                1 => json!({ "ordered": dice.below(2) == 0 }),
                2 => json!({ "description": *dice.one(&TEXTS), "width": *dice.one(&["wide", "huge"]) }),
                3 => json!({ "picture": PICTURES[dice.below(5)], "decorative": true }),
                _ => json!({ "onclick": "alert(1)" }),
            };
            Edit::Set {
                block: id(),
                settings: settings.as_object().unwrap().clone(),
            }
        }
        6 => Edit::Move { block: id(), at: at() },
        8 | 9 => {
            let block = id();
            let ty = page.get(block).map(super::Element::ty).unwrap_or_default();
            let style = match dice.below(6) {
                0 => json!({ "base": { "position": "fixed" } }),
                _ => random_style(dice, ty, true),
            };
            Edit::SetStyle {
                block,
                style: style.as_object().unwrap().clone(),
            }
        }
        10 => Edit::Duplicate {
            block: id(),
            copy: (dice.below(2) == 0).then(|| BlockId::generate(dice).unwrap()),
        },
        11 => {
            // Usually some that stand next to each other.
            let blocks = match dice.below(4) {
                0 => vec![id(), id()],
                _ => page
                    .root()
                    .iter()
                    .take(1 + dice.below(3))
                    .map(super::Element::id)
                    .collect(),
            };
            Edit::Wrap {
                blocks,
                inside: json!({ "type": *dice.one(&["core/section", "core/grid", "core/quote", "core/icon"]) }),
            }
        }
        _ => Edit::Remove { block: id() },
    }
}

/// A page after a few random edits that can be done.
pub(super) fn random_changes(dice: &Dice, page: &Page, count: usize) -> Page {
    let mut page = page.clone();
    for _ in 0..count {
        let edits: Vec<_> = (0..=dice.below(3)).map(|_| random_edit(dice, &page)).collect();
        if let Ok(edited) = page.edited(&edits, dice) {
            page = edited.page;
        }
    }
    page
}

/// Checks HTML the hard way: every tag is one that the renderer makes, with the attributes it makes, and
/// closes in order. Nothing that a person wrote can then be a tag.
pub(super) fn assert_safe(html: &str) {
    let mut open: Vec<String> = Vec::new();
    let mut rest = html;
    while let Some(start) = rest.find(['<', '>']) {
        assert!(rest[start..].starts_with('<'), "a loose > in {html}");
        let end = start
            + rest[start..]
                .find('>')
                .unwrap_or_else(|| panic!("an open tag in {html}"));
        let tag = &rest[start + 1..end];
        rest = &rest[end + 1..];
        if tag == "br" {
            continue;
        }
        if let Some(name) = tag.strip_prefix('/') {
            assert_eq!(open.pop().as_deref(), Some(name), "in {html}");
            continue;
        }
        let (name, attributes) = tag.split_once(' ').unwrap_or((tag, ""));
        let allowed: &[&str] = match name {
            "nav" => &["data-block", "class", "aria-label"],
            "button" => &[
                "class",
                "type",
                "popovertarget",
                "popovertargetaction",
                "aria-label",
                "aria-pressed",
                "aria-current",
                "tabindex",
                "title",
            ],
            "ul" => &["data-block", "class", "id", "popover", "role"],
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "li" | "blockquote" | "section" | "hr" => {
                &["data-block", "class"]
            }
            "ol" => &["data-block", "class", "role"],
            "video" => &[
                "class",
                "src",
                "muted",
                "playsinline",
                "loop",
                "preload",
                "data-from",
                "data-to",
            ],
            "details" => &["data-block", "class", "open", "name"],
            "summary" => &["aria-label", "class"],
            "strong" | "em" | "figcaption" | "small" => &[],
            "a" => &[
                "data-block",
                "class",
                "href",
                "aria-label",
                "aria-current",
                "hreflang",
                "lang",
                "target",
                "rel",
                "title",
            ],
            "iframe" => &["srcdoc", "title", "scrolling", "sandbox", "allow", "allowfullscreen"],
            "path" => &["d"],
            "p" => &["data-block", "class", "aria-hidden"],
            "figure" => &["data-block", "class"],
            "input" => &["class", "type", "id"],
            "label" => &["class", "for"],
            "span" => &[
                "data-block",
                "data-words",
                "class",
                "role",
                "aria-label",
                "aria-hidden",
                "data-count",
                "data-for",
            ],
            "div" => &[
                "open",
                "data-block",
                "class",
                "aria-hidden",
                "aria-label",
                "role",
                "tabindex",
                "id",
                "popover",
                "data-src",
                "data-from",
                "data-to",
                "data-moves",
                "data-speed",
                "data-every",
                "data-ends",
                "data-goes",
                "data-slide",
            ],
            "picture" => &["class"],
            "source" => &["media", "srcset", "sizes"],
            "img" => &[
                "class",
                "src",
                "srcset",
                "sizes",
                "width",
                "height",
                "alt",
                "loading",
                "fetchpriority",
                "decoding",
            ],
            "svg" => &["class", "width", "height", "viewBox", "aria-hidden"],
            _ => panic!("<{tag}> in {html}"),
        };
        let mut attributes = attributes;
        while !attributes.is_empty() {
            // Those that say all there is by being there.
            let bare = ["muted ", "playsinline ", "loop "];
            if let Some(more) = bare.iter().find_map(|bare| attributes.strip_prefix(bare)) {
                assert_eq!(name, "video");
                attributes = more;
                continue;
            }
            if attributes == "data-words" {
                break;
            }
            let (attribute, more) = attributes
                .split_once("=\"")
                .unwrap_or_else(|| panic!("<{tag}> in {html}"));
            let (value, more) = more.split_once('"').unwrap_or_else(|| panic!("<{tag}> in {html}"));
            assert!(allowed.contains(&attribute), "{attribute} on <{tag}> in {html}");
            let is_width = ["media", "sizes"].contains(&attribute);
            let checked = if is_width {
                value.replace("(width<", "")
            } else {
                value.to_owned()
            };
            assert!(!checked.contains(['\'', '<', '>']), "{value}");
            match attribute {
                "href" => {
                    let safe = ["https://", "http://", "mailto:", "tel:", "/", "#"];
                    assert!(safe.iter().any(|start| value.starts_with(start)), "{value}");
                }
                "src" if name == "iframe" => {
                    let sites = [
                        "https://www.youtube-nocookie.com/embed/",
                        "https://player.vimeo.com/video/",
                    ];
                    assert!(sites.iter().any(|site| value.starts_with(site)), "{value}");
                }
                "data-src" => {
                    let sites = [
                        "https://www.youtube-nocookie.com/embed/",
                        "https://player.vimeo.com/video/",
                    ];
                    assert!(sites.iter().any(|site| value.starts_with(site)), "{value}");
                }
                "src" | "srcset" => assert!(value.starts_with("/media/"), "{value}"),
                "class" => {
                    let is_plain = |one: char| one.is_ascii_lowercase() || one.is_ascii_digit() || "- ".contains(one);
                    assert!(!value.is_empty() && value.chars().all(is_plain), "{value}");
                }
                "data-block" => drop(value.parse::<BlockId>().unwrap()),
                _ => {}
            }
            attributes = more.trim_start();
        }
        if ["input", "img", "source", "hr"].contains(&name) {
            continue;
        }
        open.push(name.into());
    }
    assert!(open.is_empty(), "{open:?} stay open in {html}");
}

#[test]
fn any_page_and_any_edits_stay_valid_survive_and_are_safe() {
    let mut done = BTreeSet::new();
    let mut refused = 0;
    for seed in 0..300 {
        let dice = Dice::new(seed);
        let mut page = random_page(&dice);
        for _ in 0..25 {
            let edits: Vec<_> = (0..=dice.below(3)).map(|_| random_edit(&dice, &page)).collect();
            match page.edited(&edits, &dice) {
                Ok(edited) => {
                    done.extend(edits.iter().map(std::mem::discriminant).map(|kind| format!("{kind:?}")));
                    page = edited.page;
                }
                Err(Error::Invalid(message)) => {
                    refused += 1;
                    assert!(!message.is_empty());
                }
                Err(other) => panic!("seed {seed}: {other}"),
            }
            let text = page.to_json().to_string();
            let back = stored(&serde_json::from_str(&text).unwrap());
            assert_eq!(back.as_ref(), Ok(&page), "seed {seed}");
            assert_eq!(Flat::new(&page).build().unwrap(), Some(page.clone()), "seed {seed}");
            assert_safe(&html(&page));
            super::building::assert_safe_css(&page.render(&Look::plain(&pictures())).css);
            assert_safe(&html_with_ids(&page));
            assert_eq!(page.outline().len(), page.elements().count());
        }
    }
    assert_eq!(
        done.len(),
        Edit::NAMES.len(),
        "every sort of edit was done at least once"
    );
    assert!(refused > 100, "some were refused");
}

#[test]
fn a_page_that_is_refused_says_why() {
    let element = |props: Json| json!({ "id": "aaaaaaaaaa", "type": "core/paragraph", "version": 1, "props": props });
    let page = |root: Json| json!({ "format": 1, "root": root });
    let mut extra = element(json!({}));
    extra["onclick"] = json!("alert(1)");
    for (json, expected) in [
        (json!("<p>Hi</p>"), "a page is an object"),
        (json!({ "format": 2, "root": [] }), "a newer version"),
        (json!({ "root": [] }), "`format`"),
        (json!({ "format": 1, "root": [], "script": "x" }), "no `script`"),
        (page(json!([element(json!({ "text": 5 }))])), "`text` must be text"),
        (page(json!([element(json!({ "html": "<b>" }))])), "no setting `html`"),
        (page(json!([element(json!({})), element(json!({}))])), "have the id"),
        (page(json!([extra])), "no `onclick`"),
        (
            page(json!([{ "id": "AAAAAAAAAA", "type": "core/quote", "version": 1, "props": {} }])),
            "ten lowercase",
        ),
        (
            page(json!([{ "id": "aaaaaaaaaa", "type": "script", "version": 1, "props": {} }])),
            "isn't a type",
        ),
        (
            page(json!([{ "id": "aaaaaaaaaa", "type": "core/list-item", "version": 1, "props": {} }])),
            "only be in a `core/list`",
        ),
        (
            page(json!([{ "id": "aaaaaaaaaa", "type": "core/heading", "version": 1, "props": { "level": 7 } }])),
            "from 1 to 6",
        ),
        (
            page(
                json!([{ "id": "aaaaaaaaaa", "type": "core/paragraph", "version": 1, "props": {},
                "slots": { "default": [{ "id": "bbbbbbbbbb", "type": "core/quote", "version": 1, "props": {} }] } }]),
            ),
            "nothing can be inside",
        ),
    ] {
        let message = stored(&json).unwrap_err().to_string();
        assert!(message.contains(expected), "{message:?} should say {expected:?}");
    }
}

pub(super) fn paragraphs(count: usize, text: &str) -> Json {
    let list: Vec<_> = (0..count)
        .map(|_| json!({ "type": "core/paragraph", "props": { "text": text } }))
        .collect();
    json!({ "root": list })
}

#[test]
fn a_page_has_limits() {
    let dice = Dice::new(1);
    assert!(new_page(&paragraphs(MAX_ELEMENTS, ""), &dice).is_ok());
    let error = new_page(&paragraphs(MAX_ELEMENTS + 1, ""), &dice).unwrap_err();
    assert!(error.to_string().contains("at most 2000 elements"), "{error}");

    let page = new_page(&paragraphs(MAX_ELEMENTS, ""), &dice).unwrap();
    let one_more = Edit::Insert {
        block: json!({ "type": "core/paragraph" }),
        at: At::EndOf(None),
    };
    assert!(page.edited(&[one_more], &dice).is_err());

    let long = "a".repeat(40_000);
    let fits = MAX_BYTES / 41_000;
    assert!(new_page(&paragraphs(fits, &long), &dice).is_ok());
    // Also when it comes by many edits.
    let another = Edit::Insert {
        block: json!({ "type": "core/paragraph", "props": { "text": long } }),
        at: At::EndOf(None),
    };
    let nothing = new_page(&json!({ "root": [] }), &dice).unwrap();
    let error = nothing.edited(&vec![another; fits + 3], &dice).unwrap_err();
    assert!(error.to_string().contains("bytes"), "{error}");
    let error = new_page(&paragraphs(fits + 3, &long), &dice).unwrap_err();
    assert!(error.to_string().contains("bytes"), "{error}");

    // A list and its item are two levels.
    let nested = |levels: usize| {
        let mut inside = json!([]);
        for level in 0..levels {
            let ty = if level % 2 == 0 { "core/list-item" } else { "core/list" };
            inside = json!([{ "type": ty, "slots": { "default": inside } }]);
        }
        json!({ "root": inside })
    };
    assert!(new_page(&nested(MAX_DEPTH), &dice).is_ok());
    for levels in [MAX_DEPTH + 2, 100] {
        let error = new_page(&nested(levels), &dice).unwrap_err();
        assert!(error.to_string().contains("20 levels"), "{error}");
    }
}

#[test]
fn marks_become_tags_that_never_cross() {
    let json = json!({ "root": [{ "type": "core/paragraph", "props": { "text": "abcdef", "marks": [
        { "type": "bold", "from": 0, "to": 4 },
        { "type": "italic", "from": 2, "to": 6 },
        { "type": "link", "from": 3, "to": 5, "href": "/a?b&c" },
    ] } }] });
    let page = new_page(&json, &Dice::new(1)).unwrap();
    assert_eq!(
        html(&page),
        "<p><strong>ab<em>c</em></strong><a href=\"/a?b&amp;c\"><strong><em>d</em></strong><em>e</em></a><em>f</em></p>"
    );
}

#[test]
fn an_element_from_a_newer_version_is_kept_and_what_is_inside_is_shown() {
    let json = json!({ "format": 1, "root": [
        { "id": "aaaaaaaaaa", "type": "core/tabs", "version": 3, "props": { "open": 1.5, "x": { "y": [] } },
          "style": { "phone": { "gap": "space.2" } },
          "slots": { "second": [{ "id": "bbbbbbbbbb", "type": "core/paragraph", "version": 1, "props": { "text": "In" } }] } },
        { "id": "cccccccccc", "type": "core/paragraph", "version": 2, "props": { "text": "<b>" } },
    ] });
    let page = stored(&json).unwrap();
    assert_eq!(page.to_json(), json, "nothing is lost");
    assert_eq!(html(&page), "<p>In</p>");

    let dice = Dice::new(1);
    let (tabs, inside): (BlockId, BlockId) = ("aaaaaaaaaa".parse().unwrap(), "bbbbbbbbbb".parse().unwrap());
    let change = |edit: Edit| page.edited(&[edit], &dice);
    let edited = change(Edit::ReplaceText {
        block: inside,
        text: "New".into(),
        marks: vec![],
    });
    assert_eq!(
        edited.unwrap().page.to_json()["root"][0]["props"],
        json["root"][0]["props"]
    );
    let set = change(Edit::Set {
        block: tabs,
        settings: json!({ "open": 2 }).as_object().unwrap().clone(),
    });
    assert!(
        set.unwrap_err()
            .to_string()
            .contains("only be copied, moved or removed")
    );
    let insert = change(Edit::Insert {
        block: json!({ "type": "acme/slider" }),
        at: At::EndOf(None),
    });
    assert!(insert.unwrap_err().to_string().contains("no element `acme/slider`"));
}

#[test]
fn edits_are_all_or_nothing() {
    let dice = Dice::new(4);
    let page = new_page(&paragraphs(2, "a"), &dice).unwrap();
    let [first, second] = [page.root()[0].id(), page.root()[1].id()];
    let edits = [Edit::Remove { block: first }, Edit::Remove { block: first }];
    let error = page.edited(&edits, &dice).unwrap_err().to_string();
    assert!(
        error.starts_with("edit 2 of 2") && error.contains("Nothing was changed"),
        "{error}"
    );

    let edits = [
        Edit::Move {
            block: second,
            at: At::Before(first),
        },
        Edit::Insert {
            block: json!({ "type": "core/heading", "props": { "level": 2, "text": "Hi" } }),
            at: At::After(second),
        },
    ];
    let edited = page.edited(&edits, &dice).unwrap();
    let order: Vec<_> = edited.page.root().iter().map(super::Element::id).collect();
    assert_eq!(order, [second, edited.inserted[0], first]);
    assert_eq!(edited.touched, [(second, What::Moved)].into());
}

#[test]
fn an_edit_reads_from_json_or_says_what_it_needs() {
    let read = |json: Json| Edit::from_json(json.as_object().unwrap());
    let id: BlockId = "aaaaaaaaaa".parse().unwrap();
    assert_eq!(
        read(json!({ "do": "replace_text", "block": "aaaaaaaaaa", "text": "Hi",
            "marks": [{ "type": "bold", "from": 0, "to": 2 }] })),
        Ok(Some(Edit::ReplaceText {
            block: id,
            text: "Hi".into(),
            marks: vec![Mark {
                from: 0,
                to: 2,
                kind: MarkKind::Bold
            }],
        }))
    );
    assert_eq!(
        read(json!({ "do": "move", "block": "aaaaaaaaaa", "at": { "end_of": null } })),
        Ok(Some(Edit::Move {
            block: id,
            at: At::EndOf(None)
        }))
    );
    assert_eq!(read(json!({ "do": "set_title" })), Ok(None));
    for (json, expected) in [
        (json!({ "do": "remove" }), "needs `block`"),
        (json!({ "do": "move", "block": "aaaaaaaaaa" }), "`at` is one of"),
        (
            json!({ "do": "move", "block": "aaaaaaaaaa", "at": { "after": null } }),
            "`at` is one of",
        ),
        (
            json!({ "do": "remove", "block": "aaaaaaaaaa", "force": true }),
            "no `force`",
        ),
        (
            json!({ "do": "set", "block": "aaaaaaaaaa", "settings": {} }),
            "needs `settings`",
        ),
        (json!({ "do": "set_marks", "block": "aaaaaaaaaa" }), "needs `marks`"),
    ] {
        let message = read(json).unwrap_err().to_string();
        assert!(message.contains(expected), "{message}");
    }
}

#[test]
fn differences_say_everything_and_no_more() {
    for seed in 0..300 {
        let dice = Dice::new(seed);
        let was = random_page(&dice);
        let now = random_changes(&dice, &was, 3);
        let differences = was.differences(&now);
        assert_eq!(differences.is_empty(), was == now, "seed {seed}");
        // Whatever isn't mentioned is the same in both.
        let mentioned: BTreeSet<BlockId> = differences.iter().map(|difference| difference.block).collect();
        let (one, other) = (Flat::new(&was), Flat::new(&now));
        for id in one.elements.keys().chain(other.elements.keys()) {
            if !mentioned.contains(id) {
                assert_eq!(one.elements.get(id), other.elements.get(id), "seed {seed}");
                assert_eq!(
                    place(&one.places, *id).map(|place| place.0),
                    place(&other.places, *id).map(|place| place.0)
                );
            }
        }
    }
}

#[test]
fn moving_one_of_many_is_one_difference() {
    let dice = Dice::new(1);
    let page = new_page(&paragraphs(10, "a"), &dice).unwrap();
    let first = page.root()[0].id();
    let at = At::EndOf(None);
    let now = page.edited(&[Edit::Move { block: first, at }], &dice).unwrap().page;
    let found: Vec<_> = page
        .differences(&now)
        .into_iter()
        .map(|one| (one.block, one.what))
        .collect();
    assert_eq!(found, [(first, What::Moved)]);
}

#[test]
fn words_put_together_give_both_texts() {
    assert_eq!(
        words("We close at 16 on Saturdays.", "We close at 14 on Saturdays."),
        [
            Word::Same("We close at ".into()),
            Word::Removed("16".into()),
            Word::Added("14".into()),
            Word::Same(" on Saturdays.".into()),
        ]
    );
    let vocabulary = ["bread", " ", "Blåbær", ",", "🫐", "\n", "the", "a"];
    for seed in 0..500 {
        let dice = Dice::new(seed);
        let text = || (0..dice.below(12)).map(|_| *dice.one(&vocabulary)).collect::<String>();
        let (was, now) = (text(), text());
        let parts = words(&was, &now);
        let join = |keep: fn(&Word) -> Option<&String>| parts.iter().filter_map(keep).cloned().collect::<String>();
        let first = join(|word| match word {
            Word::Same(text) | Word::Removed(text) => Some(text),
            Word::Added(_) => None,
        });
        let second = join(|word| match word {
            Word::Same(text) | Word::Added(text) => Some(text),
            Word::Removed(_) => None,
        });
        assert_eq!((first, second), (was, now), "seed {seed}");
    }
    // Too long to compare word by word, but still right.
    let (was, now) = ("a ".repeat(2_000), "b ".repeat(2_000));
    assert!(words(&was, &now).len() <= 4_000);
}

#[test]
fn undoing_everything_in_reverse_gives_the_same_page() {
    for seed in 0..200 {
        let dice = Dice::new(seed);
        let mut versions = vec![random_page(&dice)];
        for _ in 0..10 {
            versions.push(random_changes(&dice, versions.last().unwrap(), 1));
        }
        let mut now = versions.last().unwrap().clone();
        for pair in versions.windows(2).rev() {
            now = now.revert(&pair[0], &pair[1]).unwrap().unwrap();
        }
        assert_eq!(now, versions[0], "seed {seed}");
    }
}

/// Undoing one change of two leaves the other as it is, or changes nothing at all.
#[test]
fn undoing_one_change_keeps_what_others_did_since() {
    let (mut kept, mut clashed) = (0, 0);
    for seed in 0..4_000 {
        let dice = Dice::new(seed);
        let before = random_page(&dice);
        let after = random_changes(&dice, &before, 1);
        let now = random_changes(&dice, &after, 1);
        let mine = before.differences(&after);
        let theirs = after.differences(&now);
        if mine.is_empty() || theirs.is_empty() {
            continue;
        }
        match now.revert(&before, &after).unwrap() {
            Ok(result) => {
                kept += 1;
                for difference in &theirs {
                    let found = result.get(difference.block).map(super::Element::props);
                    let expected = now.get(difference.block).map(super::Element::props);
                    let undone = mine.iter().any(|one| one.block == difference.block);
                    assert!(undone || found == expected, "seed {seed}: {difference:?}");
                }
                for difference in &mine {
                    let is = |page: &Page| {
                        let element = page.get(difference.block)?;
                        Some(super::compare::part(element, &difference.what))
                    };
                    match difference.what {
                        What::Text | What::Setting(_) | What::Style(_) => {
                            assert_eq!(is(&result), is(&before), "seed {seed}")
                        }
                        What::Added => assert!(result.get(difference.block).is_none(), "seed {seed}"),
                        What::Removed => assert!(result.get(difference.block).is_some(), "seed {seed}"),
                        What::Moved => {}
                    }
                }
            }
            Err(clashes) => {
                clashed += 1;
                assert!(!clashes.is_empty(), "seed {seed}");
            }
        }
    }
    assert!(kept > 100 && clashed > 50, "both happened: {kept} and {clashed}");
}

#[test]
fn a_paragraph_that_was_edited_since_is_not_undone() {
    let dice = Dice::new(1);
    let before = new_page(&paragraphs(2, "16"), &dice).unwrap();
    let [first, second] = [before.root()[0].id(), before.root()[1].id()];
    let write = |page: &Page, block: BlockId, text: &str| {
        let (text, marks) = (text.to_owned(), vec![]);
        page.edited(&[Edit::ReplaceText { block, text, marks }], &dice)
            .unwrap()
            .page
    };
    let after = write(&before, first, "14");

    let other = write(&after, second, "Hello");
    assert_eq!(
        other.revert(&before, &after).unwrap(),
        Ok(write(&before, second, "Hello"))
    );
    let same = write(&after, first, "15");
    assert_eq!(same.revert(&before, &after).unwrap(), Err(vec![(first, What::Text)]));
    // Someone put it back by hand.
    assert_eq!(before.revert(&before, &after).unwrap(), Ok(before.clone()));
}

#[test]
fn plain_text_has_a_line_for_each_text() {
    let json = json!({ "root": [
        { "type": "core/heading", "props": { "level": 1, "text": "Bread" } },
        { "type": "core/list", "slots": { "default": [
            { "type": "core/list-item", "props": { "text": "Rye" }, "slots": { "default": [
                { "type": "core/list", "slots": { "default": [{ "type": "core/list-item", "props": { "text": "Dark" } }] } }
            ] } },
        ] } },
    ] });
    let page = new_page(&json, &Dice::new(1)).unwrap();
    assert_eq!(page.to_plain_text(), "Bread\n\n- Rye\n  - Dark");
}

fn picture_page(more: &Json) -> Page {
    let mut props = json!({ "picture": PICTURES[0] });
    props.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let root = json!([{ "id": "pppppppppp", "type": "core/picture", "version": 1, "props": props }]);
    stored(&json!({ "format": 1, "root": root })).unwrap()
}

#[test]
fn a_picture_says_what_it_can_hold() {
    let page = picture_page(&json!({ "caption": "One\ntwo" }));
    assert_eq!(
        page.to_json()["root"][0]["props"],
        json!({ "picture": PICTURES[0], "description": "", "decorative": false, "caption": "One two", "width": "text" }),
        "what is left out has its usual value, and words are on one line"
    );
    let placed = page.pictures().next().unwrap();
    assert!(placed.lacks_description());
    let page = picture_page(&json!({ "description": "A loaf", "decorative": true }));
    let placed = page.pictures().next().unwrap();
    assert_eq!(
        (placed.description, placed.lacks_description()),
        ("", false),
        "it stays, and isn't used"
    );

    let refused = |props: Json| {
        let block = json!({ "type": "core/picture", "props": props });
        let edit = Edit::Insert {
            block,
            at: At::EndOf(None),
        };
        let error = Page::default().edited(&[edit], &Dice::new(1)).unwrap_err();
        error.to_string()
    };
    for (props, says) in [
        (
            json!({}),
            "`picture` of a `core/picture` must be the id of a picture, not missing",
        ),
        (
            json!({ "picture": "https://example.com/a.jpg" }),
            "must be the id of a picture",
        ),
        (
            json!({ "picture": PICTURES[0], "width": "huge" }),
            "must be `text` or `wide`",
        ),
        (
            json!({ "picture": PICTURES[0], "caption": "a".repeat(MAX_WORDS + 1) }),
            "at most 2000 characters",
        ),
        (json!({ "picture": PICTURES[0], "description": 5 }), "must be text"),
        (
            json!({ "picture": PICTURES[0], "src": "/a.jpg" }),
            "has no setting `src`",
        ),
    ] {
        let error = refused(props);
        assert!(error.contains(says), "{error}");
    }
}

#[test]
fn a_picture_is_an_element_that_two_people_can_change() {
    let dice = Dice::new(1);
    let page = picture_page(&json!({}));
    let set = |page: &Page, settings: Json| {
        let block = "pppppppppp".parse().unwrap();
        let settings = settings.as_object().unwrap().clone();
        page.edited(&[Edit::Set { block, settings }], &dice).unwrap()
    };
    let hers = set(&page, json!({ "description": "A loaf" }));
    let both = set(&hers.page, json!({ "width": "wide" }));
    let what: Vec<_> = both.touched.iter().map(|(_, what)| what.name()).collect();
    assert_eq!(what, ["setting:width"]);
    let differs: Vec<_> = page.differences(&both.page).iter().map(|one| one.what.name()).collect();
    assert_eq!(differs, ["setting:description", "setting:width"]);
    let without_hers = both.page.revert(&page, &hers.page).unwrap().unwrap();
    assert_eq!(
        without_hers,
        picture_page(&json!({ "width": "wide" })),
        "taking hers back leaves the other's"
    );
}

#[test]
fn visitors_get_pictures_that_fit_their_screen() {
    let of = |picture: usize, more: Json| {
        let mut more = more;
        more["picture"] = json!(PICTURES[picture]);
        html(&picture_page(&more))
    };
    let key = "1".repeat(43);
    assert_eq!(
        of(
            0,
            json!({ "description": "\"Fresh\" <bread>", "caption": "A & B", "width": "wide" })
        ),
        format!(
            "<figure class=\"is-wide\"><img src=\"/media/{key}/1280.webp\" srcset=\"/media/{key}/320.webp 320w, \
             /media/{key}/640.webp 640w, /media/{key}/1280.webp 1280w, /media/{key}/1600.webp 1600w\" sizes=\"100vw\" \
             width=\"1600\" height=\"800\" alt=\"&quot;Fresh&quot; &lt;bread&gt;\" fetchpriority=\"high\" \
             decoding=\"async\"><figcaption>A &amp; B</figcaption></figure>"
        )
    );
    let moving = of(1, json!({}));
    let key = "2".repeat(43);
    for part in [
        "<input class=\"stop\" type=\"checkbox\" id=\"stop-pppppppppp\"><label for=\"stop-pppppppppp\"><span>Stop</span></label>"
            .into(),
        format!("<source media=\"(prefers-reduced-motion: reduce)\" srcset=\"/media/{key}/still.webp\">"),
        format!("<img src=\"/media/{key}/1600.webp\" width=\"1600\" height=\"800\" alt=\"\""),
        format!("<img class=\"still\" src=\"/media/{key}/still.webp\""),
    ] {
        assert!(moving.contains(&part), "{part} in {moving}");
    }
    let pictures = pictures();
    let still = Look {
        stop: None,
        ..Look::plain(&pictures)
    };
    let in_a_list = picture_page(&json!({ "picture": PICTURES[1] })).to_html(&still);
    assert!(
        in_a_list.starts_with(&format!("<figure><img src=\"/media/{key}/still.webp\"")),
        "{in_a_list}"
    );
    assert!(!in_a_list.contains("1600.webp"), "{in_a_list}");
    assert!(of(2, json!({})).starts_with("<figure><img class=\"drawing\" src=\"/media/"));
    let trashed = of(3, json!({ "caption": "Gone", "description": "Secret" }));
    assert_eq!(
        trashed,
        "<figure><svg class=\"empty\" width=\"1600\" height=\"800\" viewBox=\"0 0 1600 800\" \
         aria-hidden=\"true\"></svg></figure>",
        "an empty place of the same shape, that says nothing"
    );
    assert_eq!(of(4, json!({ "caption": "Gone" })), "", "nothing comes back there");
}

#[test]
fn only_the_first_picture_is_fetched_at_once() {
    let element = |picture: usize| json!({ "type": "core/picture", "props": { "picture": PICTURES[picture] } });
    let root = json!([element(3), element(0), element(0), element(1)]);
    let page = new_page(&json!({ "root": root }), &Dice::new(1)).unwrap();
    let pictures = pictures();
    let look = Look::plain(&pictures);
    let count = |html: &str| {
        (
            html.matches("fetchpriority").count(),
            html.matches("loading=\"lazy\"").count(),
        )
    };
    assert_eq!(count(&page.to_html(&look)), (1, 3));
    let below = Look {
        first_at_once: false,
        ..look
    };
    assert_eq!(count(&page.to_html(&below)), (0, 4), "there is one above them");
}

#[test]
fn programs_are_told_what_became_of_each_picture() {
    let pictures = pictures();
    let json = pictures.to_json(false);
    let states: Vec<_> = json
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["state"].as_str().unwrap())
        .collect();
    assert_eq!(states, ["there", "there", "there", "trash", "gone"]);
    assert_eq!(
        json[0]["copies"][0]["address"],
        format!("/media/{}/320.webp", "1".repeat(43))
    );
    assert_eq!(
        json[3],
        json!({ "id": PICTURES[3], "state": "trash", "width": 1600, "height": 800 })
    );
    assert_eq!(pictures.to_json(true)[0]["name"], "a.jpg");
}

/// Lists inside each other, each put into the innermost by an edit of its own. A page has at most 20 levels, so it's
/// refused, and the program goes on. A stack that is full would end the whole server, so this is done in a program of its
/// own, with a stack as large as those of the server.
#[test]
fn edits_that_go_deeper_than_a_page_are_refused_and_do_not_end_the_program() {
    const CHILD: &str = "COMPONENTOR_TEST_DEEP";
    if let Ok(way) = std::env::var(CHILD) {
        let thread = std::thread::Builder::new().stack_size(2 * 1024 * 1024);
        let doing = thread.spawn(move || {
            let (page, edits) = deep(way == "move");
            page.edited(&edits, &Dice::new(1)).unwrap_err().to_string()
        });
        assert!(doing.unwrap().join().unwrap().contains("at most 20 levels deep"));
        return;
    }
    for way in ["insert", "move"] {
        let test = "page::tests::edits_that_go_deeper_than_a_page_are_refused_and_do_not_end_the_program";
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([test, "--exact", "--nocapture"])
            .env(CHILD, way)
            .output()
            .unwrap();
        assert!(
            child.status.success(),
            "{way}: {}: {}",
            child.status,
            String::from_utf8_lossy(&child.stderr)
        );
    }
}

/// A page and edits that together make lists 2,000 levels deep.
fn deep(by_moving: bool) -> (Page, Vec<Edit>) {
    let id = |letter: char, number: usize| format!("{letter}{number:09}");
    // Ten lists with a point in each, inside each other: 20 levels.
    let chain = |number: usize| {
        (0..10).rev().fold(json!([]), |inside, level| {
            let item = json!({ "id": id('b', number * 10 + level), "type": "core/list-item", "props": { "text": "" }, "slots": { "default": inside } });
            json!([{ "id": id('a', number * 10 + level), "type": "core/list", "slots": { "default": [item] } }])
        })
    };
    let into = |number: usize| json!({ "end_of": id('b', number * 10 - 1) });
    let (count, edits): (usize, Vec<Json>) = if by_moving {
        let moves = (1..100).map(|number| json!({ "do": "move", "block": id('a', number * 10), "at": into(number) }));
        (100, moves.collect())
    } else {
        let inserts = (1..100).map(|number| json!({ "do": "insert", "block": chain(number)[0], "at": into(number) }));
        (1, inserts.collect())
    };
    let root: Vec<Json> = (0..count).map(|number| chain(number)[0].clone()).collect();
    let page = new_page(&json!({ "root": root }), &Dice::new(1)).unwrap();
    let edits = edits
        .iter()
        .map(|edit| Edit::from_json(edit.as_object().unwrap()).unwrap().unwrap());
    (page, edits.collect())
}

/// One element at a time, as the rule says it: it stands in the same place, and nothing around it has changed sides.
#[test]
fn what_is_where_it_was_is_found_for_all_at_once() {
    let around = |page: &Page, id: BlockId| -> Option<(Option<BlockId>, Vec<BlockId>, Vec<BlockId>)> {
        let holder = page.holders().get(&id).copied();
        let ids: Vec<BlockId> = page.elements().map(|one| one.id).collect();
        let there: Vec<BlockId> = ids
            .iter()
            .copied()
            .filter(|id| page.holders().get(id).copied() == holder)
            .collect();
        let at = there.iter().position(|other| *other == id)?;
        Some((holder, there[..at].to_vec(), there[at + 1..].to_vec()))
    };
    let (mut stayed, mut left) = (0, 0);
    for seed in 0..200 {
        let dice = Dice::new(seed);
        let was = random_page(&dice);
        let now = random_changes(&dice, &was, 4);
        let found = now.in_place(&was);
        for id in now.elements().map(|one| one.id) {
            let is_there = around(&was, id).is_some_and(|(was_in, was_before, was_after)| {
                let (is_in, before, after) = around(&now, id).unwrap();
                is_in == was_in
                    && !before.iter().any(|other| was_after.contains(other))
                    && !after.iter().any(|other| was_before.contains(other))
            });
            assert_eq!(found.contains(&id), is_there, "seed {seed}");
            *(if is_there { &mut stayed } else { &mut left }) += 1;
        }
    }
    assert!(stayed > 100 && left > 100, "{stayed} {left}");
}

/// What came with something that was made already is known until somebody has written something else, whichever way.
#[test]
fn an_example_is_one_until_somebody_writes() {
    let dice = Dice::new(1);
    let text = "<section>\n  <heading level=\"2\">What you do</heading>\n  <paragraph>1</paragraph>\n  <button>Order</button>\n</section>";
    let page = Page::from_new_text(text, &Elements::built_in(), &dice)
        .unwrap()
        .as_examples();
    let left = |page: &Page| -> Vec<String> {
        let all = page.elements().filter_map(crate::page::Element::example);
        all.map(str::to_owned).collect()
    };
    assert_eq!(left(&page), ["What you do", "Order"]);
    // It's stored, the code says nothing about it, and it's still one after something else has changed there.
    let stored = Page::from_json(&page.to_json(), &Elements::built_in()).unwrap();
    assert_eq!(left(&stored), ["What you do", "Order"]);
    assert_eq!(page.to_text(false).trim(), text);
    let in_code = |from: &Page, was: &str, now: &str| {
        let edits = from
            .edits_from_text(&from.to_text(false).replace(was, now), &dice)
            .unwrap();
        from.edited(&edits, &dice).unwrap().page
    };
    let wide = in_code(
        &page,
        "<heading level=\"2\">",
        "<heading level=\"2\" style=\"color: color.soft\">",
    );
    assert_eq!(left(&wide), ["What you do", "Order"]);
    let written = in_code(&wide, "What you do", "We bake");
    assert_eq!(left(&written), ["Order"]);
    let id = page
        .elements()
        .find(|element| element.plain() == Some("What you do"))
        .unwrap()
        .id();
    let replace = |text: &str| Edit::ReplaceText {
        block: id,
        text: text.into(),
        marks: Vec::new(),
    };
    let written = page.edited(&[replace("We bake")], &dice).unwrap().page;
    assert_eq!(left(&written), ["Order"]);
    assert_eq!(
        left(&written.edited(&[replace("What you do")], &dice).unwrap().page),
        ["What you do", "Order"]
    );
    // Somebody can say that it's right as it is, and the same words written by a person are no example.
    let style = json!({ "example": null }).as_object().unwrap().clone();
    let kept = page.edited(&[Edit::SetStyle { block: id, style }], &dice).unwrap().page;
    assert_eq!(left(&kept), ["Order"]);
    assert!(left(&Page::from_new_text(text, &Elements::built_in(), &dice).unwrap()).is_empty());
    // A copy of an example is one too.
    let copy = Edit::Duplicate { block: id, copy: None };
    assert_eq!(left(&page.edited(&[copy], &dice).unwrap().page).len(), 3);
}
