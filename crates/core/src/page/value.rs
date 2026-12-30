//! What an element shows of what is around it: the title of a post, its picture, its date (record 0005, decision 24).
//!
//! An element says which with a pattern for one of its settings, such as `Written by {entry.author}` for `text`. It's kept in
//! its style, as `{"from": {"text": "Written by {entry.author}"}}`, because every version keeps what is there. What the setting
//! says itself is there when the value isn't: so an older version, a plugin that is gone and a post without a picture all
//! show something that was meant to be shown.
//!
//! The server finds the values, and the editor gets them with the page. So both make the same HTML.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value as Json, json};

use super::element::{Definition, Kind};
use super::list::Listed;
use super::site::SiteLink;
use super::{Element, Page, Placed, Site};
use crate::schema::describe;
use crate::{Error, Id, Result};

/// Where the patterns are in a style.
pub(super) const FROM: &str = "from";
/// The most characters of a pattern.
const MOST: usize = 500;

/// What there is of every entry, and of the site. Beside these there are its fields, such as `field.price`.
const TEXTS: [&str; 5] = ["entry.title", "entry.start", "entry.date", "entry.author", "site.name"];
const PICTURES: [&str; 1] = ["entry.picture"];
const LINKS: [&str; 2] = ["entry.link", "site.home"];
/// What the name of a field begins with.
const FIELD: &str = "field.";

/// What a setting can come from, by what kind of setting takes it: a text, a picture or a link.
#[must_use]
pub fn names() -> [(&'static str, &'static [&'static str]); 3] {
    [("text", &TEXTS), ("image", &PICTURES), ("link", &LINKS)]
}

/// Which entry it is, and its type. No element can show them, so they aren't in the lists above.
pub(crate) const ENTRY_ID: &str = "entry.id";
pub(crate) const ENTRY_TYPE: &str = "entry.type";

/// One of the entries in a list on a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedEntry {
    /// Its id.
    pub id: Id,
    /// The name of its type.
    pub ty: String,
    /// Its address, as it's written in a link.
    pub link: String,
}

/// One value of an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// Words.
    Text(String),
    /// A picture, and what it shows.
    Picture(Id, String),
    /// An address, as it's written in a link.
    Link(String),
}

/// The values of an entry, by their names, such as `entry.title` and `field.price`. What it doesn't have isn't there.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Values(pub BTreeMap<String, Value>);

impl Values {
    fn text(&self, name: &str) -> Option<&str> {
        match self.0.get(name)? {
            Value::Text(text) if !text.trim().is_empty() => Some(text),
            _ => None,
        }
    }

    /// The address of the entry itself.
    pub(super) fn link(&self) -> Option<&str> {
        match self.0.get("entry.link")? {
            Value::Link(link) if !link.is_empty() => Some(link),
            _ => None,
        }
    }

    /// Which entry it is, for a plugin whose element is shown for it. One that is only an example is none.
    pub(super) fn listed(&self) -> Option<ListedEntry> {
        Some(ListedEntry {
            id: self.text(ENTRY_ID)?.parse().ok()?,
            ty: self.text(ENTRY_TYPE)?.to_owned(),
            link: self.link().unwrap_or_default().to_owned(),
        })
    }

    /// The pictures among them.
    pub fn pictures(&self) -> impl Iterator<Item = Id> {
        self.0.values().filter_map(|value| match value {
            Value::Picture(id, _) => Some(*id),
            _ => None,
        })
    }

    /// For the editor.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let one = |value: &Value| match value {
            Value::Text(text) => json!(text),
            Value::Picture(id, description) => json!({ "picture": id.to_string(), "description": description }),
            Value::Link(link) => json!({ "link": link }),
        };
        let all = self.0.iter().map(|(name, value)| (name.clone(), one(value)));
        all.collect::<Map<_, _>>().into()
    }

    /// What [`to_json`](Self::to_json) wrote.
    #[must_use]
    pub fn from_json(json: &Json) -> Self {
        let one = |value: &Json| {
            if let Some(text) = value.as_str() {
                return Some(Value::Text(text.to_owned()));
            }
            if let Some(link) = value["link"].as_str() {
                return Some(Value::Link(link.to_owned()));
            }
            let description = value["description"].as_str().unwrap_or_default().to_owned();
            Some(Value::Picture(value["picture"].as_str()?.parse().ok()?, description))
        };
        let all = json.as_object().into_iter().flatten();
        Self(
            all.filter_map(|(name, value)| Some((name.clone(), one(value)?)))
                .collect(),
        )
    }
}

