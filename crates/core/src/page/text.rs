//! Text with marks: bold, italic and links on ranges of characters, never HTML (record 0006, decision 7).

use serde_json::{Map, Value as Json, json};

use crate::schema::describe;
use crate::{Error, Result};

/// The most characters in the text of one element.
pub const MAX_CHARS: usize = 50_000;
/// The most marks on the text of one element.
pub const MAX_MARKS: usize = 2_000;
/// The most bytes in the address of a link.
const MAX_HREF: usize = 2_000;

/// What a mark does to its text.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum MarkKind {
    /// A link to this address.
    Link(String),
    /// Bold.
    Bold,
    /// Italic.
    Italic,
}

impl MarkKind {
    pub(super) const fn name(&self) -> &'static str {
        match self {
            Self::Link(_) => "link",
            Self::Bold => "bold",
            Self::Italic => "italic",
        }
    }
}

/// A mark on the characters from `from` up to, but not including, `to`.
///
/// A character is a Unicode code point, so a mark can't start in the middle of one, as it could if
/// positions counted bytes or JavaScript's UTF-16 units.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    /// The first character.
    pub from: usize,
    /// The one after the last.
    pub to: usize,
    /// What it does.
    pub kind: MarkKind,
}

/// The text of one element.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Text {
    text: String,
    marks: Vec<Mark>,
}

impl Text {
    /// `text` with `marks`, checked. Marks end up in one order, and equal ones that touch become one, so
    /// that the same look is always stored the same way.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when the text or a mark breaks a rule.
    pub fn new(text: String, mut marks: Vec<Mark>) -> Result<Self> {
        let length = text.chars().count();
        if length > MAX_CHARS {
            return Err(Error::Invalid(format!(
                "the text of one element holds at most {MAX_CHARS} characters, not {length}. Divide it into paragraphs"
            )));
        }
        if let Some(control) = text
            .chars()
            .find(|character| character.is_control() && !matches!(character, '\n' | '\t'))
        {
            return Err(Error::Invalid(format!(
                "a text can't hold the control character U+{:04X}. Line breaks are written as \\n",
                u32::from(control)
            )));
        }
        if marks.len() > MAX_MARKS {
            return Err(Error::Invalid(format!(
                "the text of one element has at most {MAX_MARKS} marks, not {}",
                marks.len()
            )));
        }
        for mark in &marks {
            if mark.from >= mark.to || mark.to > length {
                return Err(Error::Invalid(format!(
                    "a {} mark goes from {} to {}, but the text has {length} characters. `from` counts from 0, \
                     and `to` is the character after the last",
                    mark.kind.name(),
                    mark.from,
                    mark.to
                )));
            }
            if let MarkKind::Link(href) = &mark.kind {
                check_href(href)?;
            }
        }
        marks.sort_by(|one, other| (one.kind.name(), one.from, one.to).cmp(&(other.kind.name(), other.from, other.to)));
        let mut tidy: Vec<Mark> = Vec::with_capacity(marks.len());
        for mark in marks {
            if let Some(last) = tidy.last_mut()
                && last.kind.name() == mark.kind.name()
            {
                if mark.from < last.to {
                    return Err(Error::Invalid(format!(
                        "two {} marks overlap at character {}",
                        mark.kind.name(),
                        mark.from
                    )));
                }
                if mark.from == last.to && mark.kind == last.kind {
                    last.to = mark.to;
                    continue;
                }
            }
            tidy.push(mark);
        }
        tidy.sort_by(|one, other| (one.from, one.to, &one.kind).cmp(&(other.from, other.to, &other.kind)));
        Ok(Self { text, marks: tidy })
    }

    /// A text of another part of an entry, such as its title. It isn't checked, and has no marks.
    pub(crate) const fn plain(text: String) -> Self {
        Self {
            text,
            marks: Vec::new(),
        }
    }

    /// It as in the differences between two versions.
    pub(crate) fn to_json(&self) -> Json {
        json!({ "text": self.text, "marks": self.marks.iter().map(mark_to_json).collect::<Json>() })
    }

    /// The text without marks.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// The marks, in order.
    #[must_use]
    pub fn marks(&self) -> &[Mark] {
        &self.marks
    }

    pub(super) fn has_links(&self) -> bool {
        self.marks.iter().any(|mark| matches!(mark.kind, MarkKind::Link(_)))
    }

    /// Read the settings `text` and `marks` of an element.
    pub(super) fn from_props(props: &Map<String, Json>) -> Result<Self> {
        let text = match props.get("text") {
            None => String::new(),
            Some(Json::String(text)) => text.clone(),
            Some(other) => {
                return Err(Error::Invalid(format!("`text` must be text, not {}", describe(other))));
            }
        };
        Self::new(text, marks_from_json(props.get("marks"))?)
    }

    /// Write them back.
    pub(super) fn into_props(self, props: &mut Map<String, Json>) {
        if self.marks.is_empty() {
            props.remove("marks");
        } else {
            props.insert("marks".into(), self.marks.iter().map(mark_to_json).collect());
        }
        props.insert("text".into(), Json::String(self.text));
    }
}

fn mark_to_json(mark: &Mark) -> Json {
    let mut json = json!({ "type": mark.kind.name(), "from": mark.from, "to": mark.to });
    if let MarkKind::Link(href) = &mark.kind {
        json["href"] = Json::String(href.clone());
    }
    json
}

