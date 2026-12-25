//! A page as HTML, as plain text, and as an outline.
//!
//! The HTML is made here from the tree, so everything that came from a person or an AI tool is escaped, and
//! there is no way to put HTML of one's own on a page.

use std::fmt::Write as _;

use serde_json::{Value as Json, json};

use super::element::{HEADING, LIST, LIST_ITEM, PARAGRAPH, QUOTE};
use super::text::{MarkKind, Text};
use super::{BlockId, Element, Look, Page, Placed, picture_html};

/// The most characters of a text in an outline.
const OUTLINE_CHARS: usize = 80;

/// One element in the outline of a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineItem {
    /// The element.
    pub id: BlockId,
    /// Its type.
    pub ty: String,
    /// How many elements it's inside.
    pub depth: usize,
    /// The level, for a heading.
    pub level: Option<u64>,
    /// The start of its text. Of a picture, its description.
    pub text: String,
    /// How many characters the whole text has.
    pub length: usize,
}

impl OutlineItem {
    /// The item as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let mut json = json!({
            "id": self.id.as_str(), "type": self.ty, "depth": self.depth, "text": self.text, "length": self.length,
        });
        if let Some(level) = self.level {
            json["level"] = level.into();
        }
        json
    }
}

impl Page {
    /// The page as safe HTML, as visitors get it.
    #[must_use]
    pub fn to_html(&self, look: &Look<'_>) -> String {
        let mut writing = Writing {
            html: String::new(),
            look,
            at_once: look.first_at_once,
        };
        for element in &self.root {
            writing.render(element);
        }
        writing.html
    }

    /// The page as plain text: one line for each text, and an empty line between elements on the page itself.
    #[must_use]
    pub fn to_plain_text(&self) -> String {
        let parts: Vec<String> = self
            .root
            .iter()
            .map(|element| {
                let mut lines = Vec::new();
                plain(element, 0, &mut lines);
                lines.join("\n")
            })
            .filter(|part| !part.is_empty())
            .collect();
        parts.join("\n\n")
    }

    /// What is on the page, with the start of each text.
    #[must_use]
    pub fn outline(&self) -> Vec<OutlineItem> {
        let mut items = Vec::new();
        for element in &self.root {
            outline(element, 0, &mut items);
        }
        items
    }
}

impl Element {
    /// What it says: its text, or the description and the caption of a picture.
    pub(crate) fn words(&self) -> impl Iterator<Item = &str> {
        let picture = self.picture();
        let of_picture = picture.map(|picture| [picture.description, picture.caption]);
        self.plain().into_iter().chain(of_picture.into_iter().flatten())
    }
}

fn outline(element: &Element, depth: usize, items: &mut Vec<OutlineItem>) {
    let picture = element.picture();
    let text = element
        .plain()
        .or(picture.map(|picture| picture.description))
        .unwrap_or_default();
    items.push(OutlineItem {
        id: element.id,
        ty: element.ty.clone(),
        depth,
        level: element.props.get("level").and_then(Json::as_u64),
        text: text.chars().take(OUTLINE_CHARS).collect(),
        length: text.chars().count(),
    });
    for child in element.children() {
        outline(child, depth + 1, items);
    }
}

fn plain(element: &Element, depth: usize, lines: &mut Vec<String>) {
    if let Some(text) = element.plain() {
        let start = if element.ty == LIST_ITEM { "- " } else { "" };
        lines.push(format!("{}{start}{text}", "  ".repeat(depth)));
    }
    let depth = depth + usize::from(element.ty == LIST_ITEM);
    for child in element.children() {
        plain(child, depth, lines);
    }
}

/// A page that is being written as HTML.
struct Writing<'a> {
    html: String,
    look: &'a Look<'a>,
    /// Whether the next picture is fetched at once.
    at_once: bool,
}

