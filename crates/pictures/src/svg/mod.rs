//! Drawings (SVG). They are text that can also hold scripts, web pages and links, so a drawing is read, checked, and
//! written anew from a list of what a drawing may contain (record 0009, Decision 10).
//!
//! | What | Then |
//! |---|---|
//! | It runs, it fetches, or it would use up the memory | the file is refused, with what it is and on which line |
//! | It isn't on the lists | it's left out of the copy. [`LeftOut`] says so when it can change how the drawing looks |
//! | It's on the lists, and we know exactly what it means | it's written anew, always in the same way |
//!
//! Dangers are looked for everywhere, also in what is left out anyway: a file that tries is not to be trusted with the
//! rest. The lists are the real wall. The search for dangers is there to tell people what is wrong with their file.
//!
//! **The copy is read again** as if a stranger had sent it, with the same checks, until it comes out as it went in. So a
//! mistake in the writing can't let anything through that the reading would have stopped.
//!
//! **And the copy is what is measured** (see `cost`), not the file it was made from. It's in a normal form: no style
//! sheets, no short ways to write things, and no value that a browser could read in another way than we do.
//!
//! The parts that are left out silently can't be seen in a picture: notes from drawing programs, titles, descriptions,
//! and names that nothing in the drawing refers to. They can say who made it and where.

mod attribute;
mod color;
mod cost;
mod css;
mod link;
mod lists;
mod number;
mod path;
mod scan;
mod transform;
mod value;
mod work;

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;

use roxmltree::{Document, Node, NodeId, ParsingOptions};
use serde::{Deserialize, Serialize};

use crate::clock::Clock;
use crate::format::Format;
use crate::refused::{Finding, Found, Refused};
use crate::{CopyKind, Limits, Made, PictureCopy};
use css::Sheets;
use link::Link;
use value::{Piece, Set};
use work::{Stop, Work, at_most};

/// The headers that an SVG file must be sent with, whoever asks for it. They are the second wall, for those who open
/// its address on its own: the first two forbid scripts and everything from other addresses, and the browser may not
/// guess that the file is something else.
pub const HEADERS: [(&str, &str); 3] = [
    (
        "Content-Security-Policy",
        "default-src 'none'; style-src 'unsafe-inline'; img-src data:; sandbox",
    ),
    ("Content-Type", "image/svg+xml; charset=utf-8"),
    ("X-Content-Type-Options", "nosniff"),
];

/// What a drawing lost that can change how it looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum LeftOut {
    /// It moved. The copy stands still, as it was before anything moved.
    Motion,
    /// Its own fonts. Text in it gets a font that the visitor has.
    Fonts,
    /// Links on its parts. They don't work in a picture anyway.
    Links,
    /// Styles that aren't on the list, such as those for dark screens, for paper, and with variables.
    Styles,
    /// Kinds of parts that aren't on the list, or that lead nowhere.
    Parts,
}

const SVG: &str = "http://www.w3.org/2000/svg";
const XLINK: &str = "http://www.w3.org/1999/xlink";
const XHTML: &str = "http://www.w3.org/1999/xhtml";
const XML: &str = "http://www.w3.org/XML/1998/namespace";

/// As many as a person can use. The first one is enough to refuse the file.
const MOST_FINDINGS: usize = 20;
/// How often a copy is read again. Nearly all come out as they went in the first time.
const MOST_READINGS: u32 = 5;
/// What browsers use when a drawing doesn't say.
const USUAL_SIZE: (f64, f64) = (300.0, 150.0);
/// What the copy has instead of a picture inside the drawing. Nobody ever sees it: a drawing that shows one is made into
/// a picture as a whole (see `cost`), and what isn't shown isn't in the copy in the end.
const PICTURE: &str = "data:image/png;base64,";
/// How large letters are when a drawing doesn't say.
const USUAL_LETTER: f64 = 16.0;
const LARGEST_SIZE: f64 = 100_000.0;

pub use cost::{Cost, MOST, of as cost};
pub(crate) use scan::is_drawing;

