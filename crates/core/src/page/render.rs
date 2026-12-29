//! A page as HTML, as plain text, and as an outline.
//!
//! The HTML is made here from the tree, so everything that came from a person or an AI tool is escaped, and
//! there is no way to put HTML of one's own on a page.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde_json::{Value as Json, json};

use super::element::template::{Node, Piece, Put, Tag, Test, When};
use super::element::{Definition, Kind, LIST_ITEM, Setting, Video, closest};
use super::style::{self, Sheet};
use super::text::{Mark, MarkKind, Text};
use super::{BlockId, Element, Look, Page, picture_html};
use crate::icons::{self, Icon};

/// The most characters of a text in an outline.
const OUTLINE_CHARS: usize = 80;

/// What visitors get of a page.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Rendered {
    /// Its HTML.
    pub html: String,
    /// The CSS of the elements that are on it, and of their styles. It goes on top of the site's own.
    pub css: String,
    /// The websites that a visitor's browser may ask for something, when the visitor wants it, such as the one of a
    /// video.
    pub outside: Vec<String>,
}

/// One element in the outline of a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineItem {
    /// The element.
    pub id: BlockId,
    /// Its type.
    pub ty: String,
    /// What people call it, when they have given it a name of its own.
    pub called: Option<String>,
    /// How many elements it's inside.
    pub depth: usize,
    /// The level, for a heading.
    pub level: Option<u64>,
    /// The start of its text. Of a picture, its description.
    pub text: String,
    /// How many characters the whole text has.
    pub length: usize,
    /// Whether the site hasn't got this element, such as when its plugin is turned off. What it says is kept, and
    /// visitors see only what is inside it.
    pub is_missing: bool,
}

impl OutlineItem {
    /// The item as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let mut json = json!({
            "id": self.id.as_str(), "type": self.ty, "depth": self.depth, "text": self.text, "length": self.length,
        });
        if let Some(called) = &self.called {
            json["called"] = called.as_str().into();
        }
        if let Some(level) = self.level {
            json["level"] = level.into();
        }
        if self.is_missing {
            json["missing"] = true.into();
        }
        json
    }
}

impl Element {
    /// This element by itself, as it is on a page. Its CSS is that of the page.
    pub(super) fn to_html(&self, look: &Look<'_>) -> String {
        let mut writing = Writing::new(look);
        writing.render(self);
        writing.html
    }
}

impl Page {
    /// The page as safe HTML, as visitors get it.
    #[must_use]
    pub fn to_html(&self, look: &Look<'_>) -> String {
        self.render(look).html
    }

    /// The page as safe HTML with the CSS that belongs to it. The two come from one page and one set of elements, so
    /// they always fit each other: whoever shows one shows the other with it.
    #[must_use]
    pub fn render(&self, look: &Look<'_>) -> Rendered {
        let mut writing = Writing::new(look);
        for element in &self.root {
            writing.render(element);
        }
        Rendered {
            html: writing.html,
            css: writing.sheet.finish(),
            outside: writing.outside.into_iter().map(str::to_owned).collect(),
        }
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
    /// What it says: its text, the description and the caption of a picture, the title of a video.
    pub(crate) fn words(&self) -> impl Iterator<Item = &str> {
        let is_decorative = self.props.get("decorative") == Some(&Json::Bool(true));
        let settings = self
            .definition()
            .into_iter()
            .flat_map(|definition| &definition.settings);
        let is_said = move |setting: &&Setting| {
            matches!(setting.kind, Kind::Text { .. })
                && setting.name != "text"
                && !(is_decorative && setting.name == "description")
        };
        let others = settings.filter(is_said);
        let others = others.filter_map(|setting| self.props.get(&setting.name)?.as_str());
        self.plain().into_iter().chain(others)
    }
}

fn outline(element: &Element, depth: usize, items: &mut Vec<OutlineItem>) {
    let picture = element.picture();
    let text = element
        .plain()
        .or(picture.map(|picture| picture.description))
        .or_else(|| element.words().next())
        .unwrap_or_default();
    items.push(OutlineItem {
        id: element.id,
        ty: element.ty.clone(),
        called: element.called().map(str::to_owned),
        depth,
        level: element.props.get("level").and_then(Json::as_u64),
        text: text.chars().take(OUTLINE_CHARS).collect(),
        length: text.chars().count(),
        is_missing: !element.is_known(),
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

/// A page that is being written as HTML, and its CSS with it.
struct Writing<'a> {
    html: String,
    sheet: Sheet<'a>,
    outside: BTreeSet<&'a str>,
    look: &'a Look<'a>,
    /// Which of the languages of the elements is closest to the page's.
    language: usize,
    /// Whether the next picture is fetched at once.
    at_once: bool,
}

/// An element with what its template needs to know about it.
#[derive(Clone, Copy)]
struct Subject<'a> {
    element: &'a Element,
    definition: &'a Definition,
}

impl<'a> Subject<'a> {
    fn value(self, name: &str) -> &'a Json {
        self.element.props.get(name).unwrap_or(&Json::Null)
    }

    fn words(self, name: &str) -> &'a str {
        self.value(name).as_str().unwrap_or_default().trim()
    }