/// What is inside a template, as HTML that the renderer made already.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Content {
    /// The HTML.
    pub html: String,
    /// Whether it's made of sections, which go from edge to edge.
    pub is_built: bool,
    /// Whether somebody is building it, in a template that is only around it.
    pub is_edited: bool,
    /// Whether it has a title of its own. Then a template doesn't say the title again.
    pub has_title: bool,
}

/// Everything that a page can show of the entry that it's about, besides the page itself.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Given {
    /// The entry.
    pub entry: Option<Values>,
    /// Its content, for a template around it.
    pub content: Option<Content>,
    /// The other languages that it's in.
    pub languages: Vec<SiteLink>,
    /// What is in the lists on the page, by [`EntryList::key`](super::EntryList::key).
    pub lists: BTreeMap<String, Listed>,
    /// Something made up, to show whoever builds a list what one of it looks like while there's nothing in it.
    pub example: Option<Values>,
}

/// Nothing.
pub(super) static NOTHING: Given = Given {
    entry: None,
    content: None,
    languages: Vec::new(),
    lists: BTreeMap::new(),
    example: None,
};

impl Given {
    /// For the editor.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let content = self.content.as_ref();
        json!({
            "entry": self.entry.as_ref().map(Values::to_json),
            "content": content.map(|content| {
                json!({ "html": content.html, "is_built": content.is_built, "has_title": content.has_title })
            }),
            "languages": self.languages.iter().map(|one| json!({ "name": one.name, "href": one.href, "tag": one.tag })).collect::<Json>(),
            "example": self.example.as_ref().map(Values::to_json),
            "lists": self.lists.iter().map(|(key, listed)| (key.clone(), listed.to_json())).collect::<Map<_, _>>(),
        })
    }

    /// What [`to_json`](Self::to_json) wrote.
    #[must_use]
    pub fn from_json(json: &Json) -> Self {
        let text = |json: &Json| json.as_str().unwrap_or_default().to_owned();
        let content = &json["content"];
        let languages = json["languages"].as_array().into_iter().flatten();
        let lists = json["lists"].as_object().into_iter().flatten();
        Self {
            entry: json["entry"].is_object().then(|| Values::from_json(&json["entry"])),
            example: json["example"].is_object().then(|| Values::from_json(&json["example"])),
            content: content.is_object().then(|| Content {
                html: text(&content["html"]),
                is_built: content["is_built"] == true,
                is_edited: false,
                has_title: content["has_title"] == true,
            }),
            languages: languages
                .map(|one| SiteLink {
                    name: text(&one["name"]),
                    href: text(&one["href"]),
                    tag: text(&one["tag"]),
                    ..SiteLink::default()
                })
                .collect(),
            lists: lists.map(|(key, one)| (key.clone(), Listed::from_json(one))).collect(),
        }
    }
}

/// A piece of a pattern.
enum Piece<'a> {
    Text(&'a str),
    Name(&'a str),
}

fn pieces(pattern: &str) -> Vec<Piece<'_>> {
    let mut found = Vec::new();
    let mut rest = pattern;
    while let Some((before, after)) = rest.split_once('{') {
        // A brace that nothing closes is only a brace.
        let Some((name, after)) = after.split_once('}') else {
            break;
        };
        found.push(Piece::Text(before));
        found.push(Piece::Name(name.trim()));
        rest = after;
    }
    found.push(Piece::Text(rest));
    found
}

impl Page {
    /// The names of the values that it shows, such as `entry.title`.
    #[must_use]
    pub fn values(&self) -> BTreeSet<&str> {
        let known = self.elements().filter(|element| element.is_known());
        let patterns = known.filter_map(|element| element.style.get(FROM)?.as_object());
        let patterns = patterns.flat_map(Map::values).filter_map(Json::as_str);
        let names = patterns.flat_map(pieces).filter_map(|piece| match piece {
            Piece::Name(name) => Some(name),
            Piece::Text(_) => None,
        });
        names.collect()
    }
}

