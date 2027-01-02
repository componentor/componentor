//! What an element looks like as HTML: tags with places for its settings (record 0005, decision 13).
//!
//! ```html
//! <a class="{% if look is quiet %}is-quiet{% end %}" href="{{ link }}">{{ icon }}<span>{{ text }}</span></a>
//! ```
//!
//! | | |
//! |---|---|
//! | `{{ text }}` | A setting. What it says is always escaped. |
//! | `{{ inside }}` | The elements inside this one. |
//! | `{{ entries }}` | The same, once for each entry that the element lists. |
//! | `{{ rows }}`, `{{ formatted }}` | The same, once for each row of a list in a field, and a text with formatting in one. |
//! | `{{ content }}`, `{{ languages }}` | The content that a template is around, and the links to it in other languages. |
//! | `{{ t.show }}` | One of the element's own texts, in the language of the page. |
//! | `{{ symbol.play }}` | An icon that always is the same. |
//! | `{{ site.name }}`, `{{ site.home }}` | What the site is called, and the address of its front page. |
//! | `{{ menu }}` | A menu of the site, with its links. |
//! | `{{ video.cover }}`, `{{ video.site }}` | What is in its frame until somebody presses it, and the site it plays from. |
//! | `{% if caption %}…{% else %}…{% end %}` | Only when the setting says something. `{% if not … %}` too. |
//! | `{% if look is quiet %}` | Only with that choice. |
//! | `{% if content %}` | Only when there is any. The same with `entries`, `rows`, `formatted` and `languages`. |
//! | `{% if picture.file %}` | Only when the picture is there, and not in the trash. |
//! | `{% if icon.drawn %}` | Only when the icon is there. One of the site's own can be deleted. |
//! | `{{ given.title }}`, `{% if given.title %}` | What the element is [given](super::given) when somebody opens the page. |
//! | `{{ given.picture }}`, `{% if given.picture %}` | The same for one of the site's pictures. It's small, and there only when it isn't in the trash. |
//! | `{% each given.items %}{{ item.title }}{% end %}` | Once for each in a list that it's given. |
//! | `{{ element.id }}`, `{{ parent.id }}` | In the `name` of a field: the id of this element, or of the one it's in. |
//!
//! `<form to="send">` sends what somebody fills in to `/p/<plugin>/send`, an address of the plugin that the element is from.
//! A field can never be hidden, and never ask for a password or a card.
//!
//! A template is read once, into tags and places, and is refused when it has something that isn't in the lists below. So
//! what comes out is safe whoever wrote it: a script, a handler such as `onclick`, a style of its own or an address that
//! nobody checked can't even be written.

use super::given::{Gift, Gifts};
use super::{Kind, Setting};

/// The tags that a template can have.
const TAGS: &[&str] = &[
    "a",
    "blockquote",
    "button",
    "details",
    "div",
    "em",
    "fieldset",
    "figcaption",
    "figure",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hr",
    "iframe",
    "input",
    "label",
    "legend",
    "li",
    "nav",
    "ol",
    "option",
    "p",
    "section",
    "select",
    "small",
    "span",
    "strong",
    "summary",
    "textarea",
    "ul",
];
/// Those that have no end.
pub(crate) const EMPTY: &[&str] = &["hr", "input"];
/// The kinds of fields. Never one that nobody sees, a password or a file.
const FIELDS: &[&str] = &[
    "checkbox", "date", "email", "number", "radio", "search", "tel", "text", "time", "url",
];
/// What a field can say about itself, besides its name and its value. The template says it, and nobody else.
const OF_FIELDS: &[&str] = &[
    "autocomplete",
    "checked",
    "inputmode",
    "max",
    "maxlength",
    "min",
    "required",
    "rows",
    "step",
];
/// The attributes that say only what the template says.
const FIXED: &[&str] = &[
    "allow",
    "allowfullscreen",
    "aria-hidden",
    "class",
    "loading",
    "referrerpolicy",
    "role",
    "sandbox",
    "scrolling",
];
/// What a frame may do. It may never leave its place, such as by sending the whole window somewhere else.
const FRAME_MAY: &[&str] = &["allow-forms", "allow-popups", "allow-same-origin", "allow-scripts"];
/// The attributes that people read or hear.
const SPOKEN: &[&str] = &["aria-label", "title"];