impl Writing<'_> {
    /// Start a tag. It isn't closed yet, so that more can follow.
    fn open(&mut self, tag: &str, id: BlockId) {
        self.html.push('<');
        self.html.push_str(tag);
        if self.look.ids {
            // An id is only letters and digits.
            let _ = write!(self.html, " data-block=\"{id}\"");
        }
    }

    fn render(&mut self, element: &Element) {
        if let Some(placed) = element.picture() {
            self.picture(element.id, &placed);
            return;
        }
        let tag = if element.is_known() {
            match element.ty.as_str() {
                HEADING => match element.props.get("level").and_then(Json::as_u64) {
                    Some(1) => "h1",
                    Some(2) => "h2",
                    Some(3) => "h3",
                    Some(4) => "h4",
                    Some(5) => "h5",
                    _ => "h6",
                },
                PARAGRAPH => "p",
                LIST if element.props.get("ordered") == Some(&Json::Bool(true)) => "ol",
                LIST => "ul",
                LIST_ITEM => "li",
                QUOTE => "blockquote",
                _ => "",
            }
        } else {
            ""
        };
        if !tag.is_empty() {
            self.open(tag, element.id);
            self.html.push('>');
        }
        if let Some(text) = element.text() {
            write_text(&text, &mut self.html);
        }
        // Of an element this version doesn't know, visitors see what is inside.
        for child in element.children() {
            self.render(child);
        }
        if !tag.is_empty() {
            let _ = write!(self.html, "</{tag}>");
        }
    }

    fn picture(&mut self, id: BlockId, placed: &Placed<'_>) {
        let inside = picture_html(placed, self.look, id.as_str(), self.at_once);
        let is_there = self.look.pictures.file(placed.id).is_some();
        // What is gone for good leaves nothing, except where someone looks for what changed.
        if inside.is_empty() && !self.look.ids {
            return;
        }
        self.at_once &= !is_there;
        self.open("figure", id);
        self.html
            .push_str(if placed.wide { " class=\"is-wide\">" } else { ">" });
        self.html.push_str(&inside);
        if is_there && !placed.caption.is_empty() {
            self.html.push_str("<figcaption>");
            escape_all(placed.caption, &mut self.html);
            self.html.push_str("</figcaption>");
        }
        self.html.push_str("</figure>");
    }
}

/// The text with its marks as tags. Marks can overlap each other and tags can't, so every tag closes where
/// any mark starts or ends.
fn write_text(text: &Text, html: &mut String) {
    let mut edges: Vec<usize> = text.marks().iter().flat_map(|mark| [mark.from, mark.to]).collect();
    edges.sort_unstable();
    edges.dedup();
    let mut edges = edges.into_iter().peekable();
    let mut close = String::new();
    for (position, character) in text.as_str().chars().enumerate() {
        if edges.next_if_eq(&position).is_some() {
            html.push_str(&close);
            close.clear();
            let mut here: Vec<_> = text
                .marks()
                .iter()
                .filter(|mark| (mark.from..mark.to).contains(&position))
                .collect();
            here.sort_by(|one, other| one.kind.cmp(&other.kind));
            for mark in here {
                let end = match &mark.kind {
                    MarkKind::Link(href) => {
                        html.push_str("<a href=\"");
                        href.chars().for_each(|character| escape(character, html));
                        html.push_str("\">");
                        "</a>"
                    }
                    MarkKind::Bold => {
                        html.push_str("<strong>");
                        "</strong>"
                    }
                    MarkKind::Italic => {
                        html.push_str("<em>");
                        "</em>"
                    }
                };
                close.insert_str(0, end);
            }
        }
        if character == '\n' {
            html.push_str("<br>");
        } else {
            escape(character, html);
        }
    }
    html.push_str(&close);
}

pub(super) fn escape_all(text: &str, html: &mut String) {
    text.chars().for_each(|character| escape(character, html));
}

fn escape(character: char, html: &mut String) {
    match character {
        '&' => html.push_str("&amp;"),
        '<' => html.push_str("&lt;"),
        '>' => html.push_str("&gt;"),
        '"' => html.push_str("&quot;"),
        '\'' => html.push_str("&#39;"),
        other => html.push(other),
    }
}