/// Which names a setting of this kind takes. `None` for one that takes none.
pub(super) fn names_for(kind: &Kind) -> Option<&'static [&'static str]> {
    match kind {
        Kind::RichText | Kind::Text { .. } => Some(&TEXTS),
        Kind::Image => Some(&PICTURES),
        Kind::Link => Some(&LINKS),
        _ => None,
    }
}

fn is_field(name: &str) -> bool {
    name.strip_prefix(FIELD).is_some_and(|field| {
        !field.is_empty()
            && field.len() <= 64
            && field
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    })
}

/// The pattern for the setting `name`, in the form to store.
pub(super) fn check(definition: &Definition, name: &str, value: &Json) -> Result<Json> {
    let wrong = |says: String| Err(Error::Invalid(says));
    let setting = definition.setting(name);
    let Some(names) = setting.and_then(|setting| names_for(&setting.kind)) else {
        let settings = definition
            .settings
            .iter()
            .filter(|setting| names_for(&setting.kind).is_some());
        let settings: Vec<_> = settings.map(|setting| setting.name.as_str()).collect();
        return wrong(if settings.is_empty() {
            format!("nothing of a `{}` can come from the entry or the site", definition.name)
        } else {
            format!(
                "`{}` of a `{}` can't come from the entry or the site. Only `{}` can",
                name.chars().take(60).collect::<String>(),
                definition.name,
                settings.join("`, `")
            )
        });
    };
    let can = || format!("It can have `{{{}}}`, or a field of the entry", names.join("}`, `{"));
    let Some(pattern) = value.as_str().map(|text| super::one_line(text).trim().to_owned()) else {
        return wrong(format!("`from.{name}` must be text, not {}", describe(value)));
    };
    if pattern.chars().count() > MOST {
        return wrong(format!("`from.{name}` must be text of at most {MOST} characters"));
    }
    let pieces = pieces(&pattern);
    let of_names = || {
        pieces.iter().filter_map(|piece| match piece {
            Piece::Name(name) => Some(*name),
            Piece::Text(_) => None,
        })
    };
    if let Some(other) = of_names().find(|name| !names.contains(name) && !is_field(name)) {
        let other: String = other.chars().take(60).collect();
        return wrong(format!("`from.{name}` can't have `{{{other}}}`. {}", can()));
    }
    if of_names().next().is_none() {
        return wrong(format!("`from.{name}` has no value in it. {}", can()));
    }
    let is_text = matches!(
        setting.map(|setting| &setting.kind),
        Some(Kind::RichText | Kind::Text { .. })
    );
    let is_one = pattern.starts_with('{') && pattern.ends_with('}') && of_names().count() == 1;
    if !is_text && !is_one {
        return wrong(format!("`from.{name}` is one value, with nothing around it. {}", can()));
    }
    Ok(pattern.into())
}

/// The settings of an element with the values in their places.
pub(super) struct Filled<'a> {
    pub props: Cow<'a, Map<String, Json>>,
    /// Whether what it's there to show turned out to be nothing.
    pub is_empty: bool,
}

impl Element {
    /// Its settings as visitors see them, with the values of the entry in their places.
    #[must_use]
    pub fn settings_with(&self, entry: Option<&Values>, site: &Site) -> Map<String, Json> {
        match self.definition() {
            Some(definition) => self.filled(definition, entry, site).props.into_owned(),
            None => self.props.clone(),
        }
    }

    /// The pattern for one of its settings.
    pub(super) fn from(&self, setting: &str) -> Option<&str> {
        self.style.get(FROM)?.get(setting)?.as_str()
    }

    /// Whether its text comes from the entry or the site.
    #[must_use]
    pub fn is_filled(&self) -> bool {
        self.from("text").is_some()
    }

    /// Whether it shows the title of the entry.
    pub(super) fn shows_title(&self) -> bool {
        self.from("text")
            .is_some_and(|pattern| pattern.contains("{entry.title}"))
    }

