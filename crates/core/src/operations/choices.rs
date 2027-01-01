//! The entries of many types at once, to choose one from: for an item in a menu, or for a link.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;

use super::entry::subject;
use super::find::{MAX_LOOKED_AT, Of, posts_query, search_for};
use super::matches::folded;
use super::{Content, Host};
use crate::access::{Access, Action, Caller, Subject, roles};
use crate::content::{Post, PostStatus};
use crate::operations::Find;
use crate::ports::{CopyOutline, Outline, Storage};
use crate::record::{FIELDS, Kind, Record, Scalar};
use crate::{LanguageTag, Result, Timestamp};

/// How many more of each type to read when too few of those that were read belong there.
const MORE: u32 = 8;

/// An entry that someone can choose.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// The live entry, without its fields.
    pub post: Post,
    /// The title of the working copy, or of the live entry when the caller may not see more.
    pub title: String,
    /// The slug, in the same way.
    pub slug: String,
    /// Whether it has changes that aren't published.
    pub unpublished_changes: bool,
    changed_at: Timestamp,
}

/// The entries of a type that changed last.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Choices {
    /// The entries, newest first.
    pub entries: Vec<Choice>,
    /// Whether there are more than these.
    pub more: bool,
}

impl<S: Storage, H: Host> Content<'_, S, H> {
    /// The entries of each of these types that changed last, among those that the caller may read, by the name of the type. A
    /// type without any isn't there. They are what a [`list`](Self::list) of the type begins with, without what is in them.
    ///
    /// `limit` is how many of each type to give at most. It takes as many questions to the storage for a hundred types as for one,
    /// so nobody asks for each by itself.
    ///
    /// # Errors
    ///
    /// As [`list`](Self::list).
    pub async fn choices(
        &self,
        caller: &Caller,
        types: &[&str],
        language: Option<&LanguageTag>,
        search: &str,
        limit: usize,
    ) -> Result<BTreeMap<String, Choices>> {
        let access = self.access(caller).await?;
        for ty in types {
            access.check(Action::Find, &Subject::of_type(ty))?;
        }
        let search = search_for(search)?;
        let find = Find {
            language: language.cloned(),
            ..Find::default()
        };
        let mut found = BTreeMap::new();
        // Somebody who can't change what others write sees only their own working copies, so those types are asked for by themselves.
        let (all, own): (BTreeSet<&str>, BTreeSet<&str>) = types
            .iter()
            .partition(|ty| access.has(&roles::capability("edit_others", ty)));
        for (mut types, copies_by) in [(all, None), (own, Some(access.user()))] {
            // One more than asked for, to know whether there are more. A database finds too much at times, such as for a letter
            // that it knows in one case only. Then there's another question, for the types that have too few.
            let mut most = u32::try_from(limit).unwrap_or(u32::MAX) + 1;
            while !types.is_empty() {
                let of = Of {
                    types: types.clone(),
                    find: &find,
                    with_history: false,
                };
                let query = posts_query(&access, &of, search.as_deref());
                let mut read: BTreeMap<String, (usize, Vec<Choice>)> = BTreeMap::new();
                for outline in self.storage.newest_of_each(&query, most, copies_by).await? {
                    let post = post_of(&outline)?;
                    let (rows, entries) = read.entry(post.post_type.clone()).or_default();
                    *rows += 1;
                    entries.extend(choice(&access, post, outline, &find, search.as_deref())?);
                }
                types.retain(|ty| {
                    let (rows, mut entries) = read.remove(*ty).unwrap_or_default();
                    let is_all = rows < most as usize;
                    if !is_all && entries.len() <= limit && (most as usize) < MAX_LOOKED_AT {
                        return true;
                    }
                    let more = !is_all || entries.len() > limit;
                    entries.sort_by_key(|entry| std::cmp::Reverse((entry.changed_at, entry.post.id)));
                    entries.truncate(limit);
                    if more || !entries.is_empty() {
                        found.insert((*ty).to_owned(), Choices { entries, more });
                    }
                    false
                });
                most = (most * MORE).min(u32::try_from(MAX_LOOKED_AT).unwrap_or(u32::MAX));
            }
        }
        Ok(found)
    }
}

fn post_of(outline: &Outline) -> Result<Post> {
    let record = Record::new(Kind::Post, outline.entry.id).with(FIELDS, Scalar::Json(json!({})));
    let columns = outline.entry.values.iter().filter(|(name, _)| *name != "updated_at");
    Post::from_record(&columns.fold(record, |record, (name, value)| record.with(name, value.clone())))
}

/// The entry, if it belongs there.
fn choice(access: &Access, post: Post, outline: Outline, find: &Find, search: Option<&str>) -> Result<Option<Choice>> {
    let subject = subject(&post);
    if post.status == PostStatus::Trash
        || find
            .language
            .as_ref()
            .is_some_and(|language| post.language != *language)
        || access.check(Action::Read, &subject).is_err()
    {
        return Ok(None);
    }
    // Who can't see the working copy isn't told that there is one.
    let copy = outline.copy.filter(|_| access.check(Action::History, &subject).is_ok());
    let Some(Scalar::Timestamp(changed_at)) = outline.entry.values.get("updated_at").cloned() else {
        return Err(crate::Error::Invalid("an entry without a time".into()));
    };
    let changed_at = copy.as_ref().map_or(changed_at, |copy| copy.updated_at.max(changed_at));
    let unpublished_changes = copy.is_some();
    let (title, slug) = match copy {
        Some(copy) => called(copy, &post)?,
        None => (post.title.clone(), post.slug.clone()),
    };
    if let Some(search) = search.map(folded)
        && !folded(&title).contains(&search)
        && !folded(&slug).contains(&search)
    {
        return Ok(None);
    }
    Ok(Some(Choice {
        post,
        title,
        slug,
        unpublished_changes,
        changed_at,
    }))
}

/// The title and the slug of a working copy, over the live entry. What nobody changed in the copy is as it's live now.
fn called(copy: CopyOutline, live: &Post) -> Result<(String, String)> {
    let Some(base) = copy.base.as_ref().map(Record::from_snapshot).transpose()? else {
        return Ok((copy.title, copy.slug));
    };
    let base = Post::from_record(&base)?;
    let over = |copy: String, base: &str, live: &str| if copy == base { live.to_owned() } else { copy };
    Ok((
        over(copy.title, &base.title, &live.title),
        over(copy.slug, &base.slug, &live.slug),
    ))
}
