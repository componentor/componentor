//! A page to text.

use std::fmt::Write as _;

use serde_json::{Map, Value as Json};

use super::Lines;
use super::read::{RESERVED, parts, read_style, takes};
use crate::content::menu::LOCATIONS;
use crate::css;
use crate::page::element::{CSS, DEFAULT_SLOT, Definition, Kind};
use crate::page::style::Property;
use crate::page::text::{MarkKind, Text};
use crate::page::value::FROM;
use crate::page::{Element, NO_PICTURE, Page, style};

/// The text, and the lines that each element takes in it.
pub(super) fn page(page: &Page, with_ids: bool) -> (String, Vec<Lines>) {
    let mut writing = Writing {
        page,
        with_ids,
        text: String::new(),
        line: 1,
        lines: Vec::new(),
    };
    for element in &page.root {
        writing.element(element, 0);
    }
    (writing.text, writing.lines)
}

/// What the element is called in the text.
pub(super) fn tag(ty: &str) -> String {
    match ty.strip_prefix("core/") {
        // These are parts of a text, or a place.
        Some(name) if !matches!(name, "a" | "b" | "br" | "em" | "i" | "slot" | "strong") => name.to_owned(),
        _ => ty.replacen('/', ":", 1),
    }
}

struct Writing<'a> {
    page: &'a Page,
    with_ids: bool,
    text: String,
    /// The number of the line that is being written.
    line: usize,
    lines: Vec<Lines>,
}