/// A template that has been read.
#[derive(Debug)]
pub(crate) struct Template(pub Vec<Node>);

#[derive(Debug)]
pub(crate) enum Node {
    /// Text of the template's own, escaped already.
    Text(String),
    /// Something in its place.
    Put(Put),
    If(When, Vec<Self>, Vec<Self>),
    /// Once for each in this list that the element is given.
    Each(String, Vec<Self>),
    Tag(Tag),
}

#[derive(Debug)]
pub(crate) struct Tag {
    pub name: String,
    /// The setting with the number after the name: `h` and `level`.
    pub number: Option<String>,
    pub attributes: Vec<(String, Vec<Piece>)>,
    pub inside: Vec<Node>,
    /// The address of the plugin's own that a form goes to.
    pub to: Option<String>,
    /// Whether it's the outermost one, which gets the element's own class.
    pub is_root: bool,
}

/// A part of the value of an attribute.
#[derive(Debug)]
pub(crate) enum Piece {
    Text(String),
    Put(Put),
    If(When, Vec<Self>, Vec<Self>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Put {
    Setting(String),
    Inside,
    /// What is around the page.
    Around(Around),
    Words(String),
    Symbol(String),
    Cover(String),
    Site(String),
    Given(String),
    /// Of the one in the list whose turn it is.
    Item(String),
    /// A picture that the element is given.
    Picture(Of),
    /// The id of the element, or of the one it's in.
    Id,
    ParentId,
    /// What the site is called.
    SiteName,
    /// The address of its front page.
    SiteHome,
}

/// Where something is that an element is given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Of {
    Given(String),
    /// Of the one in the list whose turn it is.
    Item(String),
}

/// What an element shows that isn't on the page itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Around {
    /// The entries of its list.
    Entries,
    /// What is inside, once for each row of a list in a field.
    Rows,
    /// A text with formatting in a field.
    Formatted,
    /// The content that a template is around.
    Content,
    /// The other languages of the entry.
    Languages,
    /// What is inside, as slides with buttons to turn them.
    Slides,
    /// A number that counts, with what is before and after it.
    Counted,
    /// A map of another website.
    Mapped,
    /// The heading that somebody opens a part of an accordion with.
    Fold,
}

impl Around {
    fn find(name: &str) -> Option<Self> {
        Some(match name {
            "entries" => Self::Entries,
            "rows" => Self::Rows,
            "formatted" => Self::Formatted,
            "content" => Self::Content,
            "languages" => Self::Languages,
            "slides" => Self::Slides,
            "counted" => Self::Counted,
            "mapped" => Self::Mapped,
            "fold" => Self::Fold,
            _ => return None,
        })
    }
}

#[derive(Debug)]
pub(crate) struct When {
    pub not: bool,
    pub what: Test,
}

#[derive(Debug)]
pub(crate) enum Test {
    Says(String),
    Given(String),
    Item(String),
    Is(String, String),
    /// Whether the picture has a file that can be shown.
    File,
    /// The same for one that the element is given.
    Pictured(Of),
    /// Whether there is any of it.
    Any(Around),
    /// Whether an icon can be drawn.
    Drawn(String),
}

impl Template {
    /// Read a template for an element with these settings, which is given this.
    pub fn read(source: &str, settings: &[Setting], given: &Gifts) -> Result<Self, String> {
        let mut reading = Reading {
            rest: source.trim(),
            settings,
            given,
            item: None,
        };
        let nodes = reading.nodes(true)?;
        if reading.rest.is_empty() {
            Ok(Self(nodes))
        } else {
            Err(format!("it goes on after its end: {:?}", start(reading.rest)))
        }
    }

    /// Whether visitors can fill something in, or send it.
    pub fn has_fields(&self) -> bool {
        fn has(nodes: &[Node]) -> bool {
            nodes.iter().any(|node| match node {
                Node::Text(_) | Node::Put(_) => false,
                Node::If(_, one, other) => has(one) || has(other),
                Node::Each(_, each) => has(each),
                Node::Tag(tag) => {
                    ["form", "input", "select", "textarea"].contains(&tag.name.as_str()) || has(&tag.inside)
                }
            })
        }
        has(&self.0)
    }