    fn video(self, name: &str) -> Option<Video<'a>> {
        Video::read(self.words(name))
    }
}

impl<'a> Writing<'a> {
    fn new(look: &'a Look<'a>) -> Self {
        Self {
            html: String::new(),
            sheet: Sheet::default(),
            outside: BTreeSet::new(),
            look,
            language: closest(look.language),
            at_once: look.first_at_once,
        }
    }

    fn render(&mut self, element: &'a Element) {
        match element.definition() {
            Some(definition) => {
                self.outside.extend(definition.outside.iter().map(String::as_str));
                self.nodes(&definition.template.0, Subject { element, definition });
            }
            // Of an element that the site doesn't have, visitors see what is inside.
            None => self.inside(element),
        }
    }

    fn inside(&mut self, element: &'a Element) {
        for child in element.children() {
            self.render(child);
        }
    }

    fn nodes(&mut self, nodes: &'a [Node], subject: Subject<'a>) {
        for node in nodes {
            match node {
                Node::Text(text) => self.html.push_str(text),
                Node::Put(put) => self.put(put, subject),
                Node::If(when, one, other) => {
                    let which = if self.holds(when, subject) { one } else { other };
                    self.nodes(which, subject);
                }
                Node::Tag(tag) => self.tag(tag, subject),
            }
        }
    }

    fn tag(&mut self, tag: &'a Tag, subject: Subject<'a>) {
        let start = self.html.len() + 1;
        self.html.push('<');
        self.html.push_str(&tag.name);
        if let Some(number) = &tag.number {
            let _ = write!(self.html, "{}", subject.value(number).as_u64().unwrap_or(1));
        }
        let name = self.html[start..].to_owned();
        let mut classes = String::new();
        if tag.is_root {
            if self.look.ids {
                // An id is only letters and digits.
                let _ = write!(self.html, " data-block=\"{}\"", subject.element.id);
            }
            self.sheet.element(subject.definition, &mut classes);
        }
        let own = tag.attributes.iter().find(|(name, _)| name == "class");
        if let Some((_, own)) = own {
            let own = self.attribute(own, subject);
            if !own.is_empty() && !classes.is_empty() {
                classes.push(' ');
            }
            classes.push_str(&own);
        }
        if tag.is_root {
            let style = &subject.element.style;
            let named = self.look.styles.look_of(style.get(style::NAMED), &subject.element.ty);
            self.sheet.style(subject.definition, style, named, &mut classes);
        }
        if !classes.is_empty() {
            // The class of the element, the ones in its template and the hashes of its style: nobody writes them freely.
            let _ = write!(self.html, " class=\"{classes}\"");
        }
        for (name, value) in tag.attributes.iter().filter(|(name, _)| name != "class") {
            let text = self.attribute(value, subject);
            // One that turned out to say nothing isn't there. One that never says anything is.
            if value.is_empty() || !text.is_empty() {
                let _ = write!(self.html, " {name}=\"{text}\"");
            }
        }
        self.html.push('>');
        if tag.name != "hr" {
            self.nodes(&tag.inside, subject);
            let _ = write!(self.html, "</{name}>");
        }
    }

    /// The value of an attribute, escaped.
    fn attribute(&self, pieces: &[Piece], subject: Subject<'_>) -> String {
        let mut text = String::new();
        for piece in pieces {
            match piece {
                Piece::Text(own) => text.push_str(own),
                Piece::Put(Put::Setting(name)) => escape_all(subject.words(name), &mut text),
                Piece::Put(Put::Words(name)) => escape_all(self.own_words(name, subject), &mut text),
                Piece::Put(Put::Cover(name)) => {
                    let cover = subject.video(name).map(Video::cover);
                    escape_all(&cover.unwrap_or_default(), &mut text);
                }
                Piece::Put(Put::Site(name)) => text.push_str(subject.video(name).map_or("", Video::site)),
                // Reading the template refuses these here.
                Piece::Put(Put::Inside | Put::Symbol(_)) => {}
                Piece::If(when, one, other) => {
                    let which = if self.holds(when, subject) { one } else { other };
                    text.push_str(&self.attribute(which, subject));
                }
            }
        }
        text
    }