impl Writing<'_> {
    fn element(&mut self, element: &Element, depth: usize) {
        let place = self.lines.len();
        self.lines.push(Lines {
            id: element.id,
            first: self.line,
            last: self.line,
        });
        self.tags(element, depth);
        self.lines[place].last = self.line;
        self.end_line();
    }

    fn end_line(&mut self) {
        self.text.push('\n');
        self.line += 1;
    }

    fn tags(&mut self, element: &Element, depth: usize) {
        let tag = tag(&element.ty);
        self.indent(depth);
        let _ = write!(self.text, "<{tag}");
        let definition = element.definition();
        self.settings(element, definition);
        self.style(&element.style, definition);
        let newest = self.page.elements.newest(&element.ty);
        if definition.is_none() || newest.is_none_or(|newest| newest.version != element.version) {
            self.attribute("version", &element.version.to_string());
        }
        if self.with_ids {
            self.attribute("id", element.id.as_str());
        }
        let css = element.css().map(str::to_owned);
        if let Some(css) = css {
            // Of an element that is nothing else it's between the tags, as in a file of its own.
            let is_whole =
                element.ty == CSS && element.slots.is_empty() && !css.contains("</") && css::stored(&css) == css;
            if is_whole {
                self.text.push('>');
                self.end_line();
                self.lines_of(&css);
                self.end_line();
                self.indent(depth);
                let _ = write!(self.text, "</{tag}>");
                return;
            }
            self.css(&css);
        }
        let words = element.text().filter(|text| !text.as_str().is_empty());
        if words.is_none() && element.slots.is_empty() {
            self.text.push_str("/>");
            return;
        }
        self.text.push('>');
        if let Some(words) = words {
            self.words(&words, !element.slots.is_empty());
        }
        if !element.slots.is_empty() {
            self.end_line();
            for (name, inside) in &element.slots {
                if name == DEFAULT_SLOT {
                    inside.iter().for_each(|element| self.element(element, depth + 1));
                    continue;
                }
                self.indent(depth + 1);
                self.text.push_str("<slot");
                self.attribute("name", name);
                self.text.push('>');
                self.end_line();
                inside.iter().for_each(|element| self.element(element, depth + 2));
                self.indent(depth + 1);
                self.text.push_str("</slot>");
                self.end_line();
            }
            self.indent(depth);
        }
        let _ = write!(self.text, "</{tag}>");
    }

    fn indent(&mut self, depth: usize) {
        for _ in 0..depth {
            self.text.push_str("  ");
        }
    }

    fn attribute(&mut self, name: &str, value: &str) {
        let _ = write!(self.text, " {name}=\"");
        value.chars().for_each(|letter| escape(letter, true, &mut self.text));
        self.text.push('"');
    }

    fn lines_of(&mut self, text: &str) {
        self.line += text.matches('\n').count();
        self.text.push_str(text);
    }

    /// CSS as an attribute, with its lines as they are. Only what would mean something else here is written another way.
    fn css(&mut self, css: &str) {
        let quote = if css.contains('"') && !css.contains('\'') {
            '\''
        } else {
            '"'
        };
        let mut text = String::new();
        for (at, letter) in css.char_indices() {
            match letter {
                '&' if is_character(&css[at + 1..]) => text.push_str("&amp;"),
                '"' if quote == '"' => text.push_str("&quot;"),
                '\n' | '\t' => text.push(letter),
                '&' | '<' | '>' | '"' => text.push(letter),
                letter => escape(letter, false, &mut text),
            }
        }
        let _ = write!(self.text, " css={quote}");
        // CSS of several lines stands by itself. Reading it takes empty lines around it away.
        let around = if text.contains('\n') && css::stored(css) == css {
            "\n"
        } else {
            ""
        };
        self.lines_of(&format!("{around}{text}{around}"));
        self.text.push(quote);
    }

    fn settings(&mut self, element: &Element, definition: Option<&Definition>) {
        let Some(definition) = definition else {
            let mut more = Map::new();
            for (name, value) in by_name(&element.props) {
                let is_name = !name.is_empty() && name.bytes().all(is_in_name) && !name.contains('.');
                if !is_name || RESERVED.contains(&name.as_str()) {
                    more.insert(name.clone(), value.clone());
                    continue;
                }
                match value {
                    Json::String(text) => self.attribute(name, text),
                    Json::Bool(true) => drop(write!(self.text, " {name}")),
                    Json::Array(_) | Json::Object(_) => self.json(name, value),
                    _ => drop(write!(self.text, " {name}={value}")),
                }
            }
            if !more.is_empty() {
                self.json("more.settings", &more.into());
            }
            return;
        };
        for setting in &definition.settings {
            let Some(value) = element.props.get(&setting.name) else {
                continue;
            };
            if setting.name == "text" || is_as_it_starts(&setting.kind, value) {
                continue;
            }
            if RESERVED.contains(&setting.name.as_str()) {
                let one = Map::from_iter([(setting.name.clone(), value.clone())]);
                self.json("more.settings", &one.into());
                continue;
            }
            match value {
                Json::String(text) => self.attribute(&setting.name, text),
                Json::Bool(true) => drop(write!(self.text, " {}", setting.name)),
                _ => self.attribute(&setting.name, &value.to_string()),
            }
        }
    }

    fn json(&mut self, name: &str, value: &Json) {
        let mut value = value.clone();
        value.sort_all_objects();
        let _ = write!(self.text, " {name}={{{value}}}");
    }

    /// As `name: value`, or as JSON when there is something in it that can't be said that way.
    fn style(&mut self, style: &Map<String, Json>, definition: Option<&Definition>) {
        if style.is_empty() {
            return;
        }
        // What it's called comes first, because that's what somebody looks for.
        let words = style::IN_CODE.map(|name| (name, style.get(name)));
        let mut style = style.clone();
        // That it's an example isn't said here: whoever changes the text has nothing more to do.
        style.remove(style::EXAMPLE);
        // It has a place of its own, after everything else.
        if style.get(style::CSS).is_some_and(Json::is_string) {
            style.remove(style::CSS);
        }
        for (name, word) in words {
            if let Some(word) = word.and_then(Json::as_str) {
                self.attribute(name, word);
                style.remove(name);
            }
        }
        if let Some(from) = style.get(FROM).and_then(Json::as_object) {
            let all = || from.iter().map(|(setting, pattern)| Some((setting, pattern.as_str()?)));
            // A newer version can have put something there that this one can't say.
            if all()
                .all(|one| one.is_some_and(|(setting, _)| definition.is_some_and(|own| own.setting(setting).is_some())))
            {
                for (setting, pattern) in all().flatten() {
                    self.attribute(&format!("{FROM}.{setting}"), pattern);
                }
                style.remove(FROM);
            }
        }
        let style = &style;
        let mut lines = Vec::new();
        for (width, name) in parts() {
            let Some(properties) = style.get(width) else { continue };
            let line = properties
                .as_object()
                .and_then(|properties| line(properties, takes(width, definition).as_deref()));
            lines.push(line.map(|line| (name, line)));
        }
        if lines.len() != style.len() || lines.iter().any(Option::is_none) {
            self.json("style", &style.clone().into());
            return;
        }
        for (name, line) in lines.into_iter().flatten() {
            self.attribute(name, &line);
        }
    }

    /// A text with its marks as tags. A link is always outside the others, so that none has to be opened twice.
    fn words(&mut self, text: &Text, something_follows: bool) {
        /// The outermost first.
        const ORDER: [&str; 3] = ["a", "b", "i"];
        let mut edges: Vec<usize> = text.marks().iter().flat_map(|mark| [mark.from, mark.to]).collect();
        edges.sort_unstable();
        edges.dedup();
        let mut edges = edges.into_iter().peekable();
        let mut coming = text.marks().iter().peekable();
        let mut open: [Option<(usize, String)>; 3] = [None, None, None];
        let count = text.as_str().chars().count();
        for (at, letter) in text.as_str().chars().map(Some).chain([None]).enumerate() {
            if edges.next_if_eq(&at).is_some() {
                let mut wanted = open.clone();
                for one in &mut wanted {
                    if one.as_ref().is_some_and(|(end, _)| *end == at) {
                        *one = None;
                    }
                }
                let mut first = (0..3).find(|index| open[*index].is_some() && wanted[*index].is_none());
                while let Some(mark) = coming.next_if(|mark| mark.from == at) {
                    let (index, link) = match &mark.kind {
                        MarkKind::Link(href) => (0, href.clone()),
                        MarkKind::Bold => (1, String::new()),
                        MarkKind::Italic => (2, String::new()),
                    };
                    wanted[index] = Some((mark.to, link));
                    first = Some(first.map_or(index, |first| first.min(index)));
                }
                let first = first.unwrap_or(3);
                for index in (first..3).rev().filter(|index| open[*index].is_some()) {
                    let _ = write!(self.text, "</{}>", ORDER[index]);
                }
                for index in first..3 {
                    match &wanted[index] {
                        Some((_, link)) if index == 0 => {
                            self.text.push_str("<a");
                            self.attribute("href", link);
                            self.text.push('>');
                        }
                        Some(_) => drop(write!(self.text, "<{}>", ORDER[index])),
                        None => {}
                    }
                }
                open = wanted;
            }
            match letter {
                Some('\n') => self.text.push_str("<br>"),
                // It would go with the line break after it.
                Some(' ') if something_follows && at + 1 == count => self.text.push_str("&#32;"),
                Some('\t') => self.text.push_str("&#9;"),
                Some(letter) => escape(letter, false, &mut self.text),
                None => {}
            }
        }
    }
}