pub(crate) fn make(file: &[u8], limits: &Limits, clock: Clock) -> Result<Made, Refused> {
    let mut work = Work::new(clock);
    let made = written(file, limits, &mut work)?;
    cost::check(&made.copy, &mut work)?;
    Ok(Made {
        format: Format::Svg,
        width: made.size.0,
        height: made.size.1,
        copies: vec![PictureCopy::new(CopyKind::Drawing, made.size, made.copy.into_bytes())],
        left_out: made.left_out.into_iter().collect(),
        hidden: Vec::new(),
    })
}

/// The copy of a drawing as it is before anybody asks whether it takes too long to draw. For icons, which have a shorter
/// list and lower limits of their own (record 0014), and for the tests: most of them are about what gets into a copy, and a
/// drawing with text is a good one for that too.
///
/// # Errors
///
/// [`Refused`] says what is wrong with the file.
pub fn copy_of(file: &[u8], limits: &Limits) -> Result<(String, Vec<LeftOut>), Refused> {
    let made = written(file, limits, &mut Work::new(Clock::new(limits.time)))?;
    Ok((made.copy, made.left_out.into_iter().collect()))
}

fn written(file: &[u8], limits: &Limits, work: &mut Work) -> Result<Written, Refused> {
    let whole = scan::text(file).ok_or(Refused::Damaged(Format::Svg))?;
    let mut made = rewrite(&whole, limits, work, true)?;
    drop(whole);
    for _ in 0..MOST_READINGS {
        let again = rewrite(&made.copy, limits, work, false).map_err(|refused| match refused {
            // The lines are those of the copy, which nobody has seen.
            Refused::Suspicious(mut found) => {
                found.iter_mut().for_each(|finding| finding.line = None);
                Refused::Suspicious(found)
            }
            refused => refused,
        })?;
        if again.copy == made.copy {
            return Ok(made);
        }
        made.copy = again.copy;
    }
    // Each reading takes something away, so this is one that somebody made for it.
    Err(Refused::Damaged(Format::Svg))
}

/// A copy, and what is known of it.
struct Written {
    copy: String,
    size: (u32, u32),
    left_out: BTreeSet<LeftOut>,
}

/// Check a drawing and write it anew. `is_first` is for the file as it came, and not a copy of it.
fn rewrite(whole: &str, limits: &Limits, work: &mut Work, is_first: bool) -> Result<Written, Refused> {
    let damaged = Refused::Damaged(Format::Svg);
    let text = scan::checked(whole).map_err(|(found, place)| {
        let line = Some(line(whole, place));
        Refused::Suspicious(vec![Finding { found, line }])
    })?;
    work.in_time().map_err(stopped)?;
    let options = ParsingOptions {
        allow_dtd: false,
        ..ParsingOptions::default()
    };
    let document = Document::parse_with_options(&text, options).map_err(|error| match error {
        roxmltree::Error::UnclosedRootNode => Refused::CutOff(Format::Svg),
        _ => damaged.clone(),
    })?;
    let root = document.root_element();
    if root.tag_name().name() != "svg" || !matches!(root.tag_name().namespace(), None | Some(SVG)) {
        return Err(damaged);
    }
    let namespace = root.tag_name().namespace();
    // In a copy, every reference is written in the same way.
    let used = (!is_first).then(|| used(root, work)).transpose().map_err(stopped)?;
    let mut writer = Writer {
        text: &text,
        // Some files forget to say that they are drawings. The copy says it.
        namespace,
        work,
        copy: String::with_capacity(text.len() / 2),
        most: usize::try_from(limits.bytes).unwrap_or(usize::MAX),
        ids: HashMap::new(),
        names: HashMap::new(),
        starts: HashMap::new(),
        sheets: Sheets::default(),
        used,
        results: Vec::new(),
        found: Vec::new(),
        left_out: BTreeSet::new(),
    };
    writer
        .read_sheets(root)
        .and_then(|()| writer.element(root, Around::Nothing))
        .map_err(stopped)?;
    writer.finish(root)
}

fn stopped(stop: Stop) -> Refused {
    match stop {
        Stop::TooMuch => Refused::Suspicious(vec![Finding {
            found: Found::TooMuch,
            line: None,
        }]),
        Stop::TooSlow => Refused::TooSlow,
    }
}

