//! A page as HTML, as plain text, and as an outline.
//!
//! The HTML is made here from the tree, so everything that came from a person or an AI tool is escaped, and
//! there is no way to put HTML of one's own on a page.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde_json::{Map, Value as Json, json};

use super::behind::Place;
use super::details;
use super::element::catalog::WORDS;
use super::element::template::{Around, EMPTY, Node, Of, Piece, Put, Tag, Test, When};
use super::element::{
    ACCORDION, ACCORDION_ITEM, About, CSS, Definition, HEADING, Kind, LIST, LIST_ITEM, LOGO, SECTION, Setting, Video,
    Wanted, closest,
};
use super::extra::{Extra, script_of};
use super::folding::Folds;
use super::map::{self, MapWords};
use super::motion;
use super::site::{self, MenuWords};
use super::style::{self, Said, Screens, Sheet, add};
use super::text::{Mark, MarkKind, Text};
use super::turning::{self, SlideWords};
use super::value::{Scope, Values};
use super::{BlockId, Element, Fetch, Look, Page, Placed, picture_html};
use crate::Id;
use crate::content::media::CopyKind;
use crate::icons::{self, Icon};

/// The most characters of a text in an outline.
const OUTLINE_CHARS: usize = 80;
/// More than a list in a field has rows.
const MOST_ROWS: usize = 1_001;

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
    /// Whether there's a form that somebody can send.
    pub has_forms: bool,
    /// Whether there's a video of the site's own.
    pub has_films: bool,
    /// The script that something on it needs, for a tag of its own. Empty when nothing does.
    pub script: String,
    /// The names in CSS that somebody wrote that can be those of fonts, in lowercase.
    pub families: BTreeSet<String>,
    /// What plugins are asked for, each thing once. Whoever can ask them does, and renders it again with the answers.
    pub wanted: Vec<Wanted>,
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

impl Rendered {
    /// The class for the picture of `entry` where something else than the page shows it, such as above the title. None when it's
    /// on the page already: only one can grow into the one on another page.
    pub fn grow(&mut self, entry: crate::Id) -> Option<String> {
        let (class, css) = motion::grown(entry);
        (!self.css.contains(&css)).then(|| {
            self.css.push_str(&css);
            class
        })
    }
}

impl Element {
    /// This element by itself, as it is on a page, in `around` if it's in something there. Its CSS is that of the page.
    pub(super) fn to_html(&self, around: Option<&Self>, look: &Look<'_>) -> String {
        let mut writing = Writing::new(*look);
        if let Some(around) = around {
            writing.stand_in(around);
        }
        writing.render(self, None);
        writing.html
    }
}

/// Several pages that are shown as one, such as a header, what is under it and a footer, each with its own look. What they
/// share is written once.
#[derive(Debug, Default)]
pub struct Together<'a> {
    sheet: Sheet<'a>,
    screens: Screens,
    outside: BTreeSet<&'a str>,
    has_forms: bool,
    has_films: bool,
    /// The parts of the script that are needed. Not where somebody builds: there all of it is seen and stands still, and a button
    /// shows what moves.
    scripts: BTreeSet<Extra>,
    wanted: BTreeMap<String, Wanted>,
    /// The fonts of the site's own that elements have.
    fonts: BTreeSet<String>,
    /// Whether somebody builds one of the pages.
    is_built: bool,
}

impl<'a> Together<'a> {
    /// Pages of which somebody builds one, which is the one with ids. What somebody wrote as CSS for that page isn't in this: it
    /// can be another one in a moment, so whoever shows it there gets it with the page.
    #[must_use]
    pub fn being_built() -> Self {
        Self {
            is_built: true,
            ..Self::default()
        }
    }

