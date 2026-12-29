//! A page as HTML, as plain text, and as an outline.
//!
//! The HTML is made here from the tree, so everything that came from a person or an AI tool is escaped, and
//! there is no way to put HTML of one's own on a page.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde_json::{Map, Value as Json, json};

use super::element::template::{Around, Node, Piece, Put, Tag, Test, When};
use super::element::{Definition, HEADING, Kind, LIST_ITEM, LOGO, SECTION, Setting, Video, closest};
use super::site::{self, MenuWords};
use super::style::{self, Sheet};
use super::text::{Mark, MarkKind, Text};
use super::value::Values;
use super::{BlockId, Element, Fetch, Look, Page, Placed, picture_html};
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
        let mut writing = Writing::new(*look);
        writing.render(self);
        writing.html
    }
}

/// Several pages that are shown as one, such as a header, what is under it and a footer, each with its own look. What they
/// share is written once.
#[derive(Debug, Default)]
pub struct Together<'a> {
    sheet: Sheet<'a>,
    outside: BTreeSet<&'a str>,
}

impl<'a> Together<'a> {
    /// The HTML of one more page.
    #[must_use]
    pub fn add(&mut self, page: &'a Page, look: Look<'a>) -> String {
        let mut writing = Writing::new(look);
        writing.sheet = std::mem::take(&mut self.sheet);
        for element in &page.root {
            writing.render(element);
        }
        self.outside.extend(writing.outside);
        self.sheet = writing.sheet;
        writing.html
    }

    /// What they share.
    #[must_use]
    pub fn finish(self) -> Rendered {
        Rendered {
            html: String::new(),
            css: self.sheet.finish(),
            outside: self.outside.into_iter().map(str::to_owned).collect(),
        }
    }
}

impl Page {
    /// The menus that it shows: the id of one, or the name of a place, such as `header`.
    pub fn menu_names(&self) -> impl Iterator<Item = &str> {
        self.elements().filter_map(|element| {
            let mut settings = element.definition()?.settings.iter();
            let setting = settings.find(|setting| setting.kind == Kind::Menu)?;
            element.props.get(&setting.name)?.as_str()
        })
    }

    /// Those of them that aren't of a place, by their ids.
    #[must_use]
    pub fn menus(&self) -> BTreeSet<crate::Id> {
        self.menu_names().filter_map(|name| name.parse().ok()).collect()
    }

    /// The page as safe HTML, as visitors get it.
    #[must_use]
    pub fn to_html(&self, look: &Look<'_>) -> String {
        self.render(look).html
    }

    /// The page as safe HTML with the CSS that belongs to it. The two come from one page and one set of elements, so
    /// they always fit each other: whoever shows one shows the other with it.
    #[must_use]
    pub fn render(&self, look: &Look<'_>) -> Rendered {
        let mut together = Together::default();
        let html = together.add(self, *look);
        Rendered {
            html,
            ..together.finish()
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
    look: Look<'a>,
    /// Whose values are shown: those of the entry that the page is about, or of one in a list.
    entry: Option<&'a Values>,
    /// How many entries of a list came before the one that is shown. `None` outside of a list.
    turn: Option<usize>,
    /// Whether visitors don't get the section that is being written, where a page is built.
    is_section_hidden: bool,
    /// Which of the languages of the elements is closest to the page's.
    language: usize,
    /// Whether the next picture is fetched at once.
    at_once: bool,
}

/// An element with what its template needs to know about it.
#[derive(Clone, Copy)]
struct Subject<'a, 'p> {
    element: &'a Element,
    definition: &'a Definition,
    /// Its settings, with the values of the entry in their places.
    props: &'p Map<String, Json>,
}

impl<'p> Subject<'_, 'p> {
    fn value(self, name: &str) -> &'p Json {
        self.props.get(name).unwrap_or(&Json::Null)
    }

    fn words(self, name: &str) -> &'p str {
        self.value(name).as_str().unwrap_or_default().trim()
    }

    fn picture(self) -> Option<Placed<'p>> {
        self.definition.setting("picture")?;
        Placed::read(self.props)
    }

    fn video(self, name: &str) -> Option<Video<'p>> {
        Video::read(self.words(name))
    }
}