fn line(text: &str, place: usize) -> u32 {
    let lines = text.as_bytes()[..place].iter().filter(|byte| **byte == b'\n').count();
    u32::try_from(lines + 1).unwrap_or(u32::MAX)
}

/// What an element is inside of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Around {
    /// It's the drawing itself.
    Nothing,
    Drawing,
    Text,
    /// An effect.
    Filter,
    /// Something that is left out. It's only looked at.
    LeftOut,
}

struct Writer<'a, 'n> {
    text: &'a str,
    namespace: Option<&'a str>,
    work: &'a mut Work,
    copy: String,
    /// How long the copy may be.
    most: usize,
    /// The part with each id. The first one counts when two have the same.
    ids: HashMap<&'n str, Node<'n, 'n>>,
    /// The parts that something refers to, numbered as they are met. Their names in the copy are made of the number. So
    /// nobody has to wonder how a browser reads a name, and what people called their layers isn't in the copy.
    names: HashMap<NodeId, usize>,
    /// Where the copy has the beginning of each part that has an id, right after its name.
    starts: HashMap<NodeId, usize>,
    sheets: Sheets,
    /// What can be seen, when that is known.
    used: Option<HashSet<NodeId>>,
    /// What the steps of the effect that is being written are called in the file. In the copy it's their number.
    results: Vec<Option<&'n str>>,
    found: Vec<(Found, usize)>,
    left_out: BTreeSet<LeftOut>,
}

