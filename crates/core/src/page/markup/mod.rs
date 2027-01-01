//! A page as text that people and AI tools can read and write (record 0005, decision 10b).
//!
//! ```html
//! <section style="background: color.surface; paddingBlock: space.16" style.phone="paddingBlock: space.10">
//!   <heading level="1">Bread that takes its time</heading>
//!   <paragraph>We bake <b>on the corner</b> by the harbour.</paragraph>
//!   <button link="/order" icon="basket">Order for tomorrow</button>
//! </section>
//! ```
//!
//! It's another way to write the tree of a page, and nothing beside it: the elements have the names, the settings and the
//! styles that they have everywhere else, and what is saved is still the tree.
//!
//! | Text | What it is |
//! |---|---|
//! | `<heading …>…</heading>`, `<divider/>` | An element of ours. One from a pack has its name first: `<acme:note>`. |
//! | `level="2"`, `ordered` | A setting. Without a value it's yes. What is left out is as it always starts. |
//! | `style="gap: space.4; columns: 3"` | Its look on every width. `style.tablet` and `style.phone` are for narrower ones. |
//! | `motion="seen: fade; each: true"` | How it moves: when it's seen, while somebody scrolls, and when they point at it. |
//! | `class="card"`, `css="&:hover { … }"` | Names of one's own, and [CSS](crate::css) for this element. |
//! | `<css>header { … }</css>` | CSS for the whole page. It's as in a file of its own: nothing in it is written another way. |
//! | `id="k3v9x2m7qa"`, `version="1"` | Which element it is, and in which version. Both can be left out. |
//! | `<b>`, `<i>`, `<a href="/about">`, `<br>` | Inside a text, such as that of a paragraph. |
//! | `&amp;` `&lt;` `&gt;` `&quot;` `&nbsp;` `&#8217;` | Characters that would mean something else, or that can't be seen. |
//! | `speed=3`, `list={[1, 2]}`, `more.settings={{…}}`, `<slot name="aside">` | What only elements have that the site doesn't know. |
//!
//! - **Space:** a line break in the text, with the spaces around it, is one space, and none at the beginning and the end. So a
//!   long text can be on several lines. `<br>` is a real one. Other spaces are part of the text.
//! - **There and back is the same page,** also for elements and styles that this version doesn't know.
//! - **Text becomes [edits](super::Edit)** when it's saved: [`Page::edits_from_text`]. So it has the same checks as
//!   everything else, and can't do more. What is wrong is said with its line, and then nothing has happened.

mod matching;
mod plan;
mod read;
#[cfg(test)]
mod tests;
mod write;

use std::collections::BTreeMap;

use serde_json::{Map, Value as Json};

use super::{BlockId, Edit, Edited, Elements, Page, check_new};
use crate::ports::Rng;
use crate::{Error, Result};
use read::Source;

/// The most bytes that a page takes as text. No page needs more, whatever is on it.
const MAX_TEXT: usize = 6 * super::MAX_BYTES;

/// The same text for the same JSON. Whether its names are in order depends on what else a program has in it, so the same page
/// would read differently in the browser and on the server without this.
fn same_order(all: Map<String, Json>) -> String {
    let mut all = Json::Object(all);
    all.sort_all_objects();
    all.to_string()
}

/// Where an element of a text begins, in bytes, and the CSS in it.
#[derive(Debug, Clone, Copy, Default)]
struct Begins {
    at: usize,
    css: Option<usize>,
}

/// Where each element of a text begins.
type Places = BTreeMap<BlockId, Begins>;

/// Where an element is in a text: its lines, from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lines {
    /// The element.
    pub id: BlockId,
    /// The line that it begins on.
    pub first: usize,
    /// The line that it ends on.
    pub last: usize,
}

impl Page {
    /// The page as text. The ids are only needed for someone who changes it, and even then only to be sure.
    #[must_use]
    pub fn to_text(&self, with_ids: bool) -> String {
        write::page(self, with_ids).0
    }

    /// The same without the ids, and which lines each element takes in it.
    #[must_use]
    pub fn to_text_and_lines(&self) -> (String, Vec<Lines>) {
        write::page(self, false)
    }

    /// The edits that make this page into `other`, where elements with the same id are the same.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`](crate::Error::Invalid) when nobody could have made it, such as a new element that the site doesn't know.
    pub fn edits_to(&self, other: &Self) -> Result<Vec<Edit>> {
        plan::edits(self, other, &|_, error| error.clone())
    }

    /// Read a page as it's written by [`to_text`](Self::to_text). An element without an id gets one.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`](crate::Error::Invalid) with the line of the first thing that is wrong, and what is allowed instead.
    pub fn from_text(text: &str, elements: &Elements, rng: &impl Rng) -> Result<Self> {
        let source = Source::new(text)?;
        let mut nodes = source.nodes(elements)?;
        read::name(&mut nodes, rng)?;
        Ok(source.build(&nodes, elements)?.0)
    }

