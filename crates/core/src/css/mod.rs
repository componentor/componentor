//! CSS that an administrator writes: for the whole site, for one page or template, and for one element (record 0005,
//! decision 40).
//!
//! It's read by the CSS parser of Firefox, `cssparser`, and **written again from what was read**. So nothing can mean one thing
//! here and another in a browser, and nothing of the text itself reaches a page. Three things are looked after:
//!
//! - It can't ask anybody else for anything: no `@import`, and `url()` only for [files of the site itself](address).
//! - It can't end the `<style>` that it's in.
//! - What is for one element stays in that element. Each selector is followed from the element, step by step.
//!
//! Whether a browser knows a property, a function or a selector isn't checked. A newer one than this program is as welcome as an
//! older one.
//!
//! What was written is stored as it was, and read again each time a page is made. So a rule here that becomes stricter also
//! counts for what is stored already: what can't be read any longer isn't on the page, and nothing of the text is lost.

mod address;
mod read;
#[cfg(test)]
pub(crate) mod tests;
mod tree;
mod write;

use std::collections::BTreeSet;
use std::fmt;

use cssparser::Token;

use crate::Id;

pub use address::PICTURE;

/// What CSS is for. It says what a selector can reach, and how much there can be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place<'a> {
    /// Every page of the site.
    Site,
    /// One page, or the pages with one template.
    Page,
    /// One element, which has this class.
    Element(&'a str),
}

impl Place<'_> {
    /// The most bytes of CSS that it takes. More than anybody writes by hand.
    #[must_use]
    pub const fn most(self) -> usize {
        match self {
            Self::Site => 128 * 1024,
            Self::Page => 64 * 1024,
            Self::Element(_) => 16 * 1024,
        }
    }
}

/// What is wrong, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mistake {
    /// The line, from 1.
    pub line: usize,
    /// The character in it, from 1.
    pub column: usize,
    /// What is wrong, as a sentence without a full stop.
    pub says: String,
}

impl fmt::Display for Mistake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "in the CSS, line {}, character {}: {}",
            self.line, self.column, self.says
        )
    }
}

impl Mistake {
    /// What [`Display`](fmt::Display) wrote, read again, for whoever knows where in a longer text the CSS is.
    pub(crate) fn read(says: &str) -> Option<Self> {
        let (line, rest) = says.strip_prefix("in the CSS, line ")?.split_once(", character ")?;
        let (column, says) = rest.split_once(": ")?;
        Some(Self {
            line: line.parse().ok()?,
            column: column.parse().ok()?,
            says: says.to_owned(),
        })
    }
}

/// CSS that has been read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Sheet {
    /// It, for a page.
    pub css: String,
    /// The pictures in it.
    pub pictures: BTreeSet<Id>,
    /// The names of the font families in it, in lowercase, and other names that could be one.
    pub families: BTreeSet<String>,
    /// Whether something moves by itself, and nothing is said about people who want less motion.
    pub moves_for_all: bool,
}

/// The pictures of the library that a text of CSS uses, also when something else in it can't be read.
#[must_use]
pub fn pictures_in(text: &str) -> BTreeSet<Id> {
    fn collect(pieces: &[tree::Piece<'_>], found: &mut BTreeSet<Id>) {
        for piece in pieces {
            match &piece.is {
                tree::Is::One(Token::UnquotedUrl(text) | Token::QuotedString(text)) => {
                    if let Ok(address::Address::Picture(id)) = address::read(text) {
                        found.insert(id);
                    }
                }
                tree::Is::Block(_, inside) => collect(inside, found),
                _ => {}
            }
        }
    }
    let mut found = BTreeSet::new();
    if let Ok(pieces) = tree::read(&format!("{text}\n")) {
        collect(&pieces, &mut found);
    }
    found
}

/// The text without the pictures `gone`: nothing is shown where they were, and the rest stays as it was written.
#[must_use]
pub fn without_pictures(text: &str, gone: &BTreeSet<Id>) -> String {
    let mut text = text.to_owned();
    for id in gone {
        text = text.replace(&format!("{PICTURE}{id}"), "#gone");
    }
    text
}

/// The form that CSS is stored in: as it was written, with one kind of line end and no empty lines around it.
#[must_use]
pub fn stored(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace(['\r', '\u{c}'], "\n");
    let mut lines: Vec<&str> = text.trim_end().lines().map(str::trim_end).collect();
    while lines.first().is_some_and(|line| line.is_empty()) {
        lines.remove(0);
    }
    lines.join("\n")
}

/// Read CSS for a place. `address_of` gives the address of a picture, or `None` for one that is gone: nothing is shown for that.
///
/// # Errors
///
/// Returns the first thing in it that can't be there, with its line.
pub fn read(text: &str, place: Place<'_>, address_of: &dyn Fn(Id) -> Option<String>) -> Result<Sheet, Mistake> {
    if text.len() > place.most() {
        return Err(Mistake {
            line: 1,
            column: 1,
            says: format!("it takes {} bytes, and at most {} fit here", text.len(), place.most()),
        });
    }
    // A text that doesn't end is found by this line end.
    let text = format!("{text}\n");
    let wrong = |wrong: tree::Wrong| {
        let before = text.get(..wrong.at).unwrap_or_default();
        let line = before.rfind('\n').map_or(0, |at| at + 1);
        Mistake {
            line: before.matches('\n').count() + 1,
            column: before[line..].chars().count() + 1,
            says: wrong.says,
        }
    };
    let pieces = tree::read(&text).map_err(wrong)?;
    read::sheet(&text, &pieces, place, address_of).map_err(wrong)
}
