//! Text to a page, or to what is wrong in which line.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value as Json};

use super::Lines;
use super::write::{is_in_name, tag};
use super::{Begins, MAX_TEXT, Places};
use crate::css::{self, Mistake};
use crate::page::element::{CSS, DEFAULT_SLOT, Definition, Elements, Kind};
use crate::page::motion::{self, MOTION};
use crate::page::style::{self, Property, Takes};
use crate::page::text::{Mark, MarkKind, Text};
use crate::page::value::FROM;
use crate::page::{BlockId, MAX_DEPTH, MAX_ELEMENTS, Page, Reading, too_deep};
use crate::ports::Rng;
use crate::{Error, Result};

/// The widths of a style, with the attribute for each.
pub(super) const NARROWER: [(&str, &str); 3] =
    [("base", "style"), ("tablet", "style.tablet"), ("phone", "style.phone")];
/// Those, and what is said about how something moves, which is for all of them.
pub(super) fn parts() -> impl Iterator<Item = (&'static str, &'static str)> {
    NARROWER.into_iter().chain([(MOTION, MOTION)])
}

/// What can be said in one of them about an element of this kind. `None` when nobody knows it.
pub(super) fn takes(part: &str, definition: Option<&Definition>) -> Option<Vec<&'static Property>> {
    let definition = definition?;
    Some(match part {
        MOTION => motion::taken_by(definition),
        _ => definition.properties.clone(),
    })
}
/// The attributes that aren't settings.
pub(super) const RESERVED: &[&str] = &["called", "class", "css", "id", "motion", "named", "style", "version"];

/// An element in the text.
#[derive(Debug)]
pub(super) struct Node {
    /// Where it begins and ends, in bytes.
    at: usize,
    end: usize,
    ty: String,
    id: Option<BlockId>,
    version: Option<u32>,
    props: Map<String, Json>,
    style: Map<String, Json>,
    /// Where its CSS begins, in bytes.
    css: Option<usize>,
    slots: BTreeMap<String, Vec<Node>>,
}

/// Something that is wrong, and where.
struct Wrong {
    at: usize,
    says: String,
}

type Read<T> = std::result::Result<T, Wrong>;

fn wrong<T>(at: usize, says: impl Into<String>) -> Read<T> {
    Err(Wrong { at, says: says.into() })
}

fn says(error: Error) -> String {
    match error {
        Error::Invalid(message) => message,
        other => other.to_string(),
    }
}

/// The text, with the number of its lines at hand.
pub(super) struct Source<'a> {
    text: &'a str,
    lines: Vec<usize>,
}

impl<'a> Source<'a> {
    pub fn new(text: &'a str) -> Result<Self> {
        if text.len() > MAX_TEXT {
            return Err(Error::Invalid(format!(
                "a page takes at most {MAX_TEXT} bytes as text, and this one takes {}. Divide it into several pages",
                text.len()
            )));
        }
        let lines = text.match_indices('\n').map(|(at, _)| at).collect();
        Ok(Self { text, lines })
    }

    fn error(&self, at: usize, says: &str) -> Error {
        let line = self.lines.partition_point(|line| *line < at) + 1;
        Error::Invalid(format!("line {line}: {says}"))
    }

    /// The same error, with the line of the element it's about in place of an id that nobody may have seen.
    pub fn about(&self, places: &Places, id: BlockId, error: &Error) -> Error {
        let message = match error {
            Error::Invalid(message) => message.clone(),
            other => other.to_string(),
        };
        let prefix = format!("the element {id}: ");
        let message = message.strip_prefix(&prefix).unwrap_or(&message);
        let place = places.get(&id).copied().unwrap_or_default();
        if let Some((css, mistake)) = place.css.zip(Mistake::read(message)) {
            return self.in_css(css, &mistake);
        }
        self.error(place.at, message)
    }