/// Whether what comes after a `&` makes it a character that is written another way, such as `&lt;`.
fn is_character(after: &str) -> bool {
    after.split_once(';').is_some_and(|(name, _)| {
        let name = name.strip_prefix('#').unwrap_or(name);
        !name.is_empty() && name.len() < 10 && name.bytes().all(|byte| byte.is_ascii_alphanumeric())
    })
}

pub(super) const fn is_in_name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.')
}

/// Whether the setting has the value that it gets when nobody says anything.
fn is_as_it_starts(kind: &Kind, value: &Json) -> bool {
    match kind {
        Kind::RichText | Kind::Text { .. } | Kind::Link | Kind::Icon | Kind::EntryField { .. } => value == "",
        Kind::TrueFalse => value == false,
        Kind::Menu => value == LOCATIONS[0].name,
        Kind::Select(choices) => choices.first().is_some_and(|first| value == first.as_str()),
        Kind::EntryType => value == "post",
        Kind::Image => value == NO_PICTURE,
        Kind::Number { .. } | Kind::Amount { .. } | Kind::Video => false,
    }
}

/// In the order of the names, as [`super::same_order`].
fn by_name(all: &Map<String, Json>) -> impl Iterator<Item = (&String, &Json)> {
    let mut all: Vec<_> = all.iter().collect();
    all.sort_unstable_by_key(|(name, _)| *name);
    all.into_iter()
}

/// The properties of one width. `None` when reading them wouldn't give the same.
fn line(properties: &Map<String, Json>, takes: Option<&[&'static Property]>) -> Option<String> {
    let mut line = String::new();
    let mut left = properties.clone();
    for (name, value) in by_name(properties) {
        if !left.contains_key(name) {
            continue;
        }
        let pair = style::PAIRS.iter().find(|(_, two)| two.contains(&name.as_str()));
        let pair = pair.filter(|(_, two)| two.iter().all(|one| properties.get(*one) == Some(value)));
        let name = pair.map_or(name.as_str(), |(pair, _)| pair);
        for one in style::single(&name) {
            left.remove(*one);
        }
        let plain = match value {
            Json::String(text) => text.clone(),
            other => other.to_string(),
        };
        let quoted = format!("'{plain}'");
        let is_same = |written: &String| {
            let read = read_style(&format!("{name}: {written}"), takes).ok();
            read.is_some_and(|read| read.len() == style::single(&name).len() && read.values().all(|one| one == value))
        };
        let written = [plain, quoted].into_iter().find(is_same)?;
        if !line.is_empty() {
            line.push_str("; ");
        }
        let _ = write!(line, "{name}: {written}");
    }
    let read = read_style(&line, takes).ok()?;
    (read == *properties).then_some(line)
}

fn escape(letter: char, in_quotes: bool, text: &mut String) {
    match letter {
        '&' => text.push_str("&amp;"),
        '<' => text.push_str("&lt;"),
        '>' => text.push_str("&gt;"),
        '"' if in_quotes => text.push_str("&quot;"),
        '\u{a0}' => text.push_str("&nbsp;"),
        letter if letter.is_control() => drop(write!(text, "&#{};", u32::from(letter))),
        letter => text.push(letter),
    }
}