impl<'n> Writer<'_, 'n> {
    fn found(&mut self, found: Found, node: Node) {
        if self.found.len() < MOST_FINDINGS {
            self.found.push((found, node.range().start));
        }
    }

    /// The style sheets come first, because a rule can be for elements before it.
    fn read_sheets(&mut self, root: Node<'n, 'n>) -> Result<(), Stop> {
        for node in root.descendants() {
            self.work.spend(1)?;
            if let Some(id) = node.attribute("id") {
                self.ids.entry(id).or_insert(node);
            }
            if node.tag_name().name() != "style" || !self.is_drawing(node) {
                continue;
            }
            let text = text_of(node);
            // The danger is reported when the walk gets there.
            if css::danger(&text, self.work)?.is_some() {
                continue;
            }
            if is_for_screens(node) {
                self.sheets.read(&text, &mut self.left_out, self.work)?;
            } else {
                self.left_out.insert(LeftOut::Styles);
            }
        }
        Ok(())
    }

    fn is_drawing(&self, node: Node) -> bool {
        node.is_element() && node.tag_name().namespace() == self.namespace
    }

    fn element(&mut self, node: Node<'n, 'n>, around: Around) -> Result<(), Stop> {
        self.work.spend(1)?;
        let name = node.tag_name().name();
        if !self.look_for_dangers(node)? {
            return Ok(());
        }
        let known = self.is_drawing(node);
        let motion = lists::MOTION.contains(&name);
        // A link is a group whose parts lead somewhere. The parts are kept.
        let written = match (name, around) {
            _ if !known || around == Around::LeftOut => None,
            ("a", Around::Text) => Some("tspan"),
            ("a", _) => Some("g"),
            // The rules that count are written into the elements.
            ("style", _) => return Ok(()),
            _ => lists::ELEMENTS.contains(&name).then_some(name),
        };
        if self.used.as_ref().is_some_and(|used| !used.contains(&node.id())) {
            // Nobody can see it.
            return self.look_inside(node);
        }
        let Some(written) = written else {
            if around != Around::LeftOut && known && !lists::NOTES.contains(&name) {
                self.left_out
                    .insert(if motion { LeftOut::Motion } else { LeftOut::Parts });
            }
            return self.look_inside(node);
        };
        if name == "a" {
            self.left_out.insert(LeftOut::Links);
        }
        // One that leads nowhere shows nothing.
        let shown = if matches!(name, "a" | "image") {
            None
        } else {
            self.shown(node, name)
        };
        if name == "use" && shown.is_none() {
            return self.look_inside(node);
        }
        if name == "image" && !self.is_picture(node) {
            return self.look_inside(node);
        }

        let _ = write!(self.copy, "<{written}");
        if node.attribute("id").is_some() {
            self.starts.insert(node.id(), self.copy.len());
        }
        if around == Around::Nothing {
            self.size(node);
        }
        self.attributes(node, written, shown, around)?;
        if name == "image" {
            self.attribute("href", PICTURE);
        }
        self.copy.push('>');
        let empty = self.copy.len();
        let shows_text = lists::WITH_TEXT.contains(&written);
        let inside = if written == "filter" {
            self.results.clear();
            Around::Filter
        } else if around == Around::Filter {
            Around::Filter
        } else if shows_text {
            Around::Text
        } else {
            Around::Drawing
        };
        for child in node.children() {
            if child.is_element() {
                self.element(child, inside)?;
            } else if shows_text && let Some(text) = child.text().filter(|_| child.is_text()) {
                self.work.spend(1)?;
                escape(&mut self.copy, text, self.most);
            }
        }
        if attribute::STEPS.contains(&written) {
            self.results.push(node.attribute("result"));
        }
        if self.copy.len() == empty {
            self.copy.insert(empty - 1, '/');
        } else {
            let _ = write!(self.copy, "</{written}>");
        }
        at_most(self.copy.len(), self.most)
    }

    fn look_inside(&mut self, node: Node<'n, 'n>) -> Result<(), Stop> {
        for child in node.children().filter(Node::is_element) {
            self.element(child, Around::LeftOut)?;
        }
        Ok(())
    }

    /// Whether to go on with what is inside. One finding is enough for a script or a web page.
    fn look_for_dangers(&mut self, node: Node) -> Result<bool, Stop> {
        let name = node.tag_name().name().to_ascii_lowercase();
        let namespace = node.tag_name().namespace();
        // Elements of drawing programs mean nothing to a browser.
        if !matches!(namespace, None | Some(SVG | XHTML)) {
            return Ok(true);
        }
        let whole = if lists::SCRIPTS.contains(&name.as_str()) {
            Some(Found::Script)
        } else if namespace == Some(XHTML) || lists::WEB_PAGES.contains(&name.as_str()) {
            Some(Found::WebPage)
        } else {
            None
        };
        if let Some(found) = whole {
            self.found(found, node);
            return Ok(false);
        }
        let mut found = BTreeSet::new();
        for attribute in node.attributes() {
            self.work.spend(1)?;
            let (attribute, value) = ((attribute.namespace(), attribute.name()), attribute.value());
            let (None | Some(XLINK), attribute) = attribute else {
                continue;
            };
            let danger = match attribute {
                _ if attribute.len() > 2 && attribute.as_bytes()[..2].eq_ignore_ascii_case(b"on") => {
                    Some(Found::EventHandler)
                }
                "href" => link_danger(&name, value),
                // An animation can put a script in a link after the check.
                "attributeName" if lists::MOTION.contains(&node.tag_name().name()) => {
                    let target = value.trim().rsplit(':').next().unwrap_or_default().to_ascii_lowercase();
                    (target == "href" || target.starts_with("on")).then_some(Found::Script)
                }
                _ => css::danger_in_attribute(attribute, value, self.work)?,
            };
            found.extend(danger);
        }
        if name == "style" {
            found.extend(css::danger(&text_of(node), self.work)?);
        }
        for danger in found {
            self.found(danger, node);
        }
        Ok(true)
    }

    /// Whether an `image` element has a picture inside it. Without one there is nothing to show.
    fn is_picture(&mut self, node: Node) -> bool {
        let Link::Data(data) = Link::new(href(node).unwrap_or_default()) else {
            self.left_out.insert(LeftOut::Parts);
            return false;
        };
        let kind = data.split_once(',').map_or("", |(kind, _)| kind);
        let kind = kind.replace(['\t', '\n', '\r'], "").trim().to_ascii_lowercase();
        let is_one = kind.starts_with("image/") && kind.ends_with(";base64") && !kind.contains("svg");
        if !is_one {
            self.found(Found::EmbeddedFile, node);
        }
        is_one
    }

    /// The name in the copy of the part with this id, when it's one that `by` can lead to.
    fn named(&mut self, id: &str, by: &str) -> Option<usize> {
        let node = self.ids.get(id)?;
        let may_be = lists::leads_to(by).contains(&node.tag_name().name());
        if !may_be || !self.is_drawing(*node) {
            return None;
        }
        let next = self.names.len();
        Some(*self.names.entry(node.id()).or_insert(next))
    }

    /// The part that this one shows again, or takes its colors from.
    fn shown(&mut self, node: Node, name: &str) -> Option<usize> {
        let Link::Inside(id) = Link::new(href(node)?) else {
            return None;
        };
        self.named(&id, name)
    }

    fn attributes(
        &mut self,
        node: Node<'n, 'n>,
        written: &str,
        shown: Option<usize>,
        around: Around,
    ) -> Result<(), Stop> {
        let root = around == Around::Nothing;
        let sets = self.sheets.of(node, &mut self.left_out, self.work)?;
        // In a style, a size counts more than the attribute with the same name.
        let has_size = matches!(written, "circle" | "ellipse" | "image" | "rect" | "svg");
        let is_size = |name: &str| {
            !root
                && (has_size || name == "transform")
                && !value::is_attribute(name)
                && attribute::is_known(written, name)
        };
        let is_said = |name: &str| {
            sets.iter()
                .any(|set| set.name == name && set.value.is_some() && is_size(name))
        };
        for its in node.attributes() {
            self.work.spend(1)?;
            let (name, text) = (its.name(), its.value());
            match its.namespace() {
                Some(XML) if name == "space" && matches!(text, "preserve" | "default") => {
                    self.attribute("xml:space", text);
                }
                None if root && matches!(name, "width" | "height" | "viewBox" | "x" | "y") => {}
                None if attribute::is_known(written, name) && !is_said(name) => {
                    if is_huge(written, name, text) {
                        self.found(Found::HugeEffect, node);
                    }
                    if let Some(value) = attribute::written(written, name, text) {
                        if !value.is_empty() {
                            self.attribute(name, &value);
                        }
                    } else if !text.trim().is_empty() {
                        self.left_out.insert(LeftOut::Parts);
                    }
                }
                _ => {}
            }
        }
        for set in &sets {
            if let Some(value) = &set.value
                && is_size(set.name)
                && let [Piece::Text(value)] = &value[..]
                && !value.is_empty()
            {
                self.attribute(set.name, value);
            }
        }
        if let Some(shown) = shown {
            self.attribute("href", &format!("#a{shown}"));
        }
        if around == Around::Filter {
            self.inputs(node, written);
        }
        let mut style = String::new();
        for set in &sets {
            if lists::is_never_cut(written) && matches!(set.name, "clip-path" | "filter" | "mask") {
                continue;
            }
            let Some(value) = self.looks(set) else { continue };
            if value::is_attribute(set.name) {
                self.attribute(set.name, &value);
            } else if !attribute::is_known("rect", set.name)
                && !attribute::is_known("circle", set.name)
                && (root || set.name != "background-color")
            {
                let separator = if style.is_empty() { "" } else { ";" };
                let _ = write!(style, "{separator}{}:{value}", set.name);
            }
        }
        if !style.is_empty() {
            self.attribute("style", &style);
        }
        Ok(())
    }

    /// The value as it is in the copy. A reference that leads nowhere is none.
    fn looks(&mut self, set: &Set) -> Option<String> {
        let mut text = String::new();
        for piece in set.value.as_ref()? {
            match piece {
                Piece::Text(piece) => text.push_str(piece),
                Piece::Part(id) => {
                    if let Some(name) = self.named(id, set.name) {
                        let _ = write!(text, "url(#a{name})");
                        if set.name == "filter" {
                            continue;
                        }
                        // What follows is for when it leads nowhere.
                        break;
                    }
                }
            }
        }
        // Without a value, some would take that of the part around them.
        let handed = matches!(set.name, "fill" | "stroke") || set.name.starts_with("marker");
        if text.is_empty() && handed {
            text.push_str("none");
        }
        (!text.is_empty()).then_some(text)
    }

    /// Which pictures a step of an effect works on. A name that no step before it has means the last one, as it does in a
    /// browser, and nothing is written for that.
    fn inputs(&mut self, node: Node, written: &str) {
        let names: &[&str] = match written {
            "feBlend" | "feComposite" | "feDisplacementMap" => &["in", "in2"],
            "feFlood" | "feTurbulence" | "feMerge" => &[],
            "feMergeNode" => &["in"],
            name if attribute::STEPS.contains(&name) => &["in"],
            _ => return,
        };
        for name in names {
            let Some(input) = node.attribute(*name) else { continue };
            if matches!(input, "SourceGraphic" | "SourceAlpha") {
                self.attribute(name, input);
            } else if let Some(at) = self.results.iter().rposition(|result| *result == Some(input)) {
                self.attribute(name, &format!("r{at}"));
            }
        }
        if attribute::STEPS.contains(&written) {
            self.attribute("result", &format!("r{}", self.results.len()));
        }
    }

    fn attribute(&mut self, name: &str, value: &str) {
        let _ = write!(self.copy, " {name}=\"");
        escape(&mut self.copy, value, self.most);
        self.copy.push('"');
    }

    /// The drawing's own size, always in the same way: without all three, browsers cut the drawing instead of fitting
    /// it into its place.
    fn size(&mut self, root: Node) {
        let (width, height, seen) = size(root);
        let _ = write!(
            self.copy,
            " xmlns=\"{SVG}\" width=\"{}\" height=\"{}\" viewBox=\"{}\"",
            number::written(width),
            number::written(height),
            number::written_list(&seen)
        );
    }

    fn finish(mut self, root: Node) -> Result<Written, Refused> {
        if !self.found.is_empty() {
            self.found.sort_by_key(|(_, place)| *place);
            let finding = |(found, place): &(Found, usize)| Finding {
                found: *found,
                line: Some(line(self.text, *place)),
            };
            return Err(Refused::Suspicious(self.found.iter().map(finding).collect()));
        }
        // The names that something refers to. The others are those of layers, which are notes too.
        let mut names: Vec<(usize, usize)> = self
            .names
            .iter()
            .filter_map(|(id, name)| Some((*self.starts.get(id)?, *name)))
            .collect();
        names.sort_unstable();
        let mut copy = String::with_capacity(self.copy.len() + names.len() * 12);
        let mut from = 0;
        for (place, name) in names {
            copy.push_str(&self.copy[from..place]);
            let _ = write!(copy, " id=\"a{name}\"");
            from = place;
        }
        copy.push_str(&self.copy[from..]);
        let (width, height, _) = size(root);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // It's between 1 and `LARGEST_SIZE`.
        let whole = |length: f64| length.round().clamp(1.0, LARGEST_SIZE) as u32;
        Ok(Written {
            copy,
            size: (whole(width), whole(height)),
            left_out: self.left_out,
        })
    }
}