    /// A mistake in the CSS that begins at `css`, with its line and its character in the whole text.
    fn in_css(&self, css: usize, mistake: &Mistake) -> Error {
        let rest = self.text.get(css..).unwrap_or_default();
        // The empty lines before it aren't in it.
        let blank = rest.len() - rest.trim_start().len();
        let start = rest[..blank].rfind('\n').map_or(css, |line| css + line + 1);
        let first = self.lines.partition_point(|line| *line < start) + 1;
        let mut column = mistake.column;
        if mistake.line == 1 {
            let line = self.text[..start].rfind('\n').map_or(0, |at| at + 1);
            column += self.text[line..start].chars().count();
        }
        let line = first + mistake.line - 1;
        Error::Invalid(format!("line {line}, character {column}: {}", mistake.says))
    }

    /// The elements in the text, as far as they can be read without knowing what is right in them.
    pub fn nodes(&self, set: &Elements) -> Result<Vec<Node>> {
        let mut reader = Reader {
            text: self.text,
            at: 0,
            set,
            count: 0,
            tags: Vec::new(),
        };
        let inside = reader
            .inside(None, 1)
            .map_err(|wrong| self.error(wrong.at, &wrong.says))?;
        Ok(inside.slots.into_values().flatten().collect())
    }

    /// The lines that each of these elements takes, from 1, in the order that they stand in.
    pub fn lines(&self, nodes: &mut [Node]) -> Vec<Lines> {
        let line = |at: usize| self.lines.partition_point(|line| *line < at) + 1;
        let mut found = Vec::new();
        each(nodes, &mut |node| {
            found.extend(node.id.map(|id| Lines {
                id,
                first: line(node.at),
                last: line(node.end.max(1) - 1),
            }));
        });
        found
    }

    /// The page of these elements, checked as any other, and where each of them begins.
    pub fn build(&self, nodes: &[Node], set: &Elements) -> Result<(Page, Places)> {
        let mut reading = Reading {
            elements: set,
            seen: BTreeSet::new(),
            is_alone: false,
        };
        let mut places = Places::new();
        let root = self.elements(nodes, None, &mut reading, &mut places)?;
        let page = Page {
            root,
            elements: set.clone(),
        };
        page.check_size()?;
        Ok((page, places))
    }

    fn elements(
        &self,
        nodes: &[Node],
        parent: Option<crate::page::Parent<'_>>,
        reading: &mut Reading<'_>,
        places: &mut Places,
    ) -> Result<Vec<crate::page::Element>> {
        let mut elements = Vec::with_capacity(nodes.len());
        for node in nodes {
            let id = node.id.unwrap_or_else(|| unreachable!("every element has got its id"));
            let version = node
                .version
                .or_else(|| reading.elements.newest(&node.ty).map(|newest| newest.version));
            let Some(version) = version else {
                let about = format!("there's no element `<{}>`. {}", tag(&node.ty), names(reading.elements));
                return Err(self.error(node.at, &about));
            };
            let mut json = serde_json::json!({ "id": id.as_str(), "type": node.ty, "version": version });
            json["props"] = node.props.clone().into();
            json["style"] = node.style.clone().into();
            if let Some(json) = json.as_object_mut() {
                let definition = reading.elements.get(&node.ty, version).cloned();
                crate::page::say_no_picture(json, definition.as_deref());
            }
            let place = Begins {
                at: node.at,
                css: node.css,
            };
            let known = Places::from([(id, place)]);
            let element = reading.element(&json, parent, 1);
            let mut element = element.map_err(|error| self.about(&known, id, &error))?;
            places.insert(id, place);
            let definition = element.known.0.clone();
            for (name, inside) in &node.slots {
                if inside.is_empty() {
                    continue;
                }
                if definition.is_some() && name != DEFAULT_SLOT {
                    let about = format!(
                        "a `<{}>` has no `<slot>`. Put what is inside right in it",
                        tag(&node.ty)
                    );
                    return Err(self.error(node.at, &about));
                }
                let parent = Some((node.ty.as_str(), definition.as_deref()));
                let inside = self.elements(inside, parent, reading, places)?;
                element.slots.insert(name.clone(), inside);
            }
            elements.push(element);
        }
        Ok(elements)
    }