    /// The addresses that its forms go to.
    pub fn forms(&self) -> Vec<&str> {
        fn find<'a>(nodes: &'a [Node], found: &mut Vec<&'a str>) {
            for node in nodes {
                match node {
                    Node::Text(_) | Node::Put(_) => {}
                    Node::If(_, one, other) => [one, other].into_iter().for_each(|list| find(list, found)),
                    Node::Each(_, each) => find(each, found),
                    Node::Tag(tag) => {
                        found.extend(tag.to.as_deref());
                        find(&tag.inside, found);
                    }
                }
            }
        }
        let mut found = Vec::new();
        find(&self.0, &mut found);
        found
    }

    /// The names of the texts and icons that it uses, for the check of an element.
    pub fn puts(&self) -> Vec<&Put> {
        fn nodes<'a>(list: &'a [Node], found: &mut Vec<&'a Put>) {
            for node in list {
                match node {
                    Node::Text(_) => {}
                    Node::Put(put) => found.push(put),
                    Node::If(_, one, other) => [one, other].into_iter().for_each(|list| nodes(list, found)),
                    Node::Each(_, each) => nodes(each, found),
                    Node::Tag(tag) => {
                        tag.attributes.iter().for_each(|(_, value)| pieces(value, found));
                        nodes(&tag.inside, found);
                    }
                }
            }
        }
        fn pieces<'a>(list: &'a [Piece], found: &mut Vec<&'a Put>) {
            for piece in list {
                match piece {
                    Piece::Text(_) => {}
                    Piece::Put(put) => found.push(put),
                    Piece::If(_, one, other) => [one, other].into_iter().for_each(|list| pieces(list, found)),
                }
            }
        }
        let mut found = Vec::new();
        nodes(&self.0, &mut found);
        found
    }
}

/// The beginning of what is left, for a message.
fn start(text: &str) -> String {
    text.chars().take(30).collect()
}

struct Reading<'a> {
    rest: &'a str,
    settings: &'a [Setting],
    given: &'a Gifts,
    /// What each one has, inside a list.
    item: Option<&'a Gifts>,
}

impl<'a> Reading<'a> {
    fn takes(&mut self, start: &str) -> bool {
        let rest = self.rest.strip_prefix(start);
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }

    fn needs(&mut self, start_of: &str) -> Result<(), String> {
        if self.takes(start_of) {
            Ok(())
        } else {
            Err(format!("{start_of:?} is missing before {:?}", start(self.rest)))
        }
    }