impl<'a> Writing<'a> {
    fn new(look: Look<'a>) -> Self {
        Self {
            html: String::new(),
            sheet: Sheet::default(),
            outside: BTreeSet::new(),
            entry: look.given.entry.as_ref(),
            turn: None,
            is_section_hidden: false,
            look,
            language: closest(look.language),
            at_once: look.first_at_once,
        }
    }

    fn render(&mut self, element: &'a Element) {
        if element.ty != SECTION {
            return self.write(element);
        }
        let is_hidden = self.is_hidden_section(element);
        if is_hidden && !self.look.ids {
            return;
        }
        let around = std::mem::replace(&mut self.is_section_hidden, is_hidden);
        self.write(element);
        self.is_section_hidden = around;
    }

    /// Whether visitors don't get a section, because each list in it that can hide it is empty.
    fn is_hidden_section(&self, section: &Element) -> bool {
        let lists = section.hiding_lists();
        !lists.is_empty()
            && lists
                .into_iter()
                .all(|list| self.turn.is_some() || self.entries_of(list).is_empty())
    }

    /// What a list shows.
    fn entries_of(&self, list: &Element) -> &[Values] {
        let listed = list.list_key().and_then(|key| self.look.given.lists.get(&key));
        listed.map(|listed| listed.entries.as_slice()).unwrap_or_default()
    }

    fn write(&mut self, element: &'a Element) {
        match element.definition() {
            Some(definition) => {
                let filled = element.filled(definition, self.entry, self.look.site);
                if !self.look.ids && (filled.is_empty || self.says_title_again(element)) {
                    return;
                }
                self.outside.extend(definition.outside.iter().map(String::as_str));
                let subject = Subject {
                    element,
                    definition,
                    props: &filled.props,
                };
                self.nodes(&definition.template.0, subject);
            }
            // Of an element that the site doesn't have, visitors see what is inside.
            None => self.inside(element),
        }
    }

    /// Whether it's the title in a template around something that has a title of its own.
    fn says_title_again(&self, element: &Element) -> bool {
        self.turn.is_none()
            && element.ty == HEADING
            && element.props.get("level").and_then(Json::as_u64) == Some(1)
            && element.shows_title()
            && self
                .look
                .given
                .content
                .as_ref()
                .is_some_and(|content| content.has_title)
    }

    /// Whether somebody can choose what is being written, where a page is built. Of a list that is the first entry.
    const fn is_chosen_here(&self) -> bool {
        self.look.ids && matches!(self.turn, None | Some(0))
    }

    /// A name that nothing else on the page has.
    fn key(&self, element: &Element) -> String {
        match self.turn {
            None | Some(0) => element.id.to_string(),
            Some(turn) => format!("{}-{turn}", element.id),
        }
    }

    /// What is inside, once for each entry in the list.
    fn entries(&mut self, subject: Subject<'a, '_>) {
        // One in another shows nothing: it would ask for as many lists as there are entries.
        if self.turn.is_some() {
            return;
        }
        let Subject { element, .. } = subject;
        let listed = element.list_key().and_then(|key| self.look.given.lists.get(&key));
        let entries = listed.map(|listed| listed.entries.as_slice()).unwrap_or_default();
        let empty = subject.words("empty");
        let hides = element.hides_section();
        // Whoever builds is told why visitors don't see what is here.
        let says = match (
            self.look.ids && (hides || empty.is_empty()),
            hides && self.is_section_hidden,
        ) {
            (true, true) => self.own_words("list-section-hidden", subject),
            (true, false) => self.own_words("list-hidden", subject),
            (false, _) => empty,
        };
        let around = (self.entry, self.look.stop.take());
        if entries.is_empty() {
            // Whoever builds still has to see what is in it.
            if self.look.ids {
                self.html.push_str("<ul><li class=\"inside\">");
                (self.entry, self.turn) = (self.look.given.example.as_ref(), Some(0));
                self.inside(element);
                self.html.push_str("</li></ul>");
            }
            self.html.push_str("<p class=\"none\">");
            escape_all(says, &mut self.html);
            self.html.push_str("</p>");
        } else {
            self.html.push_str("<ul>");
            for (turn, entry) in entries.iter().enumerate() {
                (self.entry, self.turn) = (Some(entry), Some(turn));
                self.html.push_str(if self.is_chosen_here() {
                    "<li class=\"inside\">"
                } else {
                    "<li>"
                });
                self.inside(element);
                self.html.push_str("</li>");
            }
            self.html.push_str("</ul>");
        }
        self.turn = None;
        (self.entry, self.look.stop) = around;
    }