    /// The HTML of one more page.
    #[must_use]
    pub fn add(&mut self, page: &'a Page, look: Look<'a>) -> String {
        let mut writing = Writing::new(look);
        writing.sheet = std::mem::take(&mut self.sheet);
        let is_of_built = self.is_built && look.ids;
        let is_left_out = |element: &Element| is_of_built && element.ty == CSS;
        for element in page.root.iter().filter(|element| !is_left_out(element)) {
            writing.render(element, None);
        }
        if !look.ids {
            self.scripts.extend(writing.sheet.extras());
        }
        self.has_forms |= writing.has_forms;
        self.has_films |= writing.has_films;
        self.wanted.extend(writing.wanted);
        self.outside.extend(writing.outside);
        self.sheet = writing.sheet;
        self.screens = look.styles.screens();
        // Those that the elements have chosen, as CSS calls them.
        let tokens = page.own_tokens().into_iter().filter(|token| token.starts_with("font."));
        self.fonts
            .extend(tokens.map(|token| format!("--{}", token.replacen('.', "-", 1))));
        writing.html
    }

    /// What they share.
    #[must_use]
    pub fn finish(mut self) -> Rendered {
        Rendered {
            families: self.sheet.families().into_iter().chain(self.fonts).collect(),
            html: String::new(),
            script: script_of(&self.scripts),
            css: self.sheet.finish(self.screens),
            outside: self.outside.into_iter().map(str::to_owned).collect(),
            has_forms: self.has_forms,
            has_films: self.has_films,
            wanted: self.wanted.into_values().collect(),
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
    /// Whose values are shown: those of the entry that the page is about, or of one in a list, and of a row in one of its fields.
    scope: Scope<'a>,
    /// How many entries of a list, or rows of a field, came before the one that is shown. `None` outside of both.
    turn: Option<usize>,
    /// Whether the entry is one in a list.
    is_listed: bool,
    /// Whether it's a text in a field that is being written. Nobody changes that where the page is built.
    is_from_field: bool,
    /// Whether visitors don't get the section that is being written, where a page is built.
    is_section_hidden: bool,
    /// Which of the languages of the elements is closest to the page's.
    language: usize,
    /// Whether the next picture is fetched at once.
    at_once: bool,
    /// The icon before each point of the list that is being written.
    bullet: Option<Icon<'a>>,
    /// The accordion whose parts are being written.
    folds: Option<Folds<'a>>,
    /// Whether something had a picture behind it.
    has_behind: bool,
    has_films: bool,
    has_forms: bool,
    /// By their keys.
    wanted: BTreeMap<String, Wanted>,
    /// Whether what is written now is in a form. There's no form in a form.
    is_in_form: bool,
}

/// What was said for the elements around the one that is being written.
enum OfAround<'a> {
    Bullet(Option<Icon<'a>>),
    Folds(Option<Folds<'a>>),
}

/// An element with what its template needs to know about it.
#[derive(Clone, Copy)]
struct Subject<'a, 'p> {
    element: &'a Element,
    definition: &'a Definition,
    /// The id of the one it's in.
    parent: Option<BlockId>,
    /// Its settings, with the values of the entry in their places.
    props: &'p Map<String, Json>,
    /// What its plugin gives it.
    given: &'a Json,
    /// The one of a list in that whose turn it is.
    item: &'a Json,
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
            scope: Scope {
                entry: look.given.entry.as_ref(),
                row: look.given.row.as_ref(),
            },
            turn: None,
            is_listed: false,
            is_from_field: false,
            is_section_hidden: false,
            look,
            language: closest(look.language),
            at_once: look.first_at_once,
            bullet: None,
            folds: None,
            has_behind: false,
            has_films: false,
            has_forms: false,
            wanted: BTreeMap::new(),
            is_in_form: false,
        }
    }

    fn render(&mut self, element: &'a Element, parent: Option<BlockId>) {
        if element.ty == CSS {
            let pictures = self.look.pictures;
            if let Some(text) = element.css().filter(|_| element.is_known()) {
                self.sheet.of_page(text, &|id| pictures.address(id));
            }
            return;
        }
        if element.ty != SECTION {
            return self.write(element, parent);
        }
        let is_hidden = self.is_hidden_section(element);
        if is_hidden && !self.look.ids {
            return;
        }
        let around = std::mem::replace(&mut self.is_section_hidden, is_hidden);
        self.write(element, parent);
        self.is_section_hidden = around;
    }

    /// What the plugin of an element gives it, if that is known. It's asked for in any case.
    fn given_by_plugin(
        &mut self,
        element: &Element,
        definition: &'a Definition,
        props: &Map<String, Json>,
    ) -> Option<&'a Json> {
        let listed = self.listed().and_then(Values::listed);
        let about = match listed {
            Some(entry) => About::Listed(entry),
            None if self.look.of_site => About::Site,
            None => About::Page,
        };
        let is_example = self.look.from_plugins.or_examples;
        let wanted = Wanted::new(element, props, about, is_example);
        let given = self.look.from_plugins.of(&wanted, definition, self.language);
        self.wanted.entry(wanted.key.clone()).or_insert(wanted);
        given
    }