    /// Give the elements that are on `page` the version they have there. An id of another kind of element is dropped:
    /// this one takes its place. What is in the answer are the ids that somebody wrote.
    pub fn known_here(&self, nodes: &mut [Node], page: &Page) -> Result<BTreeSet<BlockId>> {
        let here: BTreeMap<_, _> = page.elements().map(|element| (element.id, element)).collect();
        let mut ids = BTreeSet::new();
        let mut first_wrong = None;
        each(nodes, &mut |node| {
            let Some(id) = node.id else { return };
            match here.get(&id) {
                Some(element) if element.ty != node.ty => node.id = None,
                Some(element) => {
                    let version = *node.version.get_or_insert(element.version);
                    if version != element.version && first_wrong.is_none() {
                        first_wrong = Some((node.at, element.version));
                    }
                    ids.insert(id);
                }
                None => drop(ids.insert(id)),
            }
        });
        match first_wrong {
            None => Ok(ids),
            Some((at, version)) => Err(self.error(
                at,
                &format!(
                    "this element has version {version}, and keeps it. Leave out `version`, or `id` for a new element"
                ),
            )),
        }
    }
}

fn names(set: &Elements) -> String {
    let names: Vec<_> = set.all().map(|definition| tag(&definition.name)).collect();
    format!("This site has `<{}>`", names.join(">`, `<"))
}

/// Do something with every element, each before the ones inside it.
fn each(nodes: &mut [Node], act: &mut impl FnMut(&mut Node)) {
    for node in nodes {
        act(node);
        node.slots.values_mut().for_each(|inside| each(inside, act));
    }
}

/// Give those without an id one.
pub(super) fn name(nodes: &mut [Node], rng: &impl Rng) -> Result<()> {
    let mut taken = BTreeSet::new();
    each(nodes, &mut |node| taken.extend(node.id));
    let mut failed = None;
    each(nodes, &mut |node| {
        while node.id.is_none() && failed.is_none() {
            match BlockId::generate(rng) {
                Ok(id) if taken.insert(id) => node.id = Some(id),
                Ok(_) => {}
                Err(error) => failed = Some(error),
            }
        }
    });
    failed.map_or(Ok(()), Err)
}

/// Give elements the ids, and the versions, of those on `page` that they are the same as.
pub(super) fn rename(nodes: &mut [Node], same: &BTreeMap<BlockId, BlockId>, page: &Page) {
    let versions: BTreeMap<_, _> = page.elements().map(|element| (element.id, element.version)).collect();
    each(nodes, &mut |node| {
        if let Some(id) = node.id.and_then(|id| same.get(&id)) {
            node.id = Some(*id);
            node.version = versions.get(id).copied();
        }
    });
}

/// What is between the tags of an element.
#[derive(Default)]
struct Inside {
    words: Words,
    slots: BTreeMap<String, Vec<Node>>,
}

/// An element whose end hasn't come yet.
#[derive(Clone, Copy)]
struct Open<'a> {
    at: usize,
    tag: &'a str,
    /// Whether it's a `<slot>`.
    is_slot: bool,
    /// Whether it has a text of its own.
    has_text: bool,
}

/// The value of an attribute.
enum Value {
    /// In quotes.
    Text(String),
    Json(Json),
}

/// Where it is, its name and its value.
type Attribute = (usize, String, Value);