/// The parts of a copy that can be seen, with what is around them. Gradients, for example, are only seen where something
/// refers to them. Browsers prepare the others all the same, which takes time.
fn used<'n>(root: Node<'n, 'n>, work: &mut Work) -> Result<HashSet<NodeId>, Stop> {
    let ids: HashMap<&str, Node> = root
        .descendants()
        .filter_map(|node| Some((node.attribute("id")?, node)))
        .collect();
    let (mut seen, mut around) = (HashSet::new(), HashSet::new());
    let mut next = vec![root];
    while let Some(node) = next.pop() {
        work.spend(1)?;
        if !seen.insert(node.id()) {
            continue;
        }
        if node.tag_name().name() != "defs" {
            let is_hidden = |child: &Node| lists::REFERRED_TO.contains(&child.tag_name().name());
            next.extend(node.children().filter(|child| child.is_element() && !is_hidden(child)));
        }
        for id in node
            .attributes()
            .flat_map(|attribute| references(attribute.name(), attribute.value()))
        {
            let Some(part) = ids.get(id) else { continue };
            next.push(*part);
            // What is around it says how it looks.
            for outer in part.ancestors().skip(1) {
                work.spend(1)?;
                if !around.insert(outer.id()) {
                    break;
                }
            }
        }
    }
    seen.extend(around);
    Ok(seen)
}