    /// The way to the entries before and after those in a list.
    fn more(&mut self, subject: Subject<'a, '_>) {
        let listed = subject
            .element
            .list_key()
            .and_then(|key| self.look.given.lists.get(&key));
        let Some(listed) = listed.filter(|listed| listed.newest.is_some() || listed.older.is_some()) else {
            return;
        };
        let _ = write!(self.html, "<nav aria-label=\"");
        escape_all(self.own_words("list-more", subject), &mut self.html);
        self.html.push_str("\">");
        for (link, name, rel) in [
            (&listed.newest, "list-newest", ""),
            (&listed.older, "list-older", " class=\"older\""),
        ] {
            if let Some(link) = link {
                self.html.push_str("<a href=\"");
                escape_all(link, &mut self.html);
                let _ = write!(self.html, "\"{rel}>");
                escape_all(self.own_words(name, subject), &mut self.html);
                self.html.push_str("</a>");
            }
        }
        self.html.push_str("</nav>");
    }

    fn around(&mut self, around: Around, subject: Subject<'a, '_>) {
        match around {
            Around::Entries => {
                self.entries(subject);
                self.more(subject);
            }
            Around::Content => match &self.look.given.content {
                Some(content) => {
                    let class = if content.is_built { "text" } else { "text is-written" };
                    // It was made here before, from a page.
                    let page = if content.is_edited { " data-page" } else { "" };
                    let _ = write!(self.html, "<div class=\"{class}\"{page}>{}</div>", content.html);
                }
                None => {
                    self.html.push_str("<p class=\"none\">");
                    escape_all(self.own_words("content-here", subject), &mut self.html);
                    self.html.push_str("</p>");
                }
            },
            Around::Languages => {
                self.html.push_str("<ul>");
                for link in &self.look.given.languages {
                    let mut tag = String::new();
                    escape_all(&link.tag, &mut tag);
                    let _ = write!(self.html, "<li><a hreflang=\"{tag}\" lang=\"{tag}\" href=\"");
                    escape_all(&link.href, &mut self.html);
                    self.html.push_str("\">");
                    escape_all(&link.name, &mut self.html);
                    self.html.push_str("</a></li>");
                }
                self.html.push_str("</ul>");
            }
        }
    }

    fn inside(&mut self, element: &'a Element) {
        for child in element.children() {
            self.render(child);
        }
    }