    /// The one of a list whose values are shown.
    fn listed(&self) -> Option<&'a Values> {
        self.scope.entry.filter(|_| self.is_listed)
    }

    /// Whether visitors don't get a section, because each list in it that can hide it is empty.
    fn is_hidden_section(&self, section: &Element) -> bool {
        let lists = section.hiding_lists();
        !lists.is_empty()
            && lists.into_iter().all(|list| match list.whole_field() {
                Some((field, true)) => self.scope.rows(field).is_empty(),
                Some((field, false)) => self.scope.formatted(field).is_none(),
                None => self.turn.is_some() || self.entries_of(list).is_empty(),
            })
    }

    /// What a list shows.
    fn entries_of(&self, list: &Element) -> &[Values] {
        let listed = list.list_key().and_then(|key| self.look.given.lists.get(&key));
        listed.map(|listed| listed.entries.as_slice()).unwrap_or_default()
    }

    fn write(&mut self, element: &'a Element, parent: Option<BlockId>) {
        match element.definition() {
            Some(definition) if definition.is_dead() => self.inside(element),
            Some(definition) => {
                let filled = element.filled(definition, self.scope, self.look.site);
                if !self.look.ids && (filled.is_empty || self.says_title_again(element)) {
                    return;
                }
                let given = match definition.given.is_empty() {
                    true => Some(&Json::Null),
                    false => self.given_by_plugin(element, definition, &filled.props),
                };
                // Without what it's given it would say something that isn't so.
                let Some(given) = given else {
                    return self.inside(element);
                };
                self.outside.extend(definition.outside.iter().map(String::as_str));
                let subject = Subject {
                    element,
                    definition,
                    props: &filled.props,
                    parent,
                    given,
                    item: &Json::Null,
                };
                let around = self.go_in(subject);
                self.nodes(&definition.template.0, subject);
                self.go_out(around);
            }
            // Of an element that the site doesn't have, visitors see what is inside.
            None => self.inside(element),
        }
    }

    /// What is said for all that is in an element and is another thing in one inside it. It's apart, and in a box, so that a deep
    /// page takes less of the stack.
    #[inline(never)]
    fn go_in(&mut self, subject: Subject<'a, '_>) -> Option<Box<OfAround<'a>>> {
        Some(Box::new(match subject.element.ty.as_str() {
            // A list in a list has its own points, or the usual ones.
            LIST => OfAround::Bullet(self.bullet.take()),
            // And an accordion in an accordion says itself how it opens.
            ACCORDION => {
                let icons = [self.icon("icon", subject), self.icon("icon-open", subject)];
                let folds = Folds::new(subject.props, self.key(subject.element), icons);
                OfAround::Folds(self.folds.replace(folds))
            }
            _ => return None,
        }))
    }

    /// Go on as if this element was being written, for something in it that is written alone.
    fn stand_in(&mut self, element: &'a Element) {
        let Some(definition) = element.definition() else {
            return;
        };
        let filled = element.filled(definition, self.scope, self.look.site);
        self.go_in(Subject {
            element,
            definition,
            props: &filled.props,
            parent: None,
            given: &Json::Null,
            item: &Json::Null,
        });
        if element.ty == LIST {
            let (style, look) = (&element.style, &self.look);
            let named = look.styles.look_of(style.get(style::NAMED), &element.ty);
            let said = Said {
                definition,
                style,
                named,
            };
            self.bullet = details::bullet(said, look);
        }
    }

    #[inline(never)]
    fn go_out(&mut self, around: Option<Box<OfAround<'a>>>) {
        match around.map(|around| *around) {
            Some(OfAround::Bullet(bullet)) => self.bullet = bullet,
            Some(OfAround::Folds(folds)) => self.folds = folds,
            None => {}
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
        self.look.ids && !self.is_from_field && matches!(self.turn, None | Some(0))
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
        let says = if self.look.ids && (hides || empty.is_empty()) {
            self.why_hidden(subject)
        } else {
            empty
        };
        let around = (self.scope, self.look.stop.take());
        self.is_listed = true;
        if entries.is_empty() {
            // Whoever builds still has to see what is in it.
            if self.look.ids {
                self.html.push_str("<ul><li class=\"inside\">");
                let entry = self.look.given.example.as_ref();
                (self.scope, self.turn) = (Scope { entry, row: None }, Some(0));
                self.inside(element);
                self.html.push_str("</li></ul>");
            }
            self.html.push_str("<p class=\"none\">");
            escape_all(says, &mut self.html);
            self.html.push_str("</p>");
        } else {
            self.html.push_str("<ul>");
            for (turn, entry) in entries.iter().enumerate() {
                let entry = Some(entry);
                (self.scope, self.turn) = (Scope { entry, row: None }, Some(turn));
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
        (self.turn, self.is_listed) = (None, false);
        (self.scope, self.look.stop) = around;
    }

    #[inline(never)]
    fn slides(&mut self, subject: Subject<'a, '_>) {
        let words = SlideWords {
            slide: self.own_words("slide", subject),
            back: self.own_words("back", subject),
            on: self.own_words("on", subject),
            halt: self.own_words("halt", subject),
        };
        self.sheet.extra(Extra::Carousel);
        turning::write_track(subject.props, &words, &mut self.html);
        self.inside(subject.element);
        self.html.push_str("</div>");
        let slides = self.look.ids.then(|| subject.element.children().count());
        turning::write_turns(subject.props, &words, slides, &mut self.html);
    }

    /// Whoever builds is told why visitors don't see what is here.
    fn why_hidden<'b>(&self, subject: Subject<'b, '_>) -> &'b str {
        let hides_section = subject.element.hides_section() && self.is_section_hidden;
        self.own_words(
            if hides_section {
                "list-section-hidden"
            } else {
                "list-hidden"
            },
            subject,
        )
    }

    /// The same where a field is to be shown that has nothing in it, or that nobody has chosen.
    fn no_field(&mut self, subject: Subject<'a, '_>) {
        let is_chosen = subject
            .element
            .whole_field()
            .is_some_and(|(field, _)| !field.is_empty());
        let says = if is_chosen {
            self.why_hidden(subject)
        } else {
            self.own_words("field-unchosen", subject)
        };
        self.html.push_str("<p class=\"none\">");
        escape_all(says, &mut self.html);
        self.html.push_str("</p>");
    }

    /// What is inside, once for each row of a list in a field.
    fn rows(&mut self, subject: Subject<'a, '_>) {
        let Subject { element, .. } = subject;
        let field = element.whole_field().map(|(field, _)| field).unwrap_or_default();
        let rows = self.scope.rows(field);
        let around = (self.scope, self.turn, self.look.stop);
        let tag = if subject.words("look") == "numbers" { "ol" } else { "ul" };
        if rows.is_empty() {
            // Whoever builds still has to see what is in it.
            let _ = write!(self.html, "<{tag}><li class=\"inside\">");
            let example = Scope {
                entry: self.look.given.example.as_ref(),
                row: self.scope.row,
            };
            self.scope.row = example.rows(field).first();
            self.turn = Some(self.turn.unwrap_or(0));
            self.inside(element);
            let _ = write!(self.html, "</li></{tag}>");
            (self.scope, self.turn, self.look.stop) = around;
            return self.no_field(subject);
        }
        self.look.stop = None;
        let _ = write!(self.html, "<{tag}>");
        for (index, row) in rows.iter().enumerate() {
            self.scope.row = Some(row);
            // Each has a number of its own, also in a list that is there several times itself.
            self.turn = Some(match around.1 {
                None | Some(0) => index,
                Some(turn) => turn * MOST_ROWS + index,
            });
            self.html.push_str(if self.is_chosen_here() {
                "<li class=\"inside\">"
            } else {
                "<li>"
            });
            self.inside(element);
            self.html.push_str("</li>");
        }
        let _ = write!(self.html, "</{tag}>");
        (self.scope, self.turn, self.look.stop) = around;
    }

    /// A text with formatting in a field, as the text of a page.
    fn formatted(&mut self, subject: Subject<'a, '_>) {
        let field = subject.element.whole_field().map(|(field, _)| field);
        let Some(page) = field.and_then(|field| self.scope.formatted(field)) else {
            return self.no_field(subject);
        };
        self.html.push_str("<div class=\"text is-written\">");
        let around = std::mem::replace(&mut self.is_from_field, true);
        for element in &page.root {
            self.render(element, None);
        }
        self.is_from_field = around;
        self.html.push_str("</div>");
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
            Around::Rows => self.rows(subject),
            Around::Formatted => self.formatted(subject),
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
            Around::Fold => {
                if let Some(folds) = &self.folds {
                    folds.write_heading(self.look.ids, subject.words("text"), subject.element.id, &mut self.html);
                }
            }
            Around::Counted => {
                if turning::write_number(subject.props, self.look.language, &mut self.html) {
                    self.sheet.extra(Extra::Counter);
                }
            }
            Around::Mapped => {
                let [show, from, none, needs_coordinates] =
                    ["show", "shows-from", "none", "needs-coordinates"].map(|name| self.own_words(name, subject));
                let words = MapWords {
                    show,
                    from,
                    none,
                    needs_coordinates,
                };
                self.outside
                    .extend(map::write(subject.props, &words, self.look.ids, &mut self.html));
            }
            Around::Slides => self.slides(subject),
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
            self.render(child, Some(element.id));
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
                Node::Each(name, each) => {
                    for item in subject.given[name].as_array().into_iter().flatten() {
                        self.nodes(each, Subject { item, ..subject });
                    }
                }
                Node::Tag(tag) => self.tag(tag, subject),
            }
        }
    }

    fn tag(&mut self, tag: &'a Tag, subject: Subject<'a, '_>) {
        let (name, is_form) = self.open(tag, subject);
        if !EMPTY.contains(&tag.name.as_str()) {
            let was_in_form = self.is_in_form;
            self.is_in_form |= is_form;
            self.nodes(&tag.inside, subject);
            self.is_in_form = was_in_form;
            self.html.push_str("</");
            self.html.push_str(&name);
            self.html.push('>');
        }
    }

    /// The tag itself. Gives its name, and whether it's a form that can be sent. It's apart from what is inside, so that a deep page
    /// takes less of the stack.
    #[inline(never)]
    fn open(&mut self, tag: &'a Tag, subject: Subject<'a, '_>) -> (String, bool) {
        let start = self.html.len() + 1;
        self.html.push('<');
        let is_form = tag.to.is_some() && !self.is_in_form;
        self.html.push_str(match tag.to {
            Some(_) if !is_form => "div",
            // Where somebody builds, everything is open, and a key or a press that belongs to a text closes nothing.
            _ if tag.is_root && self.look.ids && subject.element.ty == ACCORDION_ITEM => "div",
            _ => &tag.name,
        });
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
        let mut behind = None;
        if tag.is_root {
            let style = &subject.element.style;
            let named = self.look.styles.look_of(style.get(style::NAMED), &subject.element.ty);
            let said = Said {
                definition: subject.definition,
                style,
                named,
            };
            behind = self.behind(subject, said);
            if behind.is_some() {
                add("b-on", &mut classes);
            }
            if subject.definition.setting("picture").is_some() {
                details::reach(said, &mut self.sheet, &mut classes);
                if said.has("width") && self.is_drawing(subject) {
                    self.sheet.extra(Extra::Sized);
                    add("p-sized", &mut classes);
                }
                if said.has("imageHeight") {
                    self.sheet.extra(Extra::Sized);
                    add(
                        if said.has("ratio") { "p-high" } else { "p-high is-whole" },
                        &mut classes,
                    );
                }
            }
            if subject.element.ty == LIST {
                self.bullet = details::bullet(said, &self.look);
                if self.bullet.is_some() {
                    self.sheet.extra(Extra::Bullets);
                    add("l-own", &mut classes);
                }
            }
            self.sheet.style(subject.definition, style, named, &mut classes);
            self.sheet.motion(subject.definition, style, &mut classes);
            let pictures = self.look.pictures;
            let address_of = |id| pictures.address(id);
            self.sheet
                .written(style, subject.element.css(), &address_of, &mut classes);
            if let Some(entry) = self.grows(subject.element) {
                self.sheet.grow(entry, &mut classes);
            }
        }
        if !classes.is_empty() {
            // The class of the element, the ones in its template and the hashes of its style: nobody writes them freely. Their own names
            // have been looked through.
            let _ = write!(self.html, " class=\"{classes}\"");
        }
        for (name, value) in tag.attributes.iter().filter(|(name, _)| name != "class") {
            let text = self.attribute(value, subject);
            // One that turned out to say nothing isn't there. One that never says anything is.
            if value.is_empty() || !text.is_empty() {
                let _ = write!(self.html, " {name}=\"{text}\"");
            }
        }
        let sends = tag.to.as_deref().filter(|_| is_form).zip(self.look.sends_from);
        if let Some((to, from)) = sends {
            // The names of the pack and the address are only letters, digits and hyphens.
            let pack = subject.element.ty.split('/').next().unwrap_or_default();
            let _ = write!(
                self.html,
                " method=\"post\" action=\"/p/{pack}/{to}\"><input type=\"hidden\" name=\"_from\" value=\""
            );
            escape_all(from, &mut self.html);
            if let Some(listed) = self.listed().and_then(Values::listed) {
                let _ = write!(self.html, "/{}", listed.id);
            }
            let _ = write!(self.html, "/{}\"", subject.element.id);
            self.has_forms = true;
        }
        if let Some(folds) = self
            .folds
            .as_mut()
            .filter(|_| tag.is_root && subject.element.ty == ACCORDION_ITEM)
        {
            folds.write_state(self.look.ids, &mut self.html);
        }
        // A list without its usual points is no list for some screen readers, unless it says so.
        let has_bullets = tag.is_root && self.bullet.is_some();
        if has_bullets && subject.element.ty == LIST {
            self.html.push_str(" role=\"list\"");
        }
        self.html.push('>');
        self.html.push_str(&behind.unwrap_or_default());
        if let Some(icon) = self
            .bullet
            .as_ref()
            .filter(|_| has_bullets && subject.element.ty == LIST_ITEM)
        {
            self.html
                .push_str(&icon.html(&format!("i-{}", subject.element.id), "icon"));
        }
        (name, is_form)
    }

    /// Whether its picture is a drawing.
    fn is_drawing(&self, subject: Subject<'a, '_>) -> bool {
        let file = subject.picture().and_then(|placed| self.look.pictures.file(placed.id));
        file.is_some_and(|file| file.copies.iter().any(|copy| copy.kind == CopyKind::Drawing))
    }

    /// What is behind what is inside it, as HTML.
    fn behind(&mut self, subject: Subject<'a, '_>, said: Said<'a>) -> Option<String> {
        let place = Place {
            said,
            at_once: self.at_once && !self.has_behind,
            key: &self.key(subject.element),
            words: ["behind-show", "behind-from"].map(|name| WORDS[self.language].get(name).unwrap_or_default()),
        };
        let behind = place.behind(&self.look, &mut self.sheet)?;
        self.has_behind = true;
        self.outside.extend(behind.outside);
        self.has_films |= behind.is_own && !self.look.ids;
        Some(behind.html)
    }

    /// The entry whose picture this is, when it grows into the one on another page.
    fn grows(&self, element: &Element) -> Option<Id> {
        if !self.look.grows || !element.shows_entry_picture() {
            return None;
        }
        self.scope.entry.and_then(Values::listed).map(|entry| entry.id)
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
                Piece::Put(Put::Given(name)) => escape_all(subject.given[name].as_str().unwrap_or_default(), &mut text),
                Piece::Put(Put::Item(name)) => escape_all(subject.item[name].as_str().unwrap_or_default(), &mut text),
                Piece::Put(Put::Id) => text.push_str(subject.element.id.as_str()),
                Piece::Put(Put::ParentId) => text.push_str(subject.parent.as_ref().map_or("", BlockId::as_str)),
                Piece::Put(Put::Site(name)) => text.push_str(subject.video(name).map_or("", Video::site)),
                Piece::Put(Put::SiteName) => escape_all(&self.look.site.name, &mut text),
                Piece::Put(Put::SiteHome) => escape_all(self.look.site.home(), &mut text),
                // Reading the template refuses these here.
                Piece::Put(Put::Inside | Put::Around(_) | Put::Symbol(_) | Put::Picture(_)) => {}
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
            Put::Given(name) => escape_all(subject.given[name].as_str().unwrap_or_default(), &mut self.html),
            Put::Item(name) => escape_all(subject.item[name].as_str().unwrap_or_default(), &mut self.html),
            Put::Picture(of) => {
                if let Some(id) = self.pictured(of, subject) {
                    let placed = Placed {
                        id,
                        description: "",
                        decorative: true,
                        caption: "",
                        wide: false,
                    };
                    // Small, and beside the words that say what it is. The same can be there many times, and none of them moves.
                    let look = Look {
                        pictures: &self.look.from_plugins.pictures,
                        sizes: ["12rem"; 2],
                        stop: None,
                        ..self.look
                    };
                    self.html.push_str(&picture_html(&placed, &look, "", Fetch::WithPage));
                }
            }
            Put::Cover(_) | Put::SiteHome | Put::Id | Put::ParentId => {}
            Put::SiteName => escape_all(&self.look.site.name, &mut self.html),
            Put::Setting(name) => self.setting(name, subject),
        }
    }

    /// What a setting says. It's apart from [`put`](Self::put), which a deep page goes through once for each level, so that such a
    /// page takes less of the stack. The same goes for [`slides`](Self::slides).
    #[inline(never)]
    fn setting(&mut self, name: &str, subject: Subject<'a, '_>) {
        match subject.definition.setting(name).map(|setting| &setting.kind) {
            Some(Kind::RichText) => {
                if let Ok(text) = Text::from_props(subject.props) {
                    // The title of an entry in a list leads to it, and that of one in a field.
                    let listed = self.listed().and_then(Values::link);
                    let listed = listed.filter(|_| subject.element.shows_title());
                    let row = self.scope.row.and_then(Values::row_link);
                    let link = listed.or(row.filter(|_| subject.element.shows_row_title()));
                    if let Some(link) = link {
                        self.html.push_str("<a class=\"goes\" href=\"");
                        escape_all(link, &mut self.html);
                        self.html.push_str("\">");
                    }
                    // Where a page is built, the words are apart from the icon before them.
                    let is_apart = self.look.ids && self.bullet.is_some() && subject.element.ty == LIST_ITEM;
                    self.html.push_str(if is_apart { "<span data-words>" } else { "" });
                    write_text(&text, &mut self.html);
                    self.html.push_str(if is_apart { "</span>" } else { "" });
                    if link.is_some() {
                        self.html.push_str("</a>");
                    }
                }
            }
            Some(Kind::Image) => {
                let key = self.key(subject.element);
                let is_slow = motion::is_slow(subject.definition, &subject.element.style);
                if is_slow {
                    self.html.push_str("<div class=\"m-frame\">");
                }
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
                        let style = &subject.element.style;
                        let named = self.look.styles.look_of(style.get(style::NAMED), &subject.element.ty);
                        let usual = self.look.sizes[usize::from(placed.wide)];
                        let sizes = details::sizes(
                            Said {
                                definition: subject.definition,
                                style,
                                named,
                            },
                            usual,
                            self.look.styles.screens(),
                        );
                        let look = Look {
                            sizes: [sizes.as_deref().unwrap_or(usual); 2],
                            ..self.look
                        };
                        self.html.push_str(&picture_html(&placed, &look, &key, fetch));
                        self.at_once &= self.look.pictures.file(placed.id).is_none();
                    }
                    None => {}
                }
                if is_slow {
                    self.html.push_str("</div>");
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

    /// A picture that the element is given, if it has a file that can be shown.
    fn pictured(&self, of: &Of, subject: Subject<'_, '_>) -> Option<Id> {
        let id = match of {
            Of::Given(name) => &subject.given[name],
            Of::Item(name) => &subject.item[name],
        };
        let id = id.as_str()?.parse().ok()?;
        self.look.from_plugins.pictures.file(id).map(|_| id)
    }

    fn holds(&self, when: &When, subject: Subject<'_, '_>) -> bool {
        let is_so = match &when.what {
            Test::Is(name, choice) => subject.words(name) == choice,
            Test::Given(name) => says(&subject.given[name]),
            Test::Item(name) => says(&subject.item[name]),
            Test::Pictured(of) => self.pictured(of, subject).is_some(),
            Test::Drawn(name) => self.icon(name, subject).is_some(),
            Test::File => {
                let placed = subject.picture();
                placed.is_some_and(|placed| self.look.pictures.file(placed.id).is_some())
            }
            Test::Any(Around::Slides | Around::Counted | Around::Mapped | Around::Fold) => true,
            Test::Any(Around::Content) => self.look.ids || self.look.given.content.is_some(),
            Test::Any(Around::Languages) => self.look.ids || !self.look.given.languages.is_empty(),
            Test::Any(Around::Rows) => {
                let field = subject.element.whole_field();
                self.is_chosen_here() || field.is_some_and(|(field, _)| !self.scope.rows(field).is_empty())
            }
            Test::Any(Around::Formatted) => {
                let field = subject.element.whole_field();
                self.is_chosen_here() || field.is_some_and(|(field, _)| self.scope.formatted(field).is_some())
            }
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
                Some(Kind::Number { .. } | Kind::Amount { .. }) => subject.value(name).is_number(),
                _ => !subject.words(name).is_empty(),
            },
        };
        is_so != when.not
    }
}

/// Whether something that an element is given says anything.
fn says(value: &Json) -> bool {
    match value {
        Json::Bool(is_so) => *is_so,
        Json::String(text) => !text.trim().is_empty(),
        Json::Array(list) => !list.is_empty(),
        _ => false,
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