/// The ids that an attribute of a copy refers to.
fn references<'a>(name: &str, value: &'a str) -> impl Iterator<Item = &'a str> + use<'a> {
    let shown = value.strip_prefix('#').filter(|_| name == "href");
    let value = if lists::REFERENCES.contains(&name) { value } else { "" };
    let parts = value.split("url(#").skip(1).filter_map(|rest| rest.split_once(')'));
    shown.into_iter().chain(parts.map(|(id, _)| id))
}

/// The address in an element. The newer way to write it counts when both are there.
fn href<'a>(node: Node<'a, '_>) -> Option<&'a str> {
    node.attribute("href").or_else(|| node.attribute((XLINK, "href")))
}

fn link_danger(element: &str, address: &str) -> Option<Found> {
    match (element, Link::new(address)) {
        // Nothing is fetched until somebody follows it, and in a picture nobody can.
        ("a", Link::Outside) => None,
        ("a", Link::Data(_)) => Some(Found::CodeLink),
        // It's looked at when it's made anew.
        ("image", Link::Data(_)) => None,
        (_, Link::Data(_)) => Some(Found::EmbeddedFile),
        (_, link) => link.danger(),
    }
}

fn text_of<'a>(node: Node<'a, '_>) -> Cow<'a, str> {
    let mut texts = node
        .children()
        .filter_map(|child| child.text().filter(|_| child.is_text()));
    let first = texts.next().unwrap_or_default();
    let mut whole = Cow::Borrowed(first);
    texts.for_each(|text| whole.to_mut().push_str(text));
    whole
}

