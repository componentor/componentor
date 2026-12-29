//! One SVG file, as an icon.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;

use componentor_core::icons::{Drawing, MOST_PARTS, NoIcon, Part, is_element, takes};
use componentor_pictures::svg::copy_of;
use componentor_pictures::{Found, Limits, Refused};
use roxmltree::{Document, Node};

/// How large a file can be. What drawing programs write around a small icon can be much more than the icon.
pub const LARGEST: usize = 128 * 1024;
/// How long one may take.
const IN_TIME: Duration = Duration::from_secs(2);
/// How many parts can be in each other, before the icon says how many.
const DEEPEST: usize = 32;

/// Why a file is no icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Why {
    /// It isn't an SVG file, or a broken one.
    NotAnSvg,
    /// It has something that can do harm: a script, a web page, or something from another address.
    Unsafe,
    /// It has a picture inside.
    Picture,
    /// It has text, which looks different on every computer.
    Text,
    /// It has an effect, a pattern or something else that icons can't have.
    Unknown,
    /// It's too large or has too many parts.
    TooMuch,
    /// It shows nothing.
    Empty,
}

impl Why {
    /// Every reason.
    pub const ALL: [Self; 7] = [
        Self::NotAnSvg,
        Self::Unsafe,
        Self::Picture,
        Self::Text,
        Self::Unknown,
        Self::TooMuch,
        Self::Empty,
    ];
}

/// Read a file.
///
/// # Errors
///
/// [`Why`] it's no icon.
pub fn read(file: &[u8]) -> Result<Drawing, Why> {
    if file.len() > LARGEST {
        return Err(Why::TooMuch);
    }
    let limits = Limits {
        bytes: LARGEST as u64,
        pixels: 0,
        motion: 0,
        time: IN_TIME,
        ..Limits::default()
    };
    // As with pictures: one that breaks the reader says nothing about the next.
    catch_unwind(AssertUnwindSafe(|| {
        let (copy, _) = copy_of(file, &limits).map_err(|refused| why(&refused))?;
        from_copy(&copy)
    }))
    .unwrap_or(Err(Why::NotAnSvg))
}

fn why(refused: &Refused) -> Why {
    match refused {
        Refused::Suspicious(found) => match found.first().map(|finding| finding.found) {
            Some(Found::TooDeep | Found::TooMuch | Found::HugeEffect | Found::Loop) => Why::TooMuch,
            Some(Found::EmbeddedFile) => Why::Picture,
            _ => Why::Unsafe,
        },
        Refused::TooLarge { .. } | Refused::TooSlow => Why::TooMuch,
        _ => Why::NotAnSvg,
    }
}

/// The icon in a copy, which has everything in one form: no style sheets, no short ways to write things, and references
/// that lead somewhere.
fn from_copy(copy: &str) -> Result<Drawing, Why> {
    let document = Document::parse(copy).map_err(|_| Why::NotAnSvg)?;
    let root = document.root_element();
    let mut reader = Reader { root, left: MOST_PARTS };
    let inside = reader.parts(root, 0)?;
    // What the drawing says for all of it, such as that it's only lines.
    let whole = reader.part("g", root, inside)?;
    let seen = root.attribute("viewBox").ok_or(Why::NotAnSvg)?;
    // Numbers as they are in a copy, `.5`, and not as others write them.
    Drawing::new(seen, vec![whole]).map_err(|no| match no {
        NoIcon::Empty => Why::Empty,
        NoIcon::TooMuch => Why::TooMuch,
    })
}

struct Reader<'a, 'n> {
    root: Node<'a, 'n>,
    /// How many more parts there can be. A part that is shown again counts again.
    left: usize,
}

impl<'a, 'n> Reader<'a, 'n> {
    fn parts(&mut self, node: Node<'a, 'n>, deep: usize) -> Result<Vec<Part>, Why> {
        if deep > DEEPEST {
            return Err(Why::TooMuch);
        }
        let inside = node.children().filter(Node::is_element);
        inside.map(|child| self.element(child, deep)).collect()
    }

    fn element(&mut self, node: Node<'a, 'n>, deep: usize) -> Result<Part, Why> {
        self.left = self.left.checked_sub(1).ok_or(Why::TooMuch)?;
        match node.tag_name().name() {
            "image" => Err(Why::Picture),
            "text" | "textPath" | "tspan" => Err(Why::Text),
            "use" => self.shown_again(node, deep),
            name if is_element(name) => {
                let inside = self.parts(node, deep + 1)?;
                self.part(name, node, inside)
            }
            _ => Err(Why::Unknown),
        }
    }