    fn own_words<'b>(&self, name: &str, subject: Subject<'b>) -> &'b str {
        subject.definition.text_in(self.language, name).unwrap_or_default()
    }

    fn put(&mut self, put: &'a Put, subject: Subject<'a>) {
        match put {
            Put::Inside => self.inside(subject.element),
            Put::Words(name) => escape_all(self.own_words(name, subject), &mut self.html),
            Put::Symbol(name) => self.symbol(name),
            Put::Site(name) => self.html.push_str(subject.video(name).map_or("", Video::site)),
            Put::Cover(_) => {}
            Put::Setting(name) => match subject.definition.setting(name).map(|setting| &setting.kind) {
                Some(Kind::RichText) => {
                    if let Some(text) = subject.element.text() {
                        write_text(&text, &mut self.html);
                    }
                }
                Some(Kind::Image) => {
                    if let Some(placed) = subject.element.picture() {
                        let id = subject.element.id;
                        self.html
                            .push_str(&picture_html(&placed, self.look, id.as_str(), self.at_once));
                        self.at_once &= self.look.pictures.file(placed.id).is_none();
                    }
                }
                Some(Kind::Icon) => {
                    // Of one that is gone there's nothing. The template says what to show then.
                    if let Some(icon) = self.icon(name, subject) {
                        // Each place has names of its own inside the drawing.
                        self.html
                            .push_str(&icon.html(&format!("i-{}", subject.element.id), "icon"));
                    }
                }
                _ => escape_all(subject.words(name), &mut self.html),
            },
        }
    }

    fn symbol(&mut self, name: &str) {
        if let Some(icon) = icons::find(name) {
            icon.write(&mut self.html, "icon");
        }
    }

    /// The icon in a setting, if it can be drawn.
    fn icon(&self, name: &str, subject: Subject<'_>) -> Option<Icon<'a>> {
        self.look.icons.find(subject.words(name))
    }

    fn holds(&self, when: &When, subject: Subject<'_>) -> bool {
        let is_so = match &when.what {
            Test::Is(name, choice) => subject.words(name) == choice,
            Test::Drawn(name) => self.icon(name, subject).is_some(),
            Test::File => {
                let placed = subject.element.picture();
                placed.is_some_and(|placed| self.look.pictures.file(placed.id).is_some())
            }
            Test::Says(name) => match subject.definition.setting(name).map(|setting| &setting.kind) {
                // What is gone for good leaves nothing, except where someone looks for what changed.
                Some(Kind::Image) => {
                    let placed = subject.element.picture();
                    self.look.ids || placed.is_some_and(|placed| self.look.pictures.get(placed.id).is_some())
                }
                Some(Kind::TrueFalse) => subject.value(name) == &Json::Bool(true),
                Some(Kind::Number { .. }) => subject.value(name).is_number(),
                _ => !subject.words(name).is_empty(),
            },
        };
        is_so != when.not
    }
}

/// The text with its marks as tags. Marks can overlap each other and tags can't, so a tag closes where one around it
/// does. A link is around the others, so that it's one link however it looks: that's how it's read aloud.
fn write_text(text: &Text, html: &mut String) {
    const CLOSE: [&str; 3] = ["</a>", "</strong>", "</em>"];
    let mut edges: Vec<usize> = text.marks().iter().flat_map(|mark| [mark.from, mark.to]).collect();
    edges.sort_unstable();
    edges.dedup();
    let mut edges = edges.into_iter().peekable();
    // They come in the order that they begin, and two of a kind are never at the same place.
    let mut coming = text.marks().iter().peekable();
    let mut open: [Option<&Mark>; 3] = [None; 3];
    let mut turn = |position: usize, html: &mut String| {
        let mut wanted = open.map(|mark| mark.filter(|mark| mark.to > position));
        while let Some(mark) = coming.next_if(|mark| mark.from == position) {
            wanted[match mark.kind {
                MarkKind::Link(_) => 0,
                MarkKind::Bold => 1,
                MarkKind::Italic => 2,
            }] = Some(mark);
        }
        let first = (0..3).find(|index| open[*index] != wanted[*index]).unwrap_or(3);
        for index in (first..3).rev().filter(|index| open[*index].is_some()) {
            html.push_str(CLOSE[index]);
        }
        for mark in wanted[first..].iter().flatten() {
            match &mark.kind {
                MarkKind::Link(href) => {
                    html.push_str("<a href=\"");
                    escape_all(href, html);
                    html.push_str("\">");
                }
                MarkKind::Bold => html.push_str("<strong>"),
                MarkKind::Italic => html.push_str("<em>"),
            }
        }
        open = wanted;
    };
    let mut length = 0;
    for (position, character) in text.as_str().chars().enumerate() {
        if edges.next_if_eq(&position).is_some() {
            turn(position, html);
        }
        if character == '\n' {
            html.push_str("<br>");
        } else {
            escape(character, html);
        }
        length = position + 1;
    }
    turn(length, html);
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