fn is_for_screens(style: Node) -> bool {
    let is = |attribute, values: &[&str]| {
        style
            .attribute(attribute)
            .is_none_or(|value| values.contains(&value.trim().to_ascii_lowercase().as_str()))
    };
    is("type", &["", "text/css"]) && is("media", &["", "all", "screen"])
}

/// Whether an effect has a number that no program writes. Some of them make the work grow without end.
fn is_huge(element: &str, attribute: &str, value: &str) -> bool {
    let mut numbers = value
        .split(|char: char| char.is_ascii_whitespace() || char == ',')
        .filter_map(|number| number.trim_end_matches('%').parse::<f64>().ok());
    if element == "pattern" && matches!(attribute, "width" | "height") {
        return numbers.any(|number| number != 0.0 && number.abs() < lists::SMALLEST_PATTERN);
    }
    let largest = lists::LARGEST
        .iter()
        .find(|(name, its, _)| *name == element && *its == attribute);
    largest.is_some_and(|(_, _, largest)| numbers.any(|number| number.abs() > *largest))
}

/// The width, the height, and the part of the drawing that is seen.
fn size(root: Node) -> (f64, f64, [f64; 4]) {
    let length = |name| root.attribute(name).and_then(side);
    let seen = root.attribute("viewBox").and_then(attribute::view_box);
    let shape = seen.map_or(USUAL_SIZE, |seen| (seen[2], seen[3]));
    let (width, height) = match (length("width"), length("height")) {
        (Some(width), Some(height)) => (width, height),
        (Some(width), None) if seen.is_some() => (width, width * shape.1 / shape.0),
        (None, Some(height)) if seen.is_some() => (height * shape.0 / shape.1, height),
        (width, height) => (width.unwrap_or(shape.0), height.unwrap_or(shape.1)),
    };
    let limit = |length: f64| length.clamp(0.01, LARGEST_SIZE);
    let (width, height) = (limit(width), limit(height));
    (width, height, seen.unwrap_or([0.0, 0.0, width, height]))
}

/// A side of the whole drawing. A part of the page's size says nothing about a picture, but how large letters usually
/// are is known.
fn side(text: &str) -> Option<f64> {
    let length = value::length_of(text.trim())?;
    let side = match length.strip_suffix("em") {
        Some(letters) => number::read(letters)? * USUAL_LETTER,
        None => number::read(&length)?,
    };
    (side > 0.0).then_some(side)
}

/// What is written past `most` is refused in a moment, so it isn't worth its memory.
fn escape(copy: &mut String, text: &str, most: usize) {
    for char in text.chars() {
        if copy.len() > most {
            return;
        }
        let written: Cow<str> = match char {
            '&' => "&amp;".into(),
            '<' => "&lt;".into(),
            '>' => "&gt;".into(),
            '"' => "&quot;".into(),
            '\n' | '\r' | '\t' => " ".into(),
            _ => {
                copy.push(char);
                continue;
            }
        };
        copy.push_str(&written);
    }
}