    /// An icon has no part that shows another one again. It has the other one twice.
    fn shown_again(&mut self, node: Node<'a, 'n>, deep: usize) -> Result<Part, Why> {
        let id = node.attribute("href").and_then(|href| href.strip_prefix('#'));
        let shown = id.and_then(|id| self.root.descendants().find(|part| part.attribute("id") == Some(id)));
        let shown = shown.ok_or(Why::NotAnSvg)?;
        // These have a size of their own, in which what is inside is fitted.
        if deep > DEEPEST || matches!(shown.tag_name().name(), "svg" | "symbol") {
            return Err(Why::Unknown);
        }
        let there = self.element(shown, deep + 1)?;
        let [x, y] = ["x", "y"].map(|side| node.attribute(side).unwrap_or("0"));
        let moved = Part::new("g", [("transform", format!("translate({x} {y})"))], vec![there]).ok_or(Why::Unknown)?;
        self.part("g", node, vec![moved])
    }

    /// `node` as an `element` with these parts. What makes no difference for an icon is left out, and one that can't be
    /// right without something isn't taken.
    fn part(&self, element: &str, node: Node<'a, 'n>, parts: Vec<Part>) -> Result<Part, Why> {
        let mut attributes = Vec::new();
        for attribute in node.attributes() {
            let (name, value) = (attribute.name(), attribute.value());
            if name == "style"
                && ["mix-blend-mode", "transform-origin"]
                    .iter()
                    .any(|one| value.contains(one))
            {
                return Err(Why::Unknown);
            }
            if name == "filter" || (name.starts_with("marker") && value != "none") {
                return Err(Why::Unknown);
            }
            // The place of the whole drawing isn't that of the group that stands for it.
            let value = its_number(name, value);
            match takes(element, name, &value) {
                // `visible` and the other ways to be there.
                Some(false) if name == "display" => {}
                Some(false) => return Err(Why::Unknown),
                Some(true) => attributes.push((name, value)),
                None => {}
            }
        }
        Part::new(element, attributes, parts).ok_or(Why::Unknown)
    }
}