struct Reader<'a> {
    text: &'a str,
    at: usize,
    set: &'a Elements,
    count: usize,
    /// The tags that haven't ended, the outermost first.
    tags: Vec<&'a str>,
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn take(&mut self, what: &str) -> bool {
        let is_there = self.rest().starts_with(what);
        if is_there {
            self.at += what.len();
        }
        is_there
    }

    fn space(&mut self) {
        let rest = self.rest();
        self.at += rest.len() - rest.trim_start().len();
    }

    fn while_in_name(&mut self, is_part: impl Fn(u8) -> bool) -> &'a str {
        let rest = self.rest();
        let length = rest.bytes().position(|byte| !is_part(byte)).unwrap_or(rest.len());
        self.at += length;
        &rest[..length]
    }

    /// What is in `open`, whose tag has been read.
    fn within(&mut self, open: Open<'a>, depth: usize) -> Read<Inside> {
        self.tags.push(open.tag);
        let inside = self.inside(Some(open), depth)?;
        self.tags.pop();
        Ok(inside)
    }

    /// Everything up to the end of `open`, or of the text. `depth` is that of the elements in it.
    fn inside(&mut self, open: Option<Open<'a>>, depth: usize) -> Read<Inside> {
        let mut inside = Inside::default();
        let has_text = open.is_some_and(|open| open.has_text);
        // Text comes before the elements in one that has both.
        let mut has_begun = false;
        loop {
            let at = self.at;
            let Some(letter) = self.rest().chars().next() else {
                return match open {
                    None => Ok(inside),
                    Some(open) => wrong(open.at, format!("`<{0}>` has no end. It ends with `</{0}>`", open.tag)),
                };
            };
            if letter == '<' {
                self.at += 1;
                if self.take("/") {
                    let name = self.while_in_name(is_in_tag);
                    self.space();
                    if !self.take(">") {
                        return wrong(at, "a tag at the end of something looks like `</section>`");
                    }
                    if inside.words.close(name) {
                        continue;
                    }
                    let is_open = |tag: &str| tag == name;
                    let mut marks = inside.words.open.iter().map(|(mark, _)| mark);
                    if !marks.clone().any(|mark| is_open(&mark.tag)) && !self.tags.iter().any(|tag| is_open(tag)) {
                        return wrong(at, format!("`</{name}>` ends something that never began"));
                    }
                    if let Some(mark) = marks.next_back() {
                        return wrong(mark.at, format!("`<{}>` has no end before `</{name}>`", mark.tag));
                    }
                    return match open {
                        Some(open) if open.tag != name => {
                            wrong(open.at, format!("`<{}>` has no end before `</{name}>`", open.tag))
                        }
                        _ => {
                            inside.words.end();
                            Ok(inside)
                        }
                    };
                }
                if self.rest().starts_with("!--") {
                    return wrong(at, "notes such as `<!-- … -->` can't be kept in a page, so take it out");
                }
                let name = self.while_in_name(is_in_tag);
                if name.is_empty() {
                    return wrong(at, "a `<` begins a tag. In a text it's written as `&lt;`");
                }
                if matches!(name, "a" | "b" | "br" | "em" | "i" | "strong") {
                    if !has_text || has_begun {
                        return wrong(at, no_text(open, has_begun));
                    }
                    self.mark(at, name, &mut inside.words)?;
                    continue;
                }
                if let Some((mark, _)) = inside.words.open.last() {
                    return wrong(mark.at, format!("`<{}>` has no end before `<{name}>`", mark.tag));
                }
                inside.words.end();
                has_begun = true;
                if name == "slot" && open.is_some_and(|open| !open.is_slot) {
                    self.slot(at, &mut inside, depth)?;
                } else {
                    let node = self.element(at, name, depth)?;
                    inside.slots.entry(DEFAULT_SLOT.into()).or_default().push(node);
                }
                continue;
            }
            if letter.is_whitespace() && letter.is_ascii() {
                self.at += 1;
                if has_text && !has_begun {
                    inside.words.space(letter);
                }
                continue;
            }
            if !has_text || has_begun {
                return wrong(at, no_text(open, has_begun && has_text));
            }
            let letter = self.letter(letter)?;
            inside.words.letter(letter);
        }
    }

    /// One character, which can be written as `&lt;`.
    fn letter(&mut self, letter: char) -> Read<char> {
        /// The longest of them.
        const LONGEST: usize = 10;
        let at = self.at;
        self.at += letter.len_utf8();
        if letter != '&' {
            return Ok(letter);
        }
        let name = self.rest().bytes().take(LONGEST).position(|byte| byte == b';');
        let name = name.and_then(|length| self.rest().get(..length));
        let is_one = |name: &&str| {
            let name = name.strip_prefix('#').unwrap_or(name);
            !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_alphanumeric())
        };
        // As in "salt & pepper".
        let Some(name) = name.filter(is_one) else {
            return Ok('&');
        };
        self.at += name.len() + 1;
        let number = name
            .strip_prefix('#')
            .map(|number| match number.strip_prefix(['x', 'X']) {
                Some(number) => u32::from_str_radix(number, 16).ok(),
                None => number.parse().ok(),
            });
        let letter = match (name, number) {
            (_, Some(number)) => number.and_then(char::from_u32),
            ("amp", _) => Some('&'),
            ("lt", _) => Some('<'),
            ("gt", _) => Some('>'),
            ("quot", _) => Some('"'),
            ("apos", _) => Some('\''),
            ("nbsp", _) => Some('\u{a0}'),
            _ => None,
        };
        letter.map_or_else(
            || {
                wrong(
                    at,
                    format!("`&{name};` isn't a character here. Write the character itself, or `&amp;` for an &"),
                )
            },
            Ok,
        )
    }

    /// The rest of a tag inside a text.
    fn mark(&mut self, at: usize, name: &str, words: &mut Words) -> Read<()> {
        let (attributes, is_closed) = self.attributes()?;
        if name == "br" {
            if !attributes.is_empty() {
                return wrong(at, "a `<br>` says nothing more");
            }
            words.line_break();
            return Ok(());
        }
        let kind = match name {
            "a" => {
                let mut attributes = attributes.into_iter();
                match (attributes.next(), attributes.next()) {
                    (Some((_, name, Value::Text(link))), None) if name == "href" => MarkKind::Link(link),
                    _ => {
                        return wrong(
                            at,
                            "a link looks like `<a href=\"/about\">About us</a>`, with nothing more",
                        );
                    }
                }
            }
            _ if !attributes.is_empty() => return wrong(at, format!("a `<{name}>` says nothing more")),
            "b" | "strong" => MarkKind::Bold,
            _ => MarkKind::Italic,
        };
        if words.open.iter().any(|(open, _)| open.kind.name() == kind.name()) {
            return wrong(at, format!("this is in a `<{name}>` already"));
        }
        if !is_closed {
            let tag = name.to_owned();
            words.open(OpenMark { at, tag, kind });
        }
        Ok(())
    }

    fn slot(&mut self, at: usize, into: &mut Inside, depth: usize) -> Read<()> {
        let (attributes, is_closed) = self.attributes()?;
        let mut attributes = attributes.into_iter();
        let (Some((_, attribute, Value::Text(name))), None) = (attributes.next(), attributes.next()) else {
            return wrong(at, "a slot looks like `<slot name=\"aside\">`");
        };
        if attribute != "name" {
            return wrong(at, "a slot looks like `<slot name=\"aside\">`");
        }
        let mut found = Inside::default();
        if !is_closed {
            let open = Open {
                at,
                tag: "slot",
                is_slot: true,
                has_text: false,
            };
            found = self.within(open, depth)?;
        }
        let nodes = found.slots.into_values().flatten();
        into.slots.entry(name).or_default().extend(nodes);
        Ok(())
    }

    fn element(&mut self, at: usize, name: &'a str, depth: usize) -> Read<Node> {
        if depth > MAX_DEPTH {
            return wrong(at, says(too_deep()));
        }
        self.count += 1;
        if self.count > MAX_ELEMENTS {
            let most = format!("a page has at most {MAX_ELEMENTS} elements. Divide it into several pages");
            return wrong(at, most);
        }
        let ty = name
            .split_once(':')
            .map_or_else(|| format!("core/{name}"), |(pack, name)| format!("{pack}/{name}"));
        let mut node = Node {
            at,
            end: at,
            id: None,
            version: None,
            props: Map::new(),
            style: Map::new(),
            css: None,
            slots: BTreeMap::new(),
            ty,
        };
        let (attributes, is_closed) = self.attributes()?;
        for (at, name, value) in &attributes {
            match (name.as_str(), value) {
                ("id", Value::Text(id)) => match id.parse() {
                    Ok(id) => node.id = Some(id),
                    Err(error) => return wrong(*at, says(error)),
                },
                ("version", value) => {
                    let number = match value {
                        Value::Text(number) => number.parse().ok(),
                        Value::Json(number) => number.as_u64().and_then(|number| u32::try_from(number).ok()),
                    };
                    match number.filter(|number| *number > 0) {
                        Some(number) => node.version = Some(number),
                        None => return wrong(*at, "a `version` is a whole number from 1"),
                    }
                }
                ("id", _) => return wrong(*at, "an `id` is ten lowercase letters and digits, in quotes"),
                _ => {}
            }
        }
        let set = self.set;
        let version = node.version;
        let definition = match version {
            None => set.newest(&node.ty),
            Some(version) => set.get(&node.ty, version),
        };
        let definition = definition.map(|definition| &**definition);
        if definition.is_none() && version.is_none() {
            return wrong(at, format!("there's no element `<{name}>`. {}", names(set)));
        }
        for (at, name, value) in attributes {
            if name == style::CSS && matches!(value, Value::Text(_)) {
                let quote = self.text[at..].find(['"', '\'']);
                node.css = quote.map(|quote| at + quote + 1);
            }
            if !matches!(name.as_str(), "id" | "version") {
                attribute(&mut node, definition, at, &name, value)?;
            }
        }
        if is_closed {
            node.end = self.at;
            return Ok(node);
        }
        if node.ty == CSS {
            self.css(at, &mut node)?;
            node.end = self.at;
            return Ok(node);
        }
        let open = Open {
            at,
            tag: name,
            is_slot: false,
            has_text: definition.is_some_and(Definition::has_text),
        };
        let inside = self.within(open, depth + 1)?;
        node.end = self.at;
        node.slots = inside.slots;
        if open.has_text {
            let marks = inside.words.marks;
            let text = Text::new(inside.words.text, marks);
            text.map_err(|error| Wrong { at, says: says(error) })?
                .into_props(&mut node.props);
        }
        Ok(node)
    }

    /// What is between `<css>` and `</css>`, as it is.
    fn css(&mut self, at: usize, node: &mut Node) -> Read<()> {
        const END: &str = "</css>";
        let Some(length) = self.rest().find(END) else {
            return wrong(at, "`<css>` has no end. It ends with `</css>`");
        };
        let text = css::stored(&self.rest()[..length]);
        node.css.get_or_insert(self.at);
        self.at += length + END.len();
        if !text.is_empty() && node.style.insert(style::CSS.to_owned(), text.into()).is_some() {
            return wrong(at, "write this CSS once: between the tags, or as `css`");
        }
        Ok(())
    }

    /// The attributes of a tag, and whether it ends with `/>`.
    fn attributes(&mut self) -> Read<(Vec<Attribute>, bool)> {
        let begins = self.at;
        let mut attributes: Vec<Attribute> = Vec::new();
        let mut names = BTreeSet::new();
        loop {
            let before = self.at;
            self.space();
            if self.take(">") {
                return Ok((attributes, false));
            }
            if self.take("/>") {
                return Ok((attributes, true));
            }
            let at = self.at;
            // Whoever is still writing it has the rest of the page after it.
            if self.rest().is_empty() || self.rest().starts_with('<') {
                return wrong(begins, "this tag has no end: a `>` is missing");
            }
            let name = self.while_in_name(is_in_name);
            if name.is_empty() || before == at {
                let found: String = self.rest().chars().take(20).collect();
                return wrong(
                    at,
                    format!("a tag looks like `<heading level=\"2\">`. This isn't part of one: {found:?}"),
                );
            }
            if !names.insert(name) {
                return wrong(at, format!("`{name}` is there twice"));
            }
            let mut value = Value::Json(Json::Bool(true));
            let after = self.at;
            self.space();
            if self.take("=") {
                self.space();
                value = self.value(name)?;
            } else {
                self.at = after;
            }
            attributes.push((at, name.to_owned(), value));
        }
    }

    fn value(&mut self, name: &str) -> Read<Value> {
        let at = self.at;
        for quote in ['"', '\''] {
            if self.rest().starts_with(quote) {
                self.at += 1;
                let mut text = String::new();
                loop {
                    match self.rest().chars().next() {
                        None => return wrong(at, format!("the value of `{name}` has no end: a {quote} is missing")),
                        Some(letter) if letter == quote => {
                            self.at += 1;
                            return Ok(Value::Text(text));
                        }
                        Some(letter) => text.push(self.letter(letter)?),
                    }
                }
            }
        }
        if self.take("{") {
            let mut json = serde_json::Deserializer::from_str(self.rest()).into_iter::<Json>();
            let value = json.next().and_then(std::result::Result::ok);
            let length = json.byte_offset();
            if let Some(value) = value {
                self.at += length;
                self.space();
                if self.take("}") {
                    return Ok(Value::Json(value));
                }
            }
            return wrong(
                at,
                format!("between {{ and }}, the value of `{name}` is JSON, and this isn't"),
            );
        }
        let word = self.while_in_name(|byte| !byte.is_ascii_whitespace() && !matches!(byte, b'>' | b'/'));
        match serde_json::from_str::<Json>(word) {
            Ok(value) if !value.is_string() && !value.is_array() && !value.is_object() => Ok(Value::Json(value)),
            _ => wrong(at, format!("put the value of `{name}` in quotes: `{name}=\"…\"`")),
        }
    }
}