    pub(super) fn filled<'a>(&'a self, definition: &Definition, entry: Option<&Values>, site: &Site) -> Filled<'a> {
        let mut filled = Filled {
            props: Cow::Borrowed(&self.props),
            is_empty: false,
        };
        let Some(from) = self.style.get(FROM).and_then(Json::as_object) else {
            return filled;
        };
        for (name, pattern) in from {
            let (Some(setting), Some(pattern)) = (definition.setting(name), pattern.as_str()) else {
                continue;
            };
            match &setting.kind {
                Kind::RichText | Kind::Text { .. } => {
                    if let Some(text) = text_of(pattern, entry, site) {
                        let props = filled.props.to_mut();
                        props.insert(name.clone(), text.into());
                        if name == "text" {
                            props.remove("marks");
                        }
                    }
                }
                Kind::Image => {
                    if let Some(Value::Picture(id, description)) = one_of(pattern, entry) {
                        let props = filled.props.to_mut();
                        props.insert(name.clone(), id.to_string().into());
                        props.insert("description".into(), description.as_str().into());
                        if description.is_empty() {
                            props.insert("decorative".into(), true.into());
                        } else {
                            props.remove("decorative");
                        }
                    }
                }
                Kind::Link => {
                    let link = match one_of(pattern, entry) {
                        Some(Value::Link(link)) => Some(link.as_str()),
                        _ => (pattern == "{site.home}").then(|| site.home()),
                    };
                    if let Some(link) = link {
                        filled.props.to_mut().insert(name.clone(), link.into());
                    }
                }
                _ => {}
            }
        }
        let is_nothing = |name: &String| match name.as_str() {
            "text" => filled
                .props
                .get("text")
                .and_then(Json::as_str)
                .is_none_or(|text| text.trim().is_empty()),
            "picture" => Placed::read(&filled.props).is_none(),
            _ => false,
        };
        filled.is_empty = from.keys().any(is_nothing);
        filled
    }
}

fn one_of<'a>(pattern: &str, entry: Option<&'a Values>) -> Option<&'a Value> {
    entry?.0.get(pattern.strip_prefix('{')?.strip_suffix('}')?.trim())
}