    /// The same, for a page that someone sends in to be saved, as [`from_new_json`](Self::from_new_json).
    ///
    /// # Errors
    ///
    /// As [`from_text`](Self::from_text).
    pub fn from_new_text(text: &str, elements: &Elements, rng: &impl Rng) -> Result<Self> {
        let source = Source::new(text)?;
        let mut nodes = source.nodes(elements)?;
        read::name(&mut nodes, rng)?;
        let (mut page, places) = source.build(&nodes, elements)?;
        for element in page.elements() {
            check_new(&mut element.bare(), elements).map_err(|error| source.about(&places, element.id, &error))?;
        }
        page.root
            .iter_mut()
            .try_for_each(|element| check_new(element, elements))?;
        Ok(page)
    }

    /// What someone did who changed this page as text: edits that make it the page in `text`. They are the same as from
    /// anyone who does it another way, so they can be done to a page that others have changed meanwhile.
    ///
    /// An element is the same as before when it has the same id. One without an id is compared with those that are here:
    /// what is said in it, and where it is.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`](crate::Error::Invalid) with the line of the first thing that is wrong, and what is allowed instead.
    pub fn edits_from_text(&self, text: &str, rng: &impl Rng) -> Result<Vec<Edit>> {
        Ok(self.edits_with_lines(text, rng)?.0)
    }

    /// The same, for somebody who sees the page and the text beside each other: with the lines that each element takes.
    ///
    /// # Errors
    ///
    /// As [`edits_from_text`](Self::edits_from_text).
    pub fn read_beside(&self, text: &str, rng: &impl Rng) -> Result<(Vec<Edit>, Vec<Lines>)> {
        let source = Source::new(text)?;
        let (mut nodes, page, places) = self.same_in(&source, rng)?;
        let edits = plan::edits(self, &page, &|id, error| source.about(&places, id, error))?;
        Ok((edits, source.lines(&mut nodes)))
    }

    /// This page after what someone did who changed it as text, starting from `base`. What others did since then stays.
    /// All of it is done, or nothing.
    ///
    /// # Errors
    ///
    /// As [`edits_from_text`](Self::edits_from_text), and when what others did makes it impossible, such as a new text
    /// in something that they removed.
    pub fn edited_as_text(&self, base: &Self, text: &str, rng: &impl Rng) -> Result<Edited> {
        let (mut edits, places) = base.edits_with_lines(text, rng)?;
        // Two who take away the same have both got what they wanted.
        edits.retain(|edit| !matches!(edit, Edit::Remove { block } if self.get(*block).is_none()));
        let source = Source::new(text)?;
        let blocks: Vec<_> = edits.iter().map(about).collect();
        let say = |number: usize, error: Error| match (&error, blocks[number]) {
            (Error::Invalid(_), Some(id)) => source.about(&places, id, &error),
            _ => error,
        };
        self.edited_saying(edits.iter().enumerate(), &say, rng)
    }

    fn edits_with_lines(&self, text: &str, rng: &impl Rng) -> Result<(Vec<Edit>, Places)> {
        let source = Source::new(text)?;
        let (_, page, places) = self.same_in(&source, rng)?;
        let edits = plan::edits(self, &page, &|id, error| source.about(&places, id, error))?;
        Ok((edits, places))
    }

    /// The elements in a text, where those that are on this page have the ids they have here.
    fn same_in(&self, source: &Source<'_>, rng: &impl Rng) -> Result<(Vec<read::Node>, Self, Places)> {
        let mut nodes = source.nodes(&self.elements)?;
        let is_written = source.known_here(&mut nodes, self)?;
        read::name(&mut nodes, rng)?;
        let (page, _) = source.build(&nodes, &self.elements)?;
        let same = matching::same(self, &page, &is_written);
        read::rename(&mut nodes, &same, self);
        let (mut page, places) = source.build(&nodes, &self.elements)?;
        page.take_examples_of(self);
        Ok((nodes, page, places))
    }
}

/// The element that an edit from a text is about. One that is taken away isn't in the text.
fn about(edit: &Edit) -> Option<BlockId> {
    match edit {
        Edit::Insert { block, .. } => block["id"].as_str()?.parse().ok(),
        Edit::ReplaceText { block, .. }
        | Edit::SetMarks { block, .. }
        | Edit::Set { block, .. }
        | Edit::SetStyle { block, .. }
        | Edit::Move { block, .. } => Some(*block),
        Edit::Duplicate { .. } | Edit::Wrap { .. } | Edit::Remove { .. } => None,
    }
}
