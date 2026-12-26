//! What someone typed in the form about a picture, and what someone else wrote in the meantime.

use componentor_core::content::Picture;
use componentor_core::operations::library::PictureEdit;

use super::super::content::{same_lines, value};
use super::super::meanwhile::compare;

/// What describes a picture, as the fields of its form hold it: what was sent, what was there and what is there now are
/// compared like this. A tool can have written more lines than a field for one line can show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texts {
    pub name: String,
    /// `None` when it's only decoration: that is instead of a description, so the two are one thing to choose about.
    pub description: Option<String>,
    pub caption: String,
}

impl Texts {
    /// What the form says. It always has everything.
    pub fn sent(sent: &[(String, String)]) -> Self {
        let text = |name| value(sent, name).unwrap_or_default().trim().to_owned();
        // Of one that is only decoration, the field can still have text in it.
        let is_decorative = value(sent, "decorative").is_some();
        Self {
            name: text("name"),
            description: (!is_decorative).then(|| text("description")),
            caption: text("caption"),
        }
    }

    pub fn of(picture: &Picture) -> Self {
        Self {
            name: one_line(&picture.name),
            description: (!picture.decorative).then(|| same_lines(&picture.description).trim().to_owned()),
            caption: one_line(&picture.caption),
        }
    }

    /// What was changed since it was like `was`. The rest isn't sent, so it stays exactly as it's kept.
    pub fn edit(&self, was: &Self) -> PictureEdit {
        let changed = |mine: &String, was: &String| (mine != was).then(|| mine.clone());
        let is_described = self.description != was.description;
        PictureEdit {
            name: changed(&self.name, &was.name),
            description: self.description.clone().filter(|_| is_described),
            decorative: is_described.then_some(self.description.is_none()),
            caption: changed(&self.caption, &was.caption),
        }
    }

    /// What becomes of this, which was typed over `was`, now that it's `now`.
    pub fn compare(self, was: Self, now: Self, version: u64) -> Typed {
        let name = compare(&was.name, self.name, now.name.clone());
        let description = compare(&was.description, self.description, now.description.clone());
        let caption = compare(&was.caption, self.caption, now.caption.clone());
        let base = Self {
            name: if name.theirs.is_some() { was.name } else { now.name },
            description: if description.theirs.is_some() {
                was.description
            } else {
                now.description
            },
            caption: if caption.theirs.is_some() {
                was.caption
            } else {
                now.caption
            },
        };
        Typed {
            theirs: Theirs {
                name: name.theirs,
                description: description.theirs,
                caption: caption.theirs,
            },
            mine: Self {
                name: name.value,
                description: description.value,
                caption: caption.value,
            },
            base,
            version,
        }
    }
}

/// A text in a field that has only one line.
fn one_line(text: &str) -> String {
    let lines = text.split(['\r', '\n']).map(str::trim);
    lines.filter(|line| !line.is_empty()).collect::<Vec<_>>().join(" ")
}

/// What someone else wrote in the fields that both have changed.
#[derive(Debug, Default)]
pub struct Theirs {
    pub name: Option<String>,
    pub description: Option<Option<String>>,
    pub caption: Option<String>,
}

/// The form as it's shown again.
#[derive(Debug)]
pub struct Typed {
    pub mine: Texts,
    pub theirs: Theirs,
    /// What each field is compared with from now on.
    pub base: Texts,
    /// The version that it's about from now on: the one whose values are on the page.
    pub version: u64,
}

impl Typed {
    pub const fn is_asked(&self) -> bool {
        self.theirs.name.is_some() || self.theirs.description.is_some() || self.theirs.caption.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::{Texts, one_line};

    fn texts(name: &str, description: Option<&str>, caption: &str) -> Texts {
        Texts {
            name: name.into(),
            description: description.map(str::to_owned),
            caption: caption.into(),
        }
    }

    #[test]
    fn a_field_for_one_line_shows_all_words() {
        for (text, line) in [
            ("a b", "a b"),
            ("One\ntwo", "One two"),
            (" One \r\n\r\n two\n", "One two"),
            ("", ""),
        ] {
            assert_eq!(one_line(text), line);
        }
    }

    #[test]
    fn only_what_was_changed_is_sent() {
        let was = texts("a", Some("b"), "c");
        let edit = texts("a", Some("b"), "d").edit(&was);
        assert_eq!((edit.name, edit.description, edit.decorative), (None, None, None));
        assert_eq!(edit.caption.as_deref(), Some("d"));
        let edit = texts("a", None, "c").edit(&was);
        assert_eq!((edit.description, edit.decorative), (None, Some(true)));
        let edit = texts("a", Some(""), "c").edit(&texts("a", None, "c"));
        assert_eq!((edit.description.as_deref(), edit.decorative), (Some(""), Some(false)));
    }

    #[test]
    fn the_form_is_compared_with_what_was_there_only_where_someone_has_to_choose() {
        let was = texts("a", Some("b"), "c");
        let typed = texts("mine", Some("mine"), "c").compare(was, texts("theirs", Some("b"), "theirs"), 7);
        assert_eq!(typed.mine, texts("mine", Some("mine"), "theirs"));
        assert_eq!(typed.base, texts("a", Some("b"), "theirs"));
        assert_eq!(typed.theirs.name.as_deref(), Some("theirs"));
        assert!(typed.theirs.description.is_none() && typed.theirs.caption.is_none());
    }
}