    fn nodes(&mut self, nodes: &'a [Node], subject: Subject<'a, '_>) {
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

    fn tag(&mut self, tag: &'a Tag, subject: Subject<'a, '_>) {
        let start = self.html.len() + 1;
        self.html.push('<');
        self.html.push_str(&tag.name);
        if let Some(number) = &tag.number {
            let _ = write!(self.html, "{}", subject.value(number).as_u64().unwrap_or(1));
        }
        let name = self.html[start..].to_owned();
        let mut classes = String::new();
        if tag.is_root {
            if self.is_chosen_here() {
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
    fn attribute(&self, pieces: &[Piece], subject: Subject<'_, '_>) -> String {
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
                Piece::Put(Put::SiteName) => escape_all(&self.look.site.name, &mut text),
                Piece::Put(Put::SiteHome) => escape_all(self.look.site.home(), &mut text),
                // Reading the template refuses these here.
                Piece::Put(Put::Inside | Put::Around(_) | Put::Symbol(_)) => {}
                Piece::If(when, one, other) => {
                    let which = if self.holds(when, subject) { one } else { other };
                    text.push_str(&self.attribute(which, subject));
                }
            }
        }
        text
    }

    fn own_words<'b>(&self, name: &str, subject: Subject<'b, '_>) -> &'b str {
        subject.definition.text_in(self.language, name).unwrap_or_default()
    }

    fn put(&mut self, put: &'a Put, subject: Subject<'a, '_>) {
        match put {
            Put::Inside => self.inside(subject.element),
            Put::Around(around) => self.around(*around, subject),
            Put::Words(name) => escape_all(self.own_words(name, subject), &mut self.html),
            Put::Symbol(name) => self.symbol(name),
            Put::Site(name) => self.html.push_str(subject.video(name).map_or("", Video::site)),
            Put::SiteName => escape_all(&self.look.site.name, &mut self.html),
            Put::Cover(_) | Put::SiteHome => {}
            Put::Setting(name) => match subject.definition.setting(name).map(|setting| &setting.kind) {
                Some(Kind::RichText) => {
                    if let Ok(text) = Text::from_props(subject.props) {
                        // The title of an entry in a list leads to it.
                        let link = self.turn.and_then(|_| self.entry?.link());
                        let link = link.filter(|_| subject.element.shows_title());
                        if let Some(link) = link {
                            self.html.push_str("<a class=\"goes\" href=\"");
                            escape_all(link, &mut self.html);
                            self.html.push_str("\">");
                        }
                        write_text(&text, &mut self.html);
                        if link.is_some() {
                            self.html.push_str("</a>");
                        }
                    }
                }
                Some(Kind::Image) => {
                    let key = self.key(subject.element);
                    match subject.picture() {
                        // It's small, on every page, and in a link, where nothing can be stopped.
                        Some(placed) if subject.element.ty == LOGO => {
                            let look = Look {
                                sizes: ["12rem"; 2],
                                stop: None,
                                ..self.look
                            };
                            self.html.push_str(&picture_html(&placed, &look, &key, Fetch::WithPage));
                        }
                        Some(placed) => {
                            let fetch = if self.at_once { Fetch::First } else { Fetch::Near };
                            self.html.push_str(&picture_html(&placed, &self.look, &key, fetch));
                            self.at_once &= self.look.pictures.file(placed.id).is_none();
                        }
                        None => {}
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
                Some(Kind::Menu) => self.menu(subject),
                _ => escape_all(subject.words(name), &mut self.html),
            },
        }
    }

    fn menu(&mut self, subject: Subject<'a, '_>) {
        let says = |name| self.own_words(name, subject);
        let words = MenuWords {
            open: says("menu-open"),
            close: says("menu-close"),
            more: says("menu-more"),
            home: says("menu-home"),
            empty: says("menu-empty"),
            new_tab: says("menu-new-tab"),
        };
        let links = self.look.site.menu(subject.words("menu"));
        let is_column = subject.words("look") == "column";
        let key = self.key(subject.element);
        site::write_menu(links, is_column, &words, (&key, &self.look), &mut self.html);
    }

    fn symbol(&mut self, name: &str) {
        if let Some(icon) = icons::find(name) {
            icon.write(&mut self.html, "icon");
        }
    }

    /// The icon in a setting, if it can be drawn.
    fn icon(&self, name: &str, subject: Subject<'_, '_>) -> Option<Icon<'a>> {
        self.look.icons.find(subject.words(name))
    }

    fn holds(&self, when: &When, subject: Subject<'_, '_>) -> bool {
        let is_so = match &when.what {
            Test::Is(name, choice) => subject.words(name) == choice,
            Test::Drawn(name) => self.icon(name, subject).is_some(),
            Test::File => {
                let placed = subject.picture();
                placed.is_some_and(|placed| self.look.pictures.file(placed.id).is_some())
            }
            Test::Any(Around::Content) => self.look.ids || self.look.given.content.is_some(),
            Test::Any(Around::Languages) => self.look.ids || !self.look.given.languages.is_empty(),
            Test::Any(Around::Entries) => {
                let has_any = !self.entries_of(subject.element).is_empty();
                let says = !subject.element.hides_section() && !subject.words("empty").is_empty();
                self.look.ids || (self.turn.is_none() && (has_any || says))
            }
            Test::Says(name) => match subject.definition.setting(name).map(|setting| &setting.kind) {
                // What is gone for good leaves nothing, except where someone looks for what changed. One that nobody has chosen
                // isn't gone.
                Some(Kind::Image) => {
                    let placed = subject.picture();
                    (self.look.ids && placed.is_some())
                        || placed.is_some_and(|placed| self.look.pictures.get(placed.id).is_some())
                }
                // Whoever builds has to see that it is there, and why nothing is in it.
                Some(Kind::Menu) => self.look.ids || !self.look.site.menu(subject.words(name)).is_empty(),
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
