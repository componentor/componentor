//! What an entry is called where visitors, search engines and other programs see it, also when nobody gave it a title
//! (record 0005).
//!
//! It's the title, or else the first heading that everyone sees on the page. The front page is the site itself, so without a
//! title it's called what the site is called, and that is for whoever shows it to say: here it has no name then.

use std::collections::BTreeMap;

use super::{Shown, Visitors};
use crate::content::Post;
use crate::content::fields::CONTENT;
use crate::page::{Elements, Page};
use crate::ports::Storage;
use crate::query::{Filter, MAX_LIMIT, Query, Target};
use crate::record::{Kind, Scalar};
use crate::{Id, Result, Row};

/// The title, or else the first heading of the page. `None` when there's neither.
#[must_use]
pub fn called(title: &str, page: &Page) -> Option<String> {
    if title.trim().is_empty() {
        page.first_heading()
    } else {
        Some(title.to_owned())
    }
}

/// The same of an entry whose page nobody has read yet. A page that can't be read has no heading.
pub(super) fn called_in(post: &Post, elements: &Elements) -> Option<String> {
    if !post.title.trim().is_empty() {
        return Some(post.title.clone());
    }
    let page = Page::from_json(post.fields.get(CONTENT)?, elements).ok()?;
    page.first_heading()
}

/// The last part of an address, for an entry that nothing else gives a name.
pub(super) fn end_of(address: &str) -> String {
    address.rsplit('/').next().unwrap_or_default().to_owned()
}

impl Shown {
    /// Whether what it's called is on the page itself, so that nobody has to say it above the page.
    #[must_use]
    pub fn says_title(&self) -> bool {
        self.page.has_title() || (!self.has_own_title && self.page.first_heading().is_some())
    }
}

impl<S: Storage> Visitors<'_, S> {
    /// What an entry is called in the window, in a search engine and where somebody shares it. `None` when only the name of the
    /// site says it.
    #[must_use]
    pub fn name<'s>(&self, shown: &'s Shown) -> Option<&'s str> {
        let is_site = self.is_front(&shown.post) && !shown.has_own_title;
        Some(shown.post.title.trim()).filter(|title| !is_site && !title.is_empty())
    }

    /// The same of rows with a `title`, each with its address: one that has neither a title nor a heading is called what its
    /// address ends with. `None` for a front page without a title. It only takes a question when some have no title.
    pub(super) async fn names<'r>(
        &self,
        rows: impl IntoIterator<Item = (&'r Row, &'r str)>,
    ) -> Result<Vec<Option<String>>> {
        let rows: Vec<_> = rows.into_iter().collect();
        let own = |row: &Row| {
            row.text("title")
                .filter(|title| !title.trim().is_empty())
                .map(str::to_owned)
        };
        let is_front = |id: Id| self.fronts.values().any(|front| *front == id);
        let nameless = rows.iter().map(|(row, _)| *row);
        let nameless: Vec<_> = nameless
            .filter(|row| own(row).is_none() && !is_front(row.id))
            .map(|row| Scalar::Id(row.id))
            .collect();
        let mut headings = BTreeMap::new();
        for some in nameless.chunks(MAX_LIMIT as usize) {
            let query = Query::new(Kind::Post)
                .filter(Filter::In {
                    target: Target::Column("id".into()),
                    values: some.to_vec(),
                })
                .limit(MAX_LIMIT);
            for record in self.storage.query(&query).await?.records {
                let post = Post::from_record(&record)?;
                headings.extend(called_in(&post, &self.elements).map(|heading| (post.id, heading)));
            }
        }
        let name = |(row, address): (&Row, &str)| {
            if own(row).is_some() || is_front(row.id) {
                return own(row);
            }
            Some(headings.remove(&row.id).unwrap_or_else(|| end_of(address)))
        };
        Ok(rows.into_iter().map(name).collect())
    }
}