/// The text of a pattern. `None` when one of its values isn't there: half a sentence is worse than none.
fn text_of(pattern: &str, entry: Option<&Values>, site: &Site) -> Option<String> {
    let mut text = String::new();
    for piece in pieces(pattern) {
        text.push_str(match piece {
            Piece::Text(own) => own,
            Piece::Name("site.name") => Some(site.name.as_str()).filter(|name| !name.is_empty())?,
            Piece::Name(name) => entry?.text(name)?,
        });
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::tests::{Dice, PICTURES, assert_safe, new_page, pictures};
    use crate::page::{EntryList, Look, Page};

    fn entry(title: &str) -> Values {
        let text = |text: &str| Value::Text(text.into());
        let picture = Value::Picture(PICTURES[0].parse().unwrap(), "A loaf".into());
        let all = [
            ("entry.title", text(title)),
            ("entry.author", text("Ann <b>")),
            ("entry.link", Value::Link(format!("/post/{}", title.to_lowercase()))),
            ("entry.picture", picture),
            ("field.price", text("40")),
        ];
        Values(all.into_iter().map(|(name, value)| (name.to_owned(), value)).collect())
    }

    fn html(root: Json, given: &Given, ids: bool) -> String {
        let site = Site {
            name: "Bakery".into(),
            home: "/nb".into(),
            ..Site::default()
        };
        let pictures = pictures();
        let look = Look {
            given,
            ids,
            site: &site,
            ..Look::plain(&pictures)
        };
        let html = new_page(&json!({ "root": root }), &Dice::new(1))
            .unwrap()
            .render(&look)
            .html;
        assert_safe(&html);
        html
    }

    fn heading(from: &str, text: &str, level: u8) -> Json {
        json!({ "type": "core/heading", "props": { "level": level, "text": text }, "style": { "from": { "text": from } } })
    }

    #[test]
    fn a_value_is_there_and_what_is_written_when_it_is_not() {
        let given = Given {
            entry: Some(entry("Rye")),
            ..Given::default()
        };
        let by = json!([heading("Written by {entry.author} at {site.name}", "By us", 2)]);
        assert_eq!(
            html(by.clone(), &given, false),
            "<h2>Written by Ann &lt;b&gt; at Bakery</h2>"
        );
        assert_eq!(
            html(by, &Given::default(), false),
            "<h2>By us</h2>",
            "half a sentence is worse than none"
        );
        // With nothing to say there's nothing to see, except where somebody builds.
        let price = json!([heading("{field.size}", "", 2)]);
        assert_eq!(html(price.clone(), &given, false), "");
        assert!(html(price, &given, true).contains("data-block"));
        let link = json!([{ "type": "core/button", "props": { "text": "Home" }, "style": { "from": { "link": "{site.home}" } } }]);
        assert!(html(link, &Given::default(), false).contains("href=\"/nb\""));
    }

    #[test]
    fn a_picture_can_be_that_of_the_entry_or_none() {
        let picture = json!([{ "type": "core/picture", "style": { "from": { "picture": "{entry.picture}" } } }]);
        let given = Given {
            entry: Some(entry("Rye")),
            ..Given::default()
        };
        assert!(html(picture.clone(), &given, false).contains("alt=\"A loaf\""));
        assert_eq!(html(picture.clone(), &Given::default(), false), "");
        // A version from before this can read it, and nobody looks for the picture that isn't one.
        let page = new_page(&json!({ "root": picture }), &Dice::new(1)).unwrap();
        assert!(page.pictures().next().is_none() && crate::page::ids_in(&page.to_json())[0].is_empty());
        assert_eq!(page.reminders(), []);
        let text = page.to_text(false);
        assert!(
            text.contains("from.picture=\"{entry.picture}\"") && !text.contains("0000"),
            "{text}"
        );
    }

    #[test]
    fn a_list_shows_what_is_in_it_once_for_each() {
        let inside =
            json!([heading("{entry.title}", "", 3), { "type": "core/picture", "props": { "picture": PICTURES[1] } }]);
        let list = |props: Json| json!([{ "type": "core/entries", "props": props, "slots": { "default": inside } }]);
        let root = list(json!({ "number": 2, "more": true, "empty": "Nothing yet." }));
        let page = new_page(&json!({ "root": root }), &Dice::new(1)).unwrap();
        let [question] = &page.lists()[..] else {
            panic!("one list, one question")
        };
        assert_eq!(EntryList::from_json(&question.to_json()).as_ref(), Some(question));
        let listed = Listed {
            entries: vec![entry("Rye"), entry("Oats")],
            newest: None,
            older: Some("/?older=1".into()),
        };
        let given = Given {
            lists: [(question.key(), listed)].into(),
            ..Given::default()
        };
        let seen = html(root.clone(), &given, false);
        assert!(
            seen.contains("<a class=\"goes\" href=\"/post/rye\">Rye</a>") && seen.contains(">Oats</a>"),
            "{seen}"
        );
        assert_eq!(seen.matches("<li>").count(), 2);
        assert!(seen.contains("href=\"/?older=1\" class=\"older\""), "{seen}");
        // Where somebody builds, the first is the one to change.
        let built = html(root.clone(), &given, true);
        assert_eq!(
            (
                built.matches("class=\"inside\"").count(),
                built.matches("data-block").count()
            ),
            (1, 3),
            "{built}"
        );
        // The editor knows the same.
        assert_eq!(Given::from_json(&given.to_json()), given);
        // Nothing to show is what somebody has written, or no list at all.
        let built = html(list(json!({})), &Given::default(), true);
        assert!(built.contains("Visitors don’t see this list now"), "{built}");
        assert!(html(root, &Given::default(), false).contains("Nothing yet."));
        assert_eq!(html(list(json!({})), &Given::default(), false), "");
    }

    #[test]
    fn a_section_goes_when_the_list_in_it_is_empty() {
        let list = |props: Json| json!({ "type": "core/entries", "props": props, "slots": { "default": [heading("{entry.title}", "", 3)] } });
        let section = |inside: Json| json!({ "type": "core/section", "slots": { "default": inside } });
        let title = json!({ "type": "core/heading", "props": { "level": 1, "text": "Read more" } });
        let hiding = json!({ "hide-section": true, "empty": "Nothing yet." });
        let given = |props: &Json| {
            let page = new_page(&json!({ "root": [list(props.clone())] }), &Dice::new(1)).unwrap();
            let listed = Listed {
                entries: vec![entry("Rye")],
                ..Listed::default()
            };
            Given {
                lists: [(page.lists()[0].key(), listed)].into(),
                ..Given::default()
            }
        };
        let none = Given::default();
        let root = json!([section(json!([title, list(hiding.clone())])), title]);
        // Nothing of the section is there for visitors, and what is beside it is.
        let seen = html(root.clone(), &none, false);
        assert!(!seen.contains("<section") && !seen.contains("Nothing yet."), "{seen}");
        assert_eq!(seen.matches("Read more").count(), 1, "{seen}");
        // Whoever builds sees it, and why visitors don't.
        let built = html(root.clone(), &none, true);
        assert!(
            built.contains("<section") && built.contains("Visitors don’t see this section now"),
            "{built}"
        );
        // With something to show, it's all there.
        for ids in [false, true] {
            let seen = html(root.clone(), &given(&hiding), ids);
            assert!(seen.contains("Rye") && seen.matches("Read more").count() == 2, "{seen}");
            assert!(!seen.contains("Visitors don’t"), "{seen}");
        }
        // Without the setting, the section stays.
        let plain = json!({ "empty": "Nothing yet." });
        assert!(html(json!([section(json!([title, list(plain)]))]), &none, false).contains("Nothing yet."));

        // It's the closest one that goes, however deep in it the list is.
        let deep = json!({ "type": "core/container", "slots": { "default": [list(hiding.clone())] } });
        let inner = section(json!([{ "type": "core/heading", "props": { "level": 2, "text": "Inner" } }, deep]));
        let outer = json!([section(json!([title, inner]))]);
        let seen = html(outer, &none, false);
        assert!(seen.contains("Read more") && !seen.contains("Inner"), "{seen}");
        // One of two that has something keeps it. The other is gone by itself.
        let pages = json!({ "type": "page", "hide-section": true, "empty": "Nothing yet." });
        let both = json!([section(json!([title, list(hiding.clone()), list(pages.clone())]))]);
        let seen = html(both.clone(), &given(&pages), false);
        assert!(
            seen.contains("Read more") && seen.contains("Rye") && !seen.contains("Nothing yet."),
            "{seen}"
        );
        let built = html(both, &given(&pages), true);
        assert!(built.contains("Visitors don’t see this list now"), "{built}");

        // A title that can go isn't one that is always there. In the code, the setting is a word.
        let page = |root: Json| new_page(&json!({ "root": root }), &Dice::new(1)).unwrap();
        let made = page(json!([section(json!([title, list(hiding)]))]));
        assert!(!made.has_title() && page(root).has_title());
        let text = made.to_text(false);
        assert!(text.contains(" hide-section"), "{text}");
        let read = Page::from_new_text(&text, &crate::page::Elements::built_in(), &Dice::new(1)).unwrap();
        assert_eq!(read.to_text(false), text);
    }

    #[test]
    fn a_template_does_not_say_the_title_twice() {
        let content = |has_title| Given {
            entry: Some(entry("Rye")),
            content: Some(Content {
                html: "<h1>Our rye</h1>".into(),
                has_title,
                ..Content::default()
            }),
            ..Given::default()
        };
        let root = json!([heading("{entry.title}", "", 1), { "type": "core/content" }]);
        assert_eq!(html(root.clone(), &content(true), false).matches("<h1>").count(), 1);
        assert!(html(root.clone(), &content(false), false).starts_with("<h1>Rye</h1>"));
        assert!(html(root, &content(true), true).contains("Rye</h1>"));
    }

    #[test]
    fn values_are_written_in_the_code_too() {
        let text = "<heading level=\"2\" from.text=\"By {entry.author}\">By us</heading>";
        let page = Page::from_new_text(text, &crate::page::Elements::built_in(), &Dice::new(1)).unwrap();
        assert_eq!(page.values().into_iter().collect::<Vec<_>>(), ["entry.author"]);
        let written = page.to_text(false);
        assert!(
            written.contains("from.text=\"By {entry.author}\"") && written.contains(">By us<"),
            "{written}"
        );
    }
}