const fn is_in_tag(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b':' | b'_')
}

fn no_text(open: Option<Open<'_>>, is_after: bool) -> String {
    match open {
        Some(open) if is_after => {
            format!("the text of a `<{}>` comes before the elements in it", open.tag)
        }
        Some(open) => format!(
            "a `<{}>` has no text of its own. Put it in a `<paragraph>` in it",
            open.tag
        ),
        None => "a text is always in something. Put it in a `<paragraph>`".into(),
    }
}

/// Put an attribute where it belongs.
fn attribute(node: &mut Node, definition: Option<&Definition>, at: usize, name: &str, value: Value) -> Read<()> {
    if let Some((width, _)) = parts().find(|(_, attribute)| *attribute == name) {
        match value {
            Value::Text(text) => {
                let style =
                    read_style(&text, takes(width, definition).as_deref()).map_err(|says| Wrong { at, says })?;
                if !style.is_empty() {
                    node.style.insert(width.into(), style.into());
                }
            }
            Value::Json(Json::Object(all)) if name == "style" => node.style.extend(all),
            Value::Json(_) if name == MOTION => {
                return wrong(at, "motion looks like `motion=\"seen: fade; speed: speed.slow\"`");
            }
            Value::Json(_) => return wrong(at, "a style looks like `style=\"gap: space.4; columns: 3\"`"),
        }
        return Ok(());
    }
    if style::IN_CODE.contains(&name) {
        let Value::Text(text) = value else {
            return wrong(at, format!("put the value of `{name}` in quotes: `{name}=\"…\"`"));
        };
        node.style.insert(name.to_owned(), text.into());
        return Ok(());
    }
    if name == style::CSS {
        let Value::Text(text) = value else {
            return wrong(at, format!("put the value of `{name}` in quotes: `{name}=\"…\"`"));
        };
        let text = css::stored(&text);
        if !text.is_empty() {
            node.style.insert(name.to_owned(), text.into());
        }
        return Ok(());
    }
    if let Some(setting) = name.strip_prefix("from.") {
        let Value::Text(text) = value else {
            return wrong(
                at,
                format!("put the value of `{name}` in quotes: `{name}=\"{{entry.title}}\"`"),
            );
        };
        let from = node.style.entry(FROM).or_insert_with(|| Map::new().into());
        from[setting] = text.into();
        return Ok(());
    }
    if name == "more.settings" {
        let Value::Json(Json::Object(more)) = value else {
            return wrong(at, "`more.settings` is an object in JSON, between { and }");
        };
        node.props.extend(more);
        return Ok(());
    }
    if name.contains('.') {
        let about = format!(
            "there's no `{name}`. For narrower screens there are `style.tablet` and `style.phone`, and for a value of the entry `from.text`"
        );
        return wrong(at, about);
    }
    let kind = definition
        .and_then(|definition| definition.setting(name))
        .map(|setting| &setting.kind);
    if name == "marks" && definition.is_some_and(Definition::has_text) || (name == "text" && kind.is_some()) {
        let tag = tag(&node.ty);
        return wrong(at, format!("the text is between the tags: `<{tag}>…</{tag}>`"));
    }
    let value = match (value, kind) {
        (Value::Text(text), Some(Kind::Number { .. } | Kind::Amount { .. } | Kind::TrueFalse)) => {
            serde_json::from_str(&text).unwrap_or(Json::String(text))
        }
        (Value::Text(text), _) => Json::String(text),
        (Value::Json(value), _) => value,
    };
    node.props.insert(name.to_owned(), value);
    Ok(())
}

