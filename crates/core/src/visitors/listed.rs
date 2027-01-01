//! What is published, as lists for programs that read the site: search engines, and those that answer questions (record 0016).
//! What somebody keeps out of search engines isn't in them. None of this reads what is on the pages, except to call one without a
//! title something.

use std::collections::BTreeSet;

use super::{Spot, Visitors, published};
use crate::content::fields::SEARCH_HIDDEN;
use crate::content::{PostStatus, template};
use crate::ports::Storage;
use crate::query::{Comparison, Filter, MAX_LIMIT, Query, Target};
use crate::record::{Kind, Scalar};
use crate::{Id, LanguageTag, Result, Row, Timestamp};

/// About how many addresses one part of the list has.
pub const PART: u32 = 500;
/// The most pages of a language in a short list, and the most of everything else.
const SHORT: (u32, u32) = (200, 100);

/// A published entry in a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// What it's called. Empty for a front page without a title, which is called what the site is.
    pub title: String,
    /// The name of its type.
    pub post_type: String,
    /// The language it's written in.
    pub language: LanguageTag,
    /// Its address on the site. Not encoded.
    pub address: String,
    /// When what visitors see last changed.
    pub changed: Timestamp,
}

/// Some of what is on the site in one language.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Listing {
    /// Pages, in their order.
    pub pages: Vec<Listed>,
    /// Everything else, newest first.
    pub others: Vec<Listed>,
}

impl<S: Storage> Visitors<'_, S> {
    /// Where each part of the list of everything starts. A site with nothing on it has no parts.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn list_parts(&self) -> Result<Vec<Id>> {
        self.storage.published_parts(PART).await
    }

    /// One part of everything that is published, from one of the [parts](Self::list_parts) to the next. What is the same in
    /// several languages is together, in the order of the languages.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn list_part(&self, from: Id, to: Option<Id>) -> Result<Vec<Vec<Listed>>> {
        let bound = |comparison, id| Filter::Compare {
            target: Target::Column("translation_group".into()),
            comparison,
            value: Scalar::Id(id),
        };
        let mut query = Query::new(Kind::Post)
            .column_eq("status", Scalar::Text(PostStatus::Publish.as_str().into()))
            .filter(bound(Comparison::Ge, from))
            .order_by("translation_group", false)
            .limit(MAX_LIMIT);
        if let Some(to) = to {
            query = query.filter(bound(Comparison::Lt, to));
        }
        let mut groups: Vec<(Id, Vec<Listed>)> = Vec::new();
        for (group, listed) in self.for_programs(&query, false).await? {
            match groups.last_mut() {
                Some((last, versions)) if *last == group => versions.push(listed),
                _ => groups.push((group, vec![listed])),
            }
        }
        let place = |tag: &LanguageTag| self.languages.iter().position(|language| language.tag == *tag);
        let in_order = |(_, mut versions): (Id, Vec<Listed>)| {
            versions.sort_by_key(|one| place(&one.language));
            versions
        };
        Ok(groups.into_iter().map(in_order).collect())
    }

    /// The languages that visitors find something in.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn with_something(&self) -> Result<Vec<LanguageTag>> {
        let mut found = Vec::new();
        for language in &self.languages {
            if self.has_pages(&language.tag).await? || self.has_posts(&language.tag).await? {
                found.push(language.tag.clone());
            }
        }
        Ok(found)
    }

    /// Where the newest posts are in each language that has any, or that has pages and the posts are in front. A page that is the
    /// front page is an entry like the others.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn lists(&self) -> Result<Vec<(LanguageTag, String)>> {
        let mut lists = Vec::new();
        for language in &self.languages {
            let tag = &language.tag;
            let is_in_front = self.front_page(tag).is_none();
            if self.has_posts(tag).await? || is_in_front && self.has_pages(tag).await? {
                lists.extend(self.posts(tag).map(|address| (tag.clone(), address)));
            }
        }
        Ok(lists)
    }

    /// The pages of a language and the newest of everything else, for a list that somebody reads from the top.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn listing(&self, tag: &LanguageTag) -> Result<Listing> {
        let (pages, others) = SHORT;
        let pages = published("page", tag).order_by("menu_order", false).limit(pages);
        let others = Query::new(Kind::Post)
            .column_eq("status", Scalar::Text(PostStatus::Publish.as_str().into()))
            .column_eq("language", Scalar::Text(tag.as_str().to_owned()))
            .filter(isnt("page"))
            .filter(isnt(template::TYPE))
            .filter(Filter::IsNotNull(Target::Column("published_at".into())))
            .order_by("published_at", true)
            .limit(others);
        let only = |listed: Vec<(Id, Listed)>| listed.into_iter().map(|(_, one)| one).collect();
        Ok(Listing {
            pages: only(self.for_programs(&pages, true).await?),
            others: only(self.for_programs(&others, true).await?),
        })
    }

    /// What search engines may know of what `query` finds, each with its translation group. Only a list with names says what one is
    /// called that has no title.
    async fn for_programs(&self, query: &Query, has_names: bool) -> Result<Vec<(Id, Listed)>> {
        let columns = [
            "title",
            "type",
            "language",
            "slug",
            "parent_id",
            "translation_group",
            "updated_at",
        ];
        let mut rows = self.storage.rows(query, &columns).await?;
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        let hidden = self.hidden(query.clone()).await?;
        rows.retain(|row| !hidden.contains(&row.id));
        let spots = rows.iter().map(|row| Ok(Spot::of(row, language_of(row)?)));
        let addresses = self.addresses(spots.collect::<Result<_>>()?).await?;
        let there = rows.iter().zip(&addresses);
        let there: Vec<_> = there
            .filter_map(|(row, address)| Some((row, address.as_deref()?)))
            .collect();
        let names = if has_names {
            self.names(there.iter().copied()).await?
        } else {
            vec![None; there.len()]
        };
        let mut listed = Vec::new();
        for ((row, address), name) in there.into_iter().zip(names) {
            let Some(group) = row.id_in("translation_group") else {
                continue;
            };
            let text = |column| row.text(column).unwrap_or_default().to_owned();
            let changed = match row.values.get("updated_at") {
                Some(Scalar::Timestamp(at)) => *at,
                _ => continue,
            };
            let one = Listed {
                title: name.unwrap_or_else(|| text("title")),
                post_type: text("type"),
                language: language_of(row)?,
                address: address.to_owned(),
                changed,
            };
            listed.push((group, one));
        }
        Ok(listed)
    }

    /// Which of the entries that `query` finds are kept out of search engines.
    pub(super) async fn hidden(&self, query: Query) -> Result<BTreeSet<Id>> {
        let query = query.field_eq(SEARCH_HIDDEN, Scalar::Bool(true));
        let rows = self.storage.rows(&query, &[]).await?;
        Ok(rows.into_iter().map(|row| row.id).collect())
    }
}

/// Everything but one type.
fn isnt(ty: &str) -> Filter {
    Filter::Compare {
        target: Target::Column("type".into()),
        comparison: Comparison::Ne,
        value: Scalar::Text(ty.into()),
    }
}

fn language_of(row: &Row) -> Result<LanguageTag> {
    row.text("language").unwrap_or_default().parse()
}