/// A copy calls its parts `a0`, `a1` and so on, and an icon has only the number.
fn its_number(name: &str, value: &str) -> String {
    let number = |value: &str| value.strip_prefix('a').map(str::to_owned);
    let found = match name {
        "id" => number(value),
        "href" => value
            .strip_prefix('#')
            .and_then(number)
            .map(|number| format!("@{number}")),
        _ => {
            let inside = value.strip_prefix("url(#").and_then(|rest| rest.strip_suffix(')'));
            inside.and_then(number).map(|number| format!("@{number}"))
        }
    };
    found.unwrap_or_else(|| value.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn svg(inside: &str) -> String {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 24 24">{inside}</svg>"#
        )
    }

    fn html(file: &str) -> String {
        read(file.as_bytes())
            .unwrap_or_else(|why| panic!("{why:?}: {file}"))
            .html("x", "")
    }

    #[test]
    fn a_line_icon_and_a_filled_one_look_as_they_did() {
        let line = r##"<?xml version="1.0"?><!-- by a program --><svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"
            viewBox="0 0 24 24" fill="none" stroke="#000000" stroke-width="2" stroke-linecap="round" class="icon">
            <title>Arrow</title><path d="M5 12h14"/><polyline points="12 5 19 12 12 19"/></svg>"##;
        assert_eq!(
            html(line),
            "<svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><g fill=\"currentColor\" stroke=\"none\" stroke-width=\"1\" \
             stroke-linecap=\"butt\" stroke-linejoin=\"miter\"><g fill=\"none\" stroke=\"currentColor\" \
             stroke-linecap=\"round\" stroke-width=\"2\"><path d=\"M5 12h14\"/><polyline points=\"12 5 19 12 12 19\"/></g></g></svg>"
        );
        let filled = html(&svg(r#"<path fill-rule="evenodd" d="M1 1h9v9z"/>"#));
        assert!(
            filled.contains("<g><path d=\"M1 1h9v9z\" fill-rule=\"evenodd\"/></g>"),
            "{filled}"
        );
        assert!(
            !read(svg(r##"<style>.a{fill:#123}</style><path class="a" d="M1 1h9v9z"/>"##).as_bytes())
                .unwrap()
                .has_colors()
        );
    }

    #[test]
    fn colors_gradients_masks_and_parts_shown_again_are_kept() {
        let two = html(&svg(
            r##"<style>.a{fill:#f00}.b{fill:#00f}</style><circle class="a" r="4"/><circle class="b" r="2"/>"##,
        ));
        assert!(
            two.contains("fill=\"#ff0000\"") && two.contains("fill=\"#0000ff\""),
            "{two}"
        );
        let gradient = html(&svg(
            r##"<defs><linearGradient id="My Layer"><stop stop-color="red"/><stop offset="1" stop-color="blue"/></linearGradient></defs><path fill="url(#My Layer)" d="M1 1h9v9z"/>"##,
        ));
        assert!(
            gradient.contains("id=\"x-0\"") && gradient.contains("fill=\"url(#x-0)\""),
            "{gradient}"
        );
        assert!(!gradient.contains("My Layer"));
        let mask = html(&svg(
            r##"<mask id="m" style="mask-type:alpha"><rect width="24" height="24" fill="#D9D9D9"/></mask><g mask="url(#m)"><path d="M1 1h9v9z" fill="#1C1B1F"/></g>"##,
        ));
        assert!(
            mask.contains("mask-type=\"alpha\"") && mask.contains("currentColor"),
            "{mask}"
        );
        let again = html(&svg(
            r##"<defs><path id="p" d="M1 1h9v9z"/></defs><use xlink:href="#p" x="3"/>"##,
        ));
        assert!(
            again.contains("<g transform=\"translate(3 0)\"><path d=\"M1 1h9v9z\"/></g>"),
            "{again}"
        );
    }

    #[test]
    fn hostile_files_are_left_out() {
        for (inside, why) in [
            (r"<script>alert(1)</script><path d='M1 1h9z'/>", Why::Unsafe),
            (r"<path onclick='alert(1)' d='M1 1h9z'/>", Why::Unsafe),
            (
                r"<foreignObject><body xmlns='http://www.w3.org/1999/xhtml'>x</body></foreignObject>",
                Why::Unsafe,
            ),
            (
                r"<a xlink:href='javascript:alert(1)'><path d='M1 1h9z'/></a>",
                Why::Unsafe,
            ),
            (r"<use xlink:href='https://example.com/a.svg#b'/>", Why::Unsafe),
            (
                r"<style>@import url(https://example.com/a.css);</style><path d='M1 1h9z'/>",
                Why::Unsafe,
            ),
            (
                r"<path d='M1 1h9z' style='fill:url(https://example.com/a)'/>",
                Why::Unsafe,
            ),
            (
                r"<image href='https://example.com/a.png' width='9' height='9'/>",
                Why::Unsafe,
            ),
            (
                r"<image href='data:image/png;base64,iVBORw0KGgo=' width='9' height='9'/>",
                Why::Picture,
            ),
            (r"<text x='1' y='9'>Hi</text>", Why::Text),
            (
                r"<filter id='f'><feGaussianBlur stdDeviation='2'/></filter><path filter='url(#f)' d='M1 1h9z'/>",
                Why::Unknown,
            ),
            (r"", Why::Empty),
            (r"<path fill='none' d='M1 1h9z'/>", Why::Empty),
        ] {
            assert_eq!(read(svg(inside).as_bytes()).err(), Some(why), "{inside}");
        }
        let entities = r#"<!DOCTYPE svg [<!ENTITY a "aaaa"><!ENTITY b "&a;&a;">]><svg xmlns="http://www.w3.org/2000/svg">&b;</svg>"#;
        assert_eq!(read(entities.as_bytes()).err(), Some(Why::Unsafe));
        for no in ["", "hello", "<html></html>", "<svg", "\u{0}\u{1}"] {
            assert_eq!(read(no.as_bytes()).err(), Some(Why::NotAnSvg), "{no}");
        }
        assert_eq!(read(&[0x89, b'P', b'N', b'G']).err(), Some(Why::NotAnSvg));
        assert_eq!(read(&vec![b' '; LARGEST + 1]).err(), Some(Why::TooMuch));
        let deep = format!("{}<path d='M1 1h9z'/>{}", "<g>".repeat(60), "</g>".repeat(60));
        assert_eq!(read(svg(&deep).as_bytes()).err(), Some(Why::TooMuch));
        assert_eq!(
            read(svg(&"<path d='M1 1h9z'/>".repeat(2_000)).as_bytes()).err(),
            Some(Why::TooMuch)
        );
    }

    /// A few parts that show each other again would be millions.
    #[test]
    fn parts_that_multiply_are_too_much() {
        let mut inside = String::from("<defs><path id='p0' d='M1 1h9z'/>");
        for level in 1..12 {
            let again = format!("<use href='#p{}'/>", level - 1).repeat(8);
            inside += &format!("<g id='p{level}'>{again}</g>");
        }
        inside += "</defs><use href='#p11'/>";
        assert_eq!(read(svg(&inside).as_bytes()).err(), Some(Why::TooMuch));
    }
}