/// The properties in `gap: space.4; columns: 3`.
pub(super) fn read_style(
    text: &str,
    takes: Option<&[&'static Property]>,
) -> std::result::Result<Map<String, Json>, String> {
    let mut style = Map::new();
    for part in text.split(';').map(str::trim).filter(|part| !part.is_empty()) {
        let (name, value) = part.split_once(':').ok_or_else(|| {
            let part: String = part.chars().take(40).collect();
            format!("a style looks like `gap: space.4; columns: 3`, and {part:?} has no `:`")
        })?;
        let name = camel(name.trim());
        let value = value.trim();
        if name.is_empty() || value.is_empty() {
            return Err("a style looks like `gap: space.4; columns: 3`".into());
        }
        let quoted = value.strip_prefix('\'').and_then(|value| value.strip_suffix('\''));
        for name in style::single(&name.as_str()) {
            let property = takes.and_then(|takes| takes.iter().find(|property| property.name == *name));
            let is_text = property.is_some_and(|property| !matches!(property.takes, Takes::Number { .. } | Takes::Yes));
            let json = match (quoted, serde_json::from_str::<Json>(value)) {
                (Some(quoted), _) => quoted.into(),
                (None, Ok(scalar)) if !is_text && (scalar.is_number() || scalar.is_boolean()) => scalar,
                _ => value.into(),
            };
            style.insert((*name).to_owned(), json);
        }
    }
    Ok(style)
}

/// `padding-block` as `paddingBlock`, for those who are used to CSS.
fn camel(name: &str) -> String {
    let mut parts = name.split('-');
    let mut camel = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let mut letters = part.chars();
        camel.extend(letters.next().map(|first| first.to_ascii_uppercase()));
        camel.push_str(letters.as_str());
    }
    camel
}