    /// Everything up to `end`, which goes too.
    fn until(&mut self, end: &str) -> Result<&'a str, String> {
        let (before, after) = self
            .rest
            .split_once(end)
            .ok_or_else(|| format!("{end:?} is missing after {:?}", start(self.rest)))?;
        self.rest = after;
        Ok(before)
    }

    fn nodes(&mut self, is_root: bool) -> Result<Vec<Node>, String> {
        let mut found = Vec::new();
        while !self.rest.is_empty() && !self.is_at_end() {
            if self.takes("{{") {
                let put = self.put()?;
                if is_root {
                    return Err("everything is in one tag".into());
                }
                self.check_in_text(&put)?;
                found.push(Node::Put(put));
            } else if self.takes("{% if ") {
                let when = self.when()?;
                let one = self.nodes(is_root)?;
                let other = if self.takes("{% else %}") {
                    self.nodes(is_root)?
                } else {
                    Vec::new()
                };
                self.needs("{% end %}")?;
                found.push(Node::If(when, one, other));
            } else if self.takes("{% each given.") {
                let name = self.until("%}")?.trim();
                let Some(Gift::List(item)) = self.given.get(name).filter(|_| self.item.is_none()) else {
                    return Err(format!("`{name}` isn't a list that can be here"));
                };
                self.item = Some(item);
                let each = self.nodes(false)?;
                self.item = None;
                self.needs("{% end %}")?;
                if is_root {
                    return Err("everything is in one tag".into());
                }
                found.push(Node::Each(name.to_owned(), each));
            } else if self.rest.starts_with('<') {
                found.push(Node::Tag(self.tag(is_root)?));
            } else {
                let end = self.rest.find(['<', '{']).unwrap_or(self.rest.len());
                // A brace alone is no text either: it's a mistake.
                if end == 0 || is_root || self.rest[..end].contains(['>', '&', '}']) {
                    return Err(format!("{:?} can't be here", start(self.rest)));
                }
                found.push(Node::Text(self.rest[..end].to_owned()));
                self.rest = &self.rest[end..];
            }
        }
        if is_root && found.len() != 1 {
            return Err("it needs one tag around everything".into());
        }
        Ok(found)
    }

    fn is_at_end(&self) -> bool {
        ["</", "{% else %}", "{% end %}"]
            .iter()
            .any(|end| self.rest.starts_with(end))
    }

    /// A tag, from its `<` to the end of what it closes with.
    fn tag(&mut self, is_root: bool) -> Result<Tag, String> {
        self.needs("<")?;
        let end = self
            .rest
            .find(|letter: char| !letter.is_ascii_alphanumeric())
            .unwrap_or(self.rest.len());
        let name = self.rest[..end].to_owned();
        self.rest = &self.rest[end..];
        let number = if self.takes("{{") {
            let Put::Setting(number) = self.put()? else {
                return Err("only a setting can be the number of a heading".into());
            };
            let is_level = matches!(self.kind(&number)?, Kind::Number { min, max } if *min >= 1 && *max <= 6);
            if name != "h" || !is_level {
                return Err("only `h` can have a number after it, from 1 to 6".into());
            }
            Some(number)
        } else if TAGS.contains(&name.as_str()) {
            None
        } else {
            return Err(format!("the tag <{name}> can't be in a template"));
        };
        let mut attributes: Vec<(String, Vec<Piece>)> = Vec::new();
        let mut to = None;
        while self.takes(" ") {
            let attribute = self.until("=\"")?.to_owned();
            if attributes.iter().any(|(other, _)| *other == attribute) {
                return Err(format!("`{attribute}` is there twice"));
            }
            let value = self.pieces()?;
            self.needs("\"")?;
            if name == "form" && attribute == "to" {
                let [Piece::Text(address)] = value.as_slice() else {
                    return Err("`to` of a <form> is the name of an address of the plugin".into());
                };
                to = Some(address.clone()).filter(|address| is_address(address));
                continue;
            }
            self.check_attribute(&name, &attribute, &value)?;
            attributes.push((attribute, value));
        }
        self.needs(">")?;
        let has = |name: &str| attributes.iter().any(|(attribute, _)| attribute == name);
        if name == "iframe" && !(has("sandbox") && has("title") && has("srcdoc")) {
            return Err("an <iframe> needs `srcdoc`, `title` and `sandbox`".into());
        }
        if (name == "form") != to.is_some() {
            return Err("a <form> needs `to`, with the name of an address of the plugin".into());
        }
        if name == "input" && !(has("type") && has("name")) {
            return Err("an <input> needs `type` and `name`".into());
        }
        let mut inside = Vec::new();
        if !EMPTY.contains(&name.as_str()) {
            inside = self.nodes(false)?;
            self.needs("</")?;
            self.needs(&name)?;
            if let Some(number) = &number {
                self.needs("{{")?;
                if self.put()? != Put::Setting(number.clone()) {
                    return Err("a heading ends with the number that it starts with".into());
                }
            }
            self.needs(">")?;
        }
        Ok(Tag {
            name,
            number,
            attributes,
            inside,
            to,
            is_root,
        })
    }

    fn pieces(&mut self) -> Result<Vec<Piece>, String> {
        let mut found = Vec::new();
        while !self.rest.starts_with('"') && !self.is_at_end() {
            if self.takes("{{") {
                found.push(Piece::Put(self.put()?));
            } else if self.takes("{% if ") {
                let when = self.when()?;
                let one = self.pieces()?;
                let other = if self.takes("{% else %}") {
                    self.pieces()?
                } else {
                    Vec::new()
                };
                self.needs("{% end %}")?;
                found.push(Piece::If(when, one, other));
            } else {
                let end = self.rest.find(['"', '{']).unwrap_or(0);
                if end == 0 || self.rest[..end].contains(['<', '>', '&', '}', '\'']) {
                    return Err(format!("{:?} can't be in an attribute", start(self.rest)));
                }
                found.push(Piece::Text(self.rest[..end].to_owned()));
                self.rest = &self.rest[end..];
            }
        }
        Ok(found)
    }

    /// What isn't on the page itself, unless the element has a setting that is called the same.
    fn around(&self, name: &str) -> Option<Around> {
        let is_setting = self.settings.iter().any(|setting| setting.name == name);
        Around::find(name).filter(|_| !is_setting)
    }

    /// What is between `{{` and `}}`.
    fn put(&mut self) -> Result<Put, String> {
        let name = self.until("}}")?.trim();
        Ok(match name.split_once('.') {
            None if name == "inside" => Put::Inside,
            None => {
                if let Some(around) = self.around(name) {
                    return Ok(Put::Around(around));
                }
                self.kind(name)?;
                Put::Setting(name.to_owned())
            }
            Some(("t", name)) => Put::Words(name.to_owned()),
            Some((from @ ("given" | "item"), name)) => {
                let (of, gift) = self.of(from, name)?;
                match (of, gift) {
                    (of, Gift::Picture) => Put::Picture(of),
                    (Of::Given(name), _) => Put::Given(name),
                    (Of::Item(name), _) => Put::Item(name),
                }
            }
            Some(("element", "id")) => Put::Id,
            Some(("parent", "id")) => Put::ParentId,
            Some(("symbol", name)) => {
                if crate::icons::find(name).is_none() {
                    return Err(format!("there's no icon {name:?}"));
                }
                Put::Symbol(name.to_owned())
            }
            Some(("site", "name")) => Put::SiteName,
            Some(("site", "home")) => Put::SiteHome,
            Some((name, what)) => {
                let is_video = matches!(self.kind(name)?, Kind::Video);
                match what {
                    "cover" if is_video => Put::Cover(name.to_owned()),
                    "site" if is_video => Put::Site(name.to_owned()),
                    _ => return Err(format!("`{name}` has no `{what}`")),
                }
            }
        })
    }

    /// What is between `{% if` and `%}`.
    fn when(&mut self) -> Result<When, String> {
        let all = self.until("%}")?.trim();
        let (not, test) = all.strip_prefix("not ").map_or((false, all), |test| (true, test));
        let what = if let Some((name, choice)) = test.split_once(" is ") {
            match self.kind(name)? {
                Kind::Select(choices) if choices.iter().any(|one| one == choice) => {}
                _ => return Err(format!("`{name}` can't be `{choice}`")),
            }
            Test::Is(name.to_owned(), choice.to_owned())
        } else if let Some(name) = test.strip_suffix(".file") {
            if !matches!(self.kind(name)?, Kind::Image) {
                return Err(format!("`{name}` is no picture"));
            }
            Test::File
        } else if let Some((from @ ("given" | "item"), name)) = test.split_once('.') {
            match self.of(from, name)? {
                (of, Gift::Picture) => Test::Pictured(of),
                (Of::Given(name), _) => Test::Given(name),
                (Of::Item(name), _) => Test::Item(name),
            }
        } else if let Some(around) = self.around(test) {
            Test::Any(around)
        } else if let Some(name) = test.strip_suffix(".drawn") {
            if !matches!(self.kind(name)?, Kind::Icon) {
                return Err(format!("`{name}` is no icon"));
            }
            Test::Drawn(name.to_owned())
        } else {
            self.kind(test)?;
            Test::Says(test.to_owned())
        };
        Ok(When { not, what })
    }

    fn kind(&self, name: &str) -> Result<&Kind, String> {
        let setting = self.settings.iter().find(|setting| setting.name == name);
        setting
            .map(|setting| &setting.kind)
            .ok_or_else(|| format!("the element has no setting `{name}`"))
    }

    /// Something that the element is given here, and what it is.
    fn of(&self, from: &str, name: &str) -> Result<(Of, &'a Gift), String> {
        let (all, of) = match from {
            "item" => (self.item, Of::Item(name.to_owned())),
            _ => (Some(self.given), Of::Given(name.to_owned())),
        };
        let gift = all.and_then(|all| all.get(name));
        Ok((
            of,
            gift.ok_or_else(|| format!("the element isn't given `{name}` here"))?,
        ))
    }

    fn gift(&self, put: &Put) -> Option<&Gift> {
        match put {
            Put::Given(name) => self.given.get(name),
            Put::Item(name) => self.item?.get(name),
            _ => None,
        }
    }

    fn check_in_text(&self, put: &Put) -> Result<(), String> {
        match put {
            Put::Setting(name) => match self.kind(name)? {
                Kind::RichText | Kind::Text { .. } | Kind::Image | Kind::Icon | Kind::Menu => Ok(()),
                _ => Err(format!("`{name}` is nothing to show")),
            },
            Put::Given(_) | Put::Item(_) if matches!(self.gift(put), Some(Gift::Text)) => Ok(()),
            Put::Cover(_) | Put::SiteHome | Put::Given(_) | Put::Item(_) | Put::Id | Put::ParentId => {
                Err("only words can be shown here".into())
            }
            Put::Inside
            | Put::Around(_)
            | Put::Words(_)
            | Put::Symbol(_)
            | Put::Site(_)
            | Put::SiteName
            | Put::Picture(_) => Ok(()),
        }
    }

    fn check_attribute(&self, tag: &str, name: &str, value: &[Piece]) -> Result<(), String> {
        /// Whether everything that is put in is something that `may` be.
        fn only(value: &[Piece], may: &dyn Fn(&Put) -> bool) -> bool {
            value.iter().all(|piece| match piece {
                Piece::Text(_) => true,
                Piece::Put(put) => may(put),
                Piece::If(_, one, other) => only(one, may) && only(other, may),
            })
        }
        let kind_of = |put: &Put| match put {
            Put::Setting(name) => self.kind(name).ok(),
            _ => None,
        };
        let is_text = |put: &Put| {
            matches!(put, Put::Words(_) | Put::Site(_) | Put::SiteName)
                || matches!(kind_of(put), Some(Kind::Text { .. }))
                || matches!(self.gift(put), Some(Gift::Text))
        };
        let is_right = match (tag, name) {
            // An address is always one whole setting that was checked as one.
            ("a", "href") => {
                let is_link = |put: &Put| {
                    *put == Put::SiteHome
                        || matches!(kind_of(put), Some(Kind::Link))
                        || matches!(self.gift(put), Some(Gift::Link))
                };
                matches!(value, [Piece::Put(put)] if is_link(put))
            }
            ("input", "type") => {
                let fits = |text: &str| FIELDS.contains(&text);
                all_texts(value, &fits)
            }
            ("button", "type") => matches!(value, [Piece::Text(text)] if text == "submit"),
            // Which of the buttons of a form somebody presses, and whether what they have typed is checked first.
            ("button", "formnovalidate") => only(value, &|_| false),
            ("option", "selected") | ("details", "open") => only(value, &|_| false),
            // A name that begins with _ is the site's own.
            ("input" | "textarea" | "select" | "button", "name") => match value {
                [Piece::Put(Put::Id | Put::ParentId)] => true,
                [Piece::Text(name)] => is_address(name),
                _ => false,
            },
            ("input" | "option" | "button", "value") => only(value, &is_text),
            ("input" | "textarea", "placeholder") => only(value, &is_text),
            // What a browser fills in by itself must be something that whoever fills in the form can see is asked for.
            ("input" | "textarea" | "select", "autocomplete") => all_texts(value, &|text| {
                ["cc-", "password", "one-time"].iter().all(|no| !text.contains(no))
            }),
            ("input" | "textarea" | "select", name) if OF_FIELDS.contains(&name) => only(value, &|_| false),
            // Only out of the way of the keyboard, never in front of others.
            ("input", "tabindex") => matches!(value, [Piece::Text(text)] if text == "-1"),
            ("iframe", "srcdoc") => matches!(value, [Piece::Put(Put::Cover(_))]),
            ("iframe", "sandbox") => match value {
                [] => true,
                [Piece::Text(all)] => all.split(' ').all(|one| FRAME_MAY.contains(&one)),
                _ => false,
            },
            (_, name) if FIXED.contains(&name) => only(value, &|_| false),
            (_, name) if SPOKEN.contains(&name) => only(value, &is_text),
            _ => return Err(format!("`{name}` can't be on <{tag}>")),
        };
        if is_right {
            Ok(())
        } else {
            Err(format!("`{name}` of <{tag}> can't say that"))
        }
    }
}

