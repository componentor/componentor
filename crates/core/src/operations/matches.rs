//! Where a search is found in an entry.

use serde_json::{Value as Json, json};

use crate::page::{BlockId, Page};

/// The most places to show of one entry. All of them are counted.
const MOST_PLACES: usize = 5;
/// How many characters to show before and after what was found.
const AROUND: usize = 40;

/// Where a search was found in one entry.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Found {
    /// The first places, from the title down.
    pub places: Vec<FoundPlace>,
    /// How many texts have it, also those that aren't in `places`.
    pub count: usize,
}

/// One text that has what was searched for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundPlace {
    /// The element on the page. Otherwise it's in the title or the slug.
    pub block: Option<BlockId>,
    /// `title`, `slug` or `block`, as in [`Part`](super::Part).
    pub part: &'static str,
    /// The text around it.
    pub text: String,
}

impl FoundPlace {
    /// It as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let mut json = json!({ "part": self.part, "text": self.text });
        if let Some(block) = &self.block {
            json["block"] = block.as_str().into();
        }
        json
    }
}

/// A text with small letters, one for each character. So a place in it is the same place in the text, and it doesn't
/// depend on the language or the database.
pub(super) fn folded(text: &str) -> String {
    let small = |character: char| {
        let mut small = character.to_lowercase();
        match (small.next(), small.next()) {
            // Both are the same letter, and only one of them is ever at the end of a word.
            (Some('ς'), None) => 'σ',
            // The sign for kelvin isn't the letter k to a database.
            (Some(small), None) if character.is_ascii() || !small.is_ascii() => small,
            _ => character,
        }
    };
    text.chars().map(small).collect()
}

/// The text around the first place in `text` that has `wanted`, which is [folded].
fn around(text: &str, wanted: &str) -> Option<String> {
    let small = folded(text);
    let before = small[..small.find(wanted)?].chars().count();
    let from = before.saturating_sub(AROUND);
    let length = before - from + wanted.chars().count() + AROUND;
    let mut rest = text.chars().skip(from);
    let mut piece = String::from(if from > 0 { "…" } else { "" });
    piece.extend(rest.by_ref().take(length));
    if rest.next().is_some() {
        piece.push('…');
    }
    Some(piece)
}

/// The texts of an entry that have `wanted`, which is [folded]: its title, its slug, and what is on the page.
pub(super) fn places(wanted: &str, title: &str, slug: &str, page: &Page) -> Found {
    let mut found = Found::default();
    let mut look = |part, block, text: &str| {
        let Some(text) = around(text, wanted) else {
            return false;
        };
        found.count += 1;
        if found.places.len() < MOST_PLACES {
            found.places.push(FoundPlace { block, part, text });
        }
        true
    };
    look("title", None, title);
    look("slug", None, slug);
    for element in page.elements() {
        // An element counts once, also when both the description and the caption of a picture have it.
        let _ = element.words().any(|text| look("block", Some(element.id()), text));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{around, folded};

    #[test]
    fn letters_become_small_one_by_one() {
        assert_eq!(folded("ÆØÅ Blåbær 14%"), "æøå blåbær 14%");
        assert_eq!(folded("ΟΔΟΣ οδος"), "οδοσ οδοσ");
        for text in ["İstanbul", "\u{212a}elvin", "straße", "ŉ", "👩‍🍳 Å"] {
            assert_eq!(folded(text).chars().count(), text.chars().count(), "{text}");
        }
        assert_ne!(folded("\u{212a}"), "k");
    }

    #[test]
    fn a_piece_is_cut_between_characters() {
        assert_eq!(around("Åpent til 14", "åpent"), Some("Åpent til 14".into()));
        assert_eq!(around("Åpent til 14", "15"), None);
        let long = format!("{}İ Ærlig{}", "å".repeat(60), "ø".repeat(60));
        let expected = format!("…{}İ Ærlig{}…", "å".repeat(38), "ø".repeat(40));
        assert_eq!(around(&long, "ærlig"), Some(expected));
    }
}