/// Read a list of marks. Nothing at all is no marks.
pub(super) fn marks_from_json(json: Option<&Json>) -> Result<Vec<Mark>> {
    const SHAPE: &str = "a mark looks like {\"type\": \"bold\", \"from\": 0, \"to\": 4}. The types are `bold`, \
                         `italic` and `link`, and a link also has an `href`";
    let list = match json {
        None => return Ok(Vec::new()),
        Some(Json::Array(list)) => list,
        Some(other) => {
            return Err(Error::Invalid(format!(
                "`marks` must be a list, not {}. In it, {SHAPE}",
                describe(other)
            )));
        }
    };
    let wrong = || Error::Invalid(SHAPE.into());
    list.iter()
        .map(|mark| {
            let mark = mark.as_object().ok_or_else(wrong)?;
            let position = |name: &str| {
                let number = mark.get(name).and_then(Json::as_u64).ok_or_else(wrong)?;
                usize::try_from(number).map_err(|_| wrong())
            };
            let kind = match (mark.get("type").and_then(Json::as_str), mark.get("href")) {
                (Some("bold"), None) => MarkKind::Bold,
                (Some("italic"), None) => MarkKind::Italic,
                (Some("link"), Some(Json::String(href))) => MarkKind::Link(href.clone()),
                _ => return Err(wrong()),
            };
            let known = if matches!(kind, MarkKind::Link(_)) { 4 } else { 3 };
            if mark.len() != known {
                return Err(wrong());
            }
            Ok(Mark {
                from: position("from")?,
                to: position("to")?,
                kind,
            })
        })
        .collect()
}

/// Check that a link goes somewhere harmless. The list says what is allowed, so a kind of address that
/// nobody thought of is refused.
fn check_href(href: &str) -> Result<()> {
    let refuse = |why: &str| {
        // Only the start, and escaped: it can be long, and it can be an attack.
        let start: String = href.chars().take(60).collect();
        Err(Error::Invalid(format!(
            "a link can't go to {start:?}: {why}. It can be an address with https://, http://, mailto: or tel:, or \
             start with / or # for something on this site"
        )))
    };
    if href.len() > MAX_HREF {
        return refuse("it is too long");
    }
    // Browsers drop some of these and turn others into slashes, so what looks harmless might not be.
    if href
        .chars()
        .any(|character| character.is_control() || character.is_whitespace() || character == '\\')
    {
        return refuse("it has a space, a control character or a backslash");
    }
    if href.starts_with("//") {
        return refuse("it leaves out https:");
    }
    if href.starts_with(['/', '#']) {
        return Ok(());
    }
    let Some((scheme, rest)) = href.split_once(':') else {
        return refuse("it has no beginning that says what it is");
    };
    match scheme.to_ascii_lowercase().as_str() {
        "http" | "https" => {
            let Some(rest) = rest.strip_prefix("//") else {
                return refuse("// is missing after the colon");
            };
            let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
            if host.is_empty() || host.starts_with(':') {
                return refuse("it names no website");
            }
            // `https://bank.example@evil.example` goes to evil.example.
            if host.contains('@') {
                return refuse("it has a user name, which can hide where it goes");
            }
            Ok(())
        }
        "mailto" | "tel" if !rest.is_empty() => Ok(()),
        "mailto" | "tel" => refuse("nothing follows the colon"),
        _ => refuse("that kind of address isn't allowed"),
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_CHARS, Mark, MarkKind, Text, check_href};

    fn bold(from: usize, to: usize) -> Mark {
        let kind = MarkKind::Bold;
        Mark { from, to, kind }
    }

    #[test]
    fn links_go_only_to_safe_places() {
        // The editor in the dashboard has the same rule, and its tests read the same list.
        let list: serde_json::Value = serde_json::from_str(include_str!("links.json")).unwrap();
        for good in list["good"].as_array().unwrap() {
            assert!(check_href(good.as_str().unwrap()).is_ok(), "{good}");
        }
        for bad in list["bad"].as_array().unwrap() {
            assert!(check_href(bad.as_str().unwrap()).is_err(), "{bad}");
        }
        assert!(check_href(&format!("https://e.com/{}", "a".repeat(2_000))).is_err());
    }

    #[test]
    fn marks_fit_their_text_and_are_stored_one_way() {
        let text = Text::new("Blåbær 🫐".into(), vec![bold(7, 8), bold(3, 6), bold(0, 3)]).unwrap();
        assert_eq!(text.marks(), [bold(0, 6), bold(7, 8)], "positions count characters");

        for (marks, why) in [
            (vec![bold(0, 9)], "past the end"),
            (vec![bold(2, 2)], "nothing in it"),
            (vec![bold(0, 4), bold(3, 6)], "overlap"),
        ] {
            assert!(Text::new("Blåbær 🫐".into(), marks).is_err(), "{why}");
        }
        assert!(Text::new("a\0b".into(), vec![]).is_err());
        assert!(Text::new("a\r\nb".into(), vec![]).is_err());
        assert!(Text::new("a\n\tb".into(), vec![]).is_ok());
        assert!(Text::new("å".repeat(MAX_CHARS), vec![]).is_ok());
        assert!(Text::new("å".repeat(MAX_CHARS + 1), vec![]).is_err());
    }
}