/// Whether this can be the name of an address of a plugin, or of a field.
fn is_address(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name.starts_with(|first: char| first.is_ascii_lowercase())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// Whether a value is always one whole text that `fits`, whatever is chosen.
fn all_texts(value: &[Piece], fits: &dyn Fn(&str) -> bool) -> bool {
    match value {
        [Piece::Text(text)] => fits(text),
        [Piece::If(_, one, other)] => all_texts(one, fits) && all_texts(other, fits),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn given() -> Gifts {
        let item = Gifts::from([
            ("title".into(), Gift::Text),
            ("to".into(), Gift::Link),
            ("shot".into(), Gift::Picture),
        ]);
        Gifts::from([
            ("total".into(), Gift::Text),
            ("shot".into(), Gift::Picture),
            ("items".into(), Gift::List(item)),
        ])
    }

    fn settings() -> Vec<Setting> {
        let kinds = [
            ("text", Kind::RichText),
            ("title", Kind::Text { most: 100 }),
            ("level", Kind::Number { min: 1, max: 6 }),
            ("speed", Kind::Number { min: 0, max: 9 }),
            ("link", Kind::Link),
            ("look", Kind::Select(vec!["main".into(), "quiet".into()])),
            ("video", Kind::Video),
            ("picture", Kind::Image),
        ];
        kinds
            .into_iter()
            .map(|(name, kind)| Setting {
                name: name.into(),
                kind,
                required: false,
                since: None,
            })
            .collect()
    }

    #[test]
    fn a_template_can_say_what_elements_need() {
        for good in [
            "<p>{{ text }}</p>",
            "<h{{ level }}>{{ text }}</h{{ level }}>",
            "<hr>",
            "<a class=\"x {% if look is quiet %}y{% else %}z{% end %}\" href=\"{{ link }}\">{{ t.show }} or {{ title }}</a>",
            "{% if picture %}<figure>{{ picture }}{% if not picture.file %}<p>gone</p>{% end %}</figure>{% end %}",
            "<div><iframe srcdoc=\"{{ video.cover }}\" title=\"{{ title }} {{ video.site }}\" sandbox=\"\"></iframe></div>",
            "{% if title %}<ul>{{ inside }}</ul>{% else %}<ol>{{ inside }}</ol>{% end %}",
            "<ul>{% each given.items %}<li><a href=\"{{ item.to }}\">{{ item.title }}</a></li>{% end %}{{ given.total }}</ul>",
            "<div>{% if given.shot %}{{ given.shot }}{% end %}{% each given.items %}{% if not item.shot %}{{ t.no }}{% else %}\
             {{ item.shot }}{% end %}{% end %}</div>",
            "<form to=\"send\">{{ inside }}<button type=\"submit\">{{ title }}</button></form>",
            "<label>{{ title }}<input type=\"{% if look is quiet %}email{% else %}text{% end %}\" name=\"{{ element.id }}\" \
             required=\"{% if title %}required{% end %}\" autocomplete=\"email\"></label>",
            "<label><input type=\"radio\" name=\"{{ parent.id }}\" value=\"{{ title }}\"></label>",
            "<form to=\"send\">{% each given.items %}<button type=\"submit\" name=\"remove\" value=\"{{ item.title }}\" \
             formnovalidate=\"yes\">x</button>{% end %}<select name=\"many\"><option value=\"1\" \
             selected=\"{% if title %}selected{% end %}\">1</option></select></form>",
        ] {
            if let Err(error) = Template::read(good, &settings(), &given()) {
                panic!("{good}: {error}");
            }
        }
    }

    /// Everything that could do harm is refused when the template is read, and so is everything that is only a mistake.
    #[test]
    fn a_template_that_could_do_harm_is_refused() {
        for bad in [
            "<script>alert(1)</script>",
            "<style>*{}</style>",
            "<p onclick=\"alert(1)\">x</p>",
            "<p style=\"color:red\">x</p>",
            "<p id=\"x\">x</p>",
            "<a href=\"javascript:alert(1)\">x</a>",
            "<a href=\"/x?{{ link }}\">x</a>",
            "<a href=\"{{ title }}\">x</a>",
            "<p href=\"{{ link }}\">x</p>",
            "<p class=\"{{ title }}\">x</p>",
            "<img src=\"/x\">",
            "<iframe src=\"https://evil.example\" title=\"x\" sandbox=\"\"></iframe>",
            "<iframe srcdoc=\"{{ video.cover }}\" title=\"x\"></iframe>",
            "<iframe srcdoc=\"{{ video.cover }}\" title=\"x\" sandbox=\"allow-top-navigation\"></iframe>",
            "<object data=\"x\"></object>",
            "<p>&lt;script></p>",
            "<p>{{ link }}</p>",
            "<p>{{ video.cover }}</p>",
            "<p>{{ other }}</p>",
            "<p>{{ symbol.nothing }}</p>",
            "<p>{{ text }}",
            "<p>{{ text }}</div>",
            "<p>{{ text",
            "<p>{ text }</p>",
            "<p>x</p><p>y</p>",
            "x<p>y</p>",
            "{{ text }}",
            "",
            "<p class=\"a\" class=\"b\">x</p>",
            "<p class=\"a'b\">x</p>",
            "<p class='a'>x</p>",
            "<p\u{a0}class=\"a\">x</p>",
            "<P>x</P>",
            "<h{{ speed }}>x</h{{ speed }}>",
            "<h{{ level }}>x</h1>",
            "<p{{ level }}>x</p{{ level }}>",
            "{% if look is loud %}<p>x</p>{% end %}",
            "{% if title.file %}<p>x</p>{% end %}",
            "{% if title.drawn %}<p>x</p>{% end %}",
            "{% if title %}<p>x</p>",
            "<!-- x --><p>x</p>",
            "<p>{{ given.other }}</p>",
            "<p>{{ given.items }}</p>",
            "<p>{{ item.title }}</p>",
            "<p>{{ item.shot }}</p>",
            "<p title=\"{{ given.shot }}\">x</p>",
            "<a href=\"{{ given.shot }}\">x</a>",
            "{{ given.shot }}",
            "<p>{% each given.items %}{{ item.to }}{% end %}</p>",
            "<p>{% each given.items %}{% each given.items %}x{% end %}{% end %}</p>",
            "<p>{% each given.total %}x{% end %}</p>",
            "<p>{% each given.items %}x</p>",
            "<p><a href=\"{{ given.total }}\">x</a></p>",
            "<form action=\"https://evil.example\">x</form>",
            "<form>x</form>",
            "<form to=\"../other\">x</form>",
            "<form to=\"{{ title }}\">x</form>",
            "<div to=\"send\">x</div>",
            "<div><button formaction=\"/x\">x</button></div>",
            "<div><button name=\"{{ title }}\">x</button></div>",
            "<div><button name=\"_from\" value=\"x\">x</button></div>",
            "<div><input name=\"a\"></div>",
            "<div><input type=\"hidden\" name=\"a\"></div>",
            "<div><input type=\"password\" name=\"a\"></div>",
            "<div><input type=\"file\" name=\"a\"></div>",
            "<div><input type=\"{% if title %}pass{% end %}word\" name=\"a\"></div>",
            "<div><input type=\"text\" name=\"_from\"></div>",
            "<div><input type=\"text\" name=\"{{ title }}\"></div>",
            "<div><input type=\"text\" name=\"a\" autocomplete=\"cc-number\"></div>",
            "<div><input type=\"text\" name=\"a\" autocomplete=\"section-a current-password\"></div>",
            "<div><input type=\"text\" name=\"a\" form=\"other\"></div>",
        ] {
            assert!(Template::read(bad, &settings(), &given()).is_err(), "{bad}");
        }
    }
}