struct OpenMark {
    at: usize,
    tag: String,
    kind: MarkKind,
}

/// A text that is being read, with its marks.
#[derive(Default)]
struct Words {
    text: String,
    /// Its length in characters.
    length: usize,
    marks: Vec<Mark>,
    /// The tags that haven't ended, with where each began.
    open: Vec<(OpenMark, usize)>,
    /// The space that has come since the last letter.
    gap: String,
}

impl Words {
    fn push(&mut self, letter: char) {
        self.text.push(letter);
        self.length += 1;
    }

    /// Put in the space before something. One with a line break is a single space, or nothing at the start of a line.
    fn close_gap(&mut self) {
        let gap = std::mem::take(&mut self.gap);
        if !gap.contains('\n') {
            gap.chars().for_each(|letter| self.push(letter));
        } else if !self.text.is_empty() && !self.text.ends_with('\n') {
            self.push(' ');
        }
    }

    fn space(&mut self, letter: char) {
        self.gap.push(letter);
    }

    fn letter(&mut self, letter: char) {
        self.close_gap();
        self.push(letter);
    }

    fn line_break(&mut self) {
        self.end();
        self.push('\n');
    }

    fn open(&mut self, mark: OpenMark) {
        self.close_gap();
        self.open.push((mark, self.length));
    }

    /// End the innermost tag, when it's this one.
    fn close(&mut self, tag: &str) -> bool {
        if self.open.last().is_none_or(|(mark, _)| mark.tag != tag) {
            return false;
        }
        if !self.gap.contains('\n') {
            self.close_gap();
        }
        if let Some((mark, from)) = self.open.pop().filter(|(_, from)| *from < self.length) {
            self.marks.push(Mark {
                from,
                to: self.length,
                kind: mark.kind,
            });
        }
        true
    }

    /// Nothing more comes on this line.
    fn end(&mut self) {
        if self.gap.contains('\n') {
            self.gap.clear();
        }
        self.close_gap();
    }
}
