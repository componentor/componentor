//! Lists of entries.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde_json::{Map, Value as Json, json};

use super::body::actor_to_json;
use super::entry::{Version, subject};
use super::matches::{Found as FoundIn, folded, places};
use super::{Content, Host, past};
use crate::access::{Access, Action, Caller, Subject, roles};
use crate::content::fields::CONTENT;
use crate::content::{Draft, Post, PostStatus, post_type};
use crate::page::Page;
use crate::ports::Storage;
use crate::query::{Comparison, Cursor, Filter, Query, Target};
use crate::record::{FIELDS, Kind, Record, Scalar};
use crate::{Actor, Error, Id, LanguageTag, Result, Timestamp};

/// The most entries on one page of a list.
const MAX_LIMIT: u32 = 100;
/// The most rows to look at for one page. After that the page ends early, and the next one goes on.
pub(super) const MAX_LOOKED_AT: usize = 5_000;
/// How many rows to read at once.
const AT_ONCE: u32 = 50;
/// How many ids to read at once at most.
const MOST_AT_ONCE: u32 = 1_000;

/// The order of a list. Newest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    /// By when an entry or its working copy last changed.
    #[default]
    Changed,
    /// By when it was made.
    Created,
}

/// Which entries to list.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Find {
    /// The post type.
    pub post_type: String,
    /// Only entries with this status. Otherwise all that aren't in the trash.
    pub status: Option<PostStatus>,
    /// Only entries in this language.
    pub language: Option<LanguageTag>,
    /// Only entries by this author.
    pub author: Option<Id>,
    /// Only entries with changes that aren't published. Whoever can't see an entry's changes doesn't get it.
    pub changed: bool,
    /// Only entries with this in their title or slug, in any case.
    pub search: Option<String>,
    /// Look for `search` in the texts on the page too, and say where it is.
    pub in_texts: bool,
    /// Only entries with a list of the entries of this type on their page.
    pub lists: Option<String>,
    /// The order.
    pub sort: Sort,
    /// How many, 1 to 100. 20 when nobody says.
    pub limit: Option<u32>,
    /// Where the page before this one ended, from [`Found::next`].
    pub after: Option<String>,
    /// Where the page after this one began, from [`Found::previous`]. Not together with `after`.
    pub before: Option<String>,
}

/// An entry in a list.
#[derive(Debug, Clone, PartialEq)]
pub struct FoundEntry {
    /// The entry's id.
    pub id: Id,
    /// Its version.
    pub version: Version,
    /// The live entry.
    pub post: Post,
    /// The title of the working copy, or of the live entry when the caller may not see more.
    pub title: String,
    /// The slug, in the same way.
    pub slug: String,
    /// Whether it has changes that aren't published.
    pub unpublished_changes: bool,
    /// When it last changed.
    pub changed_at: Timestamp,
    /// Who changed it last, when the caller may see its history.
    pub changed_by: Option<Actor>,
    /// When it was made.
    pub created_at: Timestamp,
    /// What the caller may do with it.
    pub allowed: Vec<Action>,
    /// Where the search was found, when it was [in the texts](Find::in_texts) too.
    pub found_in: Option<FoundIn>,
}

impl FoundEntry {
    /// It as JSON, for the API.
    #[must_use]
    pub fn to_json(&self) -> Json {
        let mut json = json!({
            "id": self.id.to_string(),
            "version": self.version.to_string(),
            "type": self.post.post_type,
            "status": self.post.status.as_str(),
            "language": self.post.language.as_str(),
            "translation_group": self.post.translation_group.to_string(),
            "author": self.post.author_id.map(|id| id.to_string()),
            "title": self.title,
            "slug": self.slug,
            "unpublished_changes": self.unpublished_changes,
            "published_at": self.post.published_at.map(|at| at.unix_millis()),
            "changed_at": self.changed_at.unix_millis(),
            "changed_by": self.changed_by.as_ref().map(actor_to_json),
            "created_at": self.created_at.unix_millis(),
            "allowed": self.allowed.iter().map(|action| action.as_str()).collect::<Json>(),
        });
        if let Some(found) = &self.found_in {
            json["found_in"] = found.places.iter().map(|place| place.to_json()).collect();
            json["places"] = found.count.into();
        }
        json
    }
}

/// One page of a list.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Found {
    /// The entries. Can be fewer than asked for while there are more.
    pub entries: Vec<FoundEntry>,
    /// Where the next page starts. `None` when this is the last.
    pub next: Option<String>,
    /// Where the page before this one ends. `None` when this is the first.
    pub previous: Option<String>,
}

impl Found {
    /// It as JSON, for the API.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({
            "entries": self.entries.iter().map(FoundEntry::to_json).collect::<Json>(),
            "next": self.next,
            "previous": self.previous,
        })
    }
}

/// A place in a list: a time, and an id for entries of the same time. Later in time comes first.
pub(super) type Place = (Timestamp, Id);

/// Which way a list is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Way {
    /// From new to old, as it's shown.
    Down,
    /// From old to new, to find what is before a place.
    Up,
}

impl Way {
    /// The place that comes first this way.
    fn first(self, one: Option<Place>, other: Option<Place>) -> Option<Place> {
        match (one, other) {
            (Some(one), Some(other)) if self == Self::Up => Some(one.min(other)),
            (one, other) => one.max(other),
        }
    }
}

/// Where an entry is in the list.
const fn place_of(sort: Sort, entry: &FoundEntry) -> Place {
    match sort {
        Sort::Changed => (entry.changed_at, entry.id),
        Sort::Created => (entry.created_at, entry.id),
    }
}

pub(super) fn write_place((at, id): Place) -> String {
    format!("{}.{id}", at.unix_millis())
}

fn read_place(text: &str) -> Result<Place> {
    let place = text.split_once('.').and_then(|(millis, id)| {
        let millis = millis.parse::<i64>().ok()?;
        Some((Timestamp::from_unix_millis(millis), id.parse::<Id>().ok()?))
    });
    place.ok_or_else(|| {
        Error::Invalid("`after` and `before` must be the `next` and the `previous` of another page".into())
    })
}

/// How many to show on a page.
pub(super) fn page_size(asked: Option<u32>) -> Result<usize> {
    let limit = asked.unwrap_or(20);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(Error::Invalid(format!("`limit` must be 1 to {MAX_LIMIT}")));
    }
    Ok(limit as usize)
}

/// Where a page starts, and which way it goes from there.
pub(super) fn way_and_place(after: Option<&str>, before: Option<&str>) -> Result<(Way, Option<Place>)> {
    Ok(match (after, before) {
        (Some(_), Some(_)) => return Err(Error::Invalid("use `after` or `before`, not both".into())),
        (_, Some(before)) => (Way::Up, Some(read_place(before)?)),
        (after, None) => (Way::Down, after.map(read_place).transpose()?),
    })
}

/// What to search for, from what someone typed.
pub(super) fn search_for(typed: &str) -> Result<Option<String>> {
    // Nobody types control characters, and PostgreSQL can't even ask for some of them.
    let text = typed.replace(char::is_control, " ").trim().to_owned();
    if text.chars().count() > 200 {
        return Err(Error::Invalid("search for at most 200 characters".into()));
    }
    Ok(Some(text).filter(|text| !text.is_empty()))
}

/// Which entries belong in a list.
pub(super) struct Of<'a> {
    /// The types of them.
    pub(super) types: BTreeSet<&'a str>,
    /// The rest of what was asked for.
    pub(super) find: &'a Find,
    /// Only those that the caller may see the history of.
    pub(super) with_history: bool,
}

impl<'a> Of<'a> {
    fn one(find: &'a Find) -> Self {
        Self {
            types: BTreeSet::from([find.post_type.as_str()]),
            find,
            with_history: false,
        }
    }
}

/// Rows in the order of the list, read a few at a time.
pub(super) struct Rows {
    query: Query,
    /// The column with the time.
    column: &'static str,
    ready: VecDeque<(Place, Id)>,
    records: BTreeMap<Id, Record>,
    /// Whether there are no more to read.
    done: bool,
    /// For a search in the texts.
    sparse: Option<Sparse>,
}

/// How rows are read when the database may find many that don't belong in the list. Some databases look through all
/// texts for each page of rows. So the ids are read many at a time, and the rows themselves, which can be large, a few.
struct Sparse {
    ids: VecDeque<Id>,
    /// How many ids to read next.
    at_once: u32,
    /// The place of the last row.
    last: Option<Place>,
}

impl Rows {
    pub(super) fn new(query: Query, column: &'static str, way: Way, from: Option<Place>) -> Self {
        let mut query = query.order_by(column, way == Way::Down).limit(AT_ONCE);
        if let Some((at, id)) = from {
            query = query.after(Cursor(vec![Scalar::Timestamp(at), Scalar::Id(id)]));
        }
        Self {
            query,
            column,
            ready: VecDeque::new(),
            records: BTreeMap::new(),
            done: false,
            sparse: None,
        }
    }

    /// The same for a search in the texts, from the place where the others start.
    fn sparse(query: Query, column: &'static str, way: Way, from: Option<Place>) -> Self {
        let sparse = Sparse {
            ids: VecDeque::new(),
            at_once: AT_ONCE,
            last: from,
        };
        Self {
            sparse: Some(sparse),
            ..Self::new(query, column, way, from)
        }
    }

    pub(super) async fn first<S: Storage>(&mut self, storage: &S) -> Result<Option<Place>> {
        if self.sparse.is_some() {
            self.read_sparse(storage).await?;
        } else if self.ready.is_empty() && !self.done {
            let page = storage.query(&self.query).await?;
            self.records.clear();
            for record in page.records {
                self.ready.push_back((self.place(&record), record.id));
                self.records.insert(record.id, record);
            }
            match page.next {
                Some(next) => self.query = self.query.clone().after(next),
                None => self.done = true,
            }
        }
        Ok(self.ready.front().map(|(place, _)| *place))
    }

    fn place(&self, record: &Record) -> Place {
        let at = if self.column == "created_at" {
            record.created_at
        } else {
            record.updated_at
        };
        (at, record.id)
    }

    /// Read until something is ready, or there's no more.
    async fn read_sparse<S: Storage>(&mut self, storage: &S) -> Result<()> {
        let Some(mut sparse) = self.sparse.take() else {
            return Ok(());
        };
        let down = self.query.order.first().is_some_and(|key| key.descending);
        while self.ready.is_empty() && !(self.done && sparse.ids.is_empty()) {
            if sparse.ids.is_empty() {
                let mut query = self.query.clone().limit(sparse.at_once);
                if let Some((at, id)) = sparse.last {
                    query = query.after(Cursor(vec![Scalar::Timestamp(at), Scalar::Id(id)]));
                }
                let rows = storage.rows(&query, &[]).await?;
                self.done = rows.len() < sparse.at_once as usize;
                sparse.at_once = (sparse.at_once * 4).min(MOST_AT_ONCE);
                sparse.ids = rows.into_iter().map(|row| row.id).collect();
            }
            let next = sparse.ids.len().min(AT_ONCE as usize);
            let ids: Vec<Id> = sparse.ids.drain(..next).collect();
            self.records.clear();
            let mut found = with_ids(storage, self.query.kind, ids).await?;
            found.sort_by_key(|record| self.place(record));
            if down {
                found.reverse();
            }
            for record in found {
                let place = self.place(&record);
                // One that was changed just now is somewhere else, and doesn't take the list back there.
                if sparse
                    .last
                    .is_some_and(|last| if down { place >= last } else { place <= last })
                {
                    continue;
                }
                sparse.last = Some(place);
                self.ready.push_back((place, record.id));
                self.records.insert(record.id, record);
            }
        }
        self.sparse = Some(sparse);
        Ok(())
    }

    pub(super) fn take(&mut self) -> Option<Record> {
        let (_, id) = self.ready.pop_front()?;
        self.records.remove(&id)
    }
}

/// The records of `kind` with these ids, at most [`AT_ONCE`], in no order.
async fn with_ids<S: Storage>(storage: &S, kind: Kind, ids: impl IntoIterator<Item = Id>) -> Result<Vec<Record>> {
    let query = Query::new(kind).filter(Filter::In {
        target: Target::Column("id".into()),
        values: ids.into_iter().map(Scalar::Id).collect(),
    });
    Ok(storage.query(&query.limit(AT_ONCE)).await?.records)
}

/// The other half of the entries in [`Rows`]: the working copies of posts, or the posts of working copies. They are read
/// together, because a search can look at thousands of entries.
struct Others {
    kind: Kind,
    known: BTreeMap<Id, Option<Record>>,
}

impl Others {
    const fn new(kind: Kind) -> Self {
        Self {
            kind,
            known: BTreeMap::new(),
        }
    }

    /// The one with `id`, read along with those of the `rows` that come next.
    async fn take<S: Storage>(&mut self, storage: &S, id: Id, rows: &Rows) -> Result<Option<Record>> {
        if let Some(known) = self.known.remove(&id) {
            return Ok(known);
        }
        let next = rows.ready.iter().map(|(_, id)| *id);
        self.known = next.chain([id]).map(|id| (id, None)).collect();
        for record in with_ids(storage, self.kind, self.known.keys().copied()).await? {
            self.known.insert(record.id, Some(record));
        }
        Ok(self.known.remove(&id).flatten())
    }
}

impl<S: Storage, H: Host> Content<'_, S, H> {
    /// List or search the entries of one type. The caller only gets the ones they may read.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not list, and [`Error::Invalid`] when something asked for
    /// doesn't exist.
    pub async fn list(&self, caller: &Caller, find: &Find) -> Result<Found> {
        let access = self.access(caller).await?;
        access.check(Action::Find, &Subject::of_type(&find.post_type))?;
        post_type::find(self.storage, &find.post_type).await?;
        self.listed(&access, Of::one(find)).await
    }

    /// The entries of all of these types that changed last, among those that the caller may see the history of. It takes as many
    /// questions to the storage for a hundred types as for one, so nobody asks for each by itself. `find` is as for a
    /// [`list`](Self::list), without its type.
    ///
    /// # Errors
    ///
    /// As [`list`](Self::list).
    pub async fn newest(&self, caller: &Caller, types: &[&str], find: &Find) -> Result<Vec<FoundEntry>> {
        let access = self.access(caller).await?;
        for ty in types {
            access.check(Action::Find, &Subject::of_type(ty))?;
        }
        if types.is_empty() {
            return Ok(Vec::new());
        }
        let of = Of {
            types: types.iter().copied().collect(),
            find,
            with_history: true,
        };
        Ok(self.listed(&access, of).await?.entries)
    }

    async fn listed(&self, access: &Access, of: Of<'_>) -> Result<Found> {
        let find = of.find;
        let limit = page_size(find.limit)?;
        let (way, from) = way_and_place(find.after.as_deref(), find.before.as_deref())?;
        let search = find.search.as_deref().map(search_for).transpose()?.flatten();
        let search = search.as_deref();

        // Entries and working copies are two tables, each in its own order. They are read side by side, and an
        // entry counts at the later of its two times.
        let column = match find.sort {
            Sort::Changed => "updated_at",
            Sort::Created => "created_at",
        };
        let rows = if (find.in_texts && search.is_some()) || find.lists.is_some() {
            Rows::sparse
        } else {
            Rows::new
        };
        let mut posts = rows(posts_query(access, &of, search), column, way, from);
        let mut drafts = rows(drafts_query(find, search), column, way, from);
        let (mut drafts_of_posts, mut posts_of_drafts) = (Others::new(Kind::Draft), Others::new(Kind::Post));
        drafts.done = find.sort == Sort::Created;

        let mut entries: Vec<FoundEntry> = Vec::new();
        // The rows aren't read all at once. An entry that changes in between can come by at its old place only, because
        // what is at its new one was read before. So those wait here, by their new place, until they come by there. Or it
        // comes by at both, and counts once.
        let mut moved = BTreeMap::new();
        // The last place that was looked at, and whether there may be more behind it.
        let (mut last, mut more, mut looked_at) = (None, false, 0);
        loop {
            let (post, draft) = (posts.first(self.storage).await?, drafts.first(self.storage).await?);
            let Some(place) = way.first(post, draft) else {
                break;
            };
            if entries.len() == limit || looked_at == MAX_LOOKED_AT {
                more = true;
                break;
            }
            looked_at += 1;
            last = Some(place);
            let is_draft = draft == Some(place);
            let draft = if is_draft { drafts.take() } else { None };
            // Both can have changed at once, and it's one entry.
            let post = if post == Some(place) {
                posts.take()
            } else {
                posts_of_drafts.take(self.storage, place.1, &drafts).await?
            };
            let Some(post) = post else {
                continue; // It was deleted just now.
            };
            let draft = if is_draft {
                draft
            } else {
                drafts_of_posts.take(self.storage, place.1, &posts).await?
            };
            // An entry comes by twice when its working copy is newer than it, and counts at the later place.
            let Some(entry) = self.found(access, &of, search, &post, draft).await? else {
                continue;
            };
            if entries.iter().any(|shown| shown.id == entry.id) {
                continue;
            }
            let its_own = place_of(find.sort, &entry);
            if its_own == place {
                moved.retain(|_, other: &mut FoundEntry| other.id != entry.id);
                entries.push(entry);
            } else if its_own > place && (way == Way::Up || from.is_none_or(|from| its_own < from)) {
                moved.retain(|_, other| other.id != entry.id);
                moved.insert(its_own, entry);
                // No more than fit on the page, from where it starts.
                if moved.len() > limit {
                    match way {
                        Way::Down => moved.pop_first(),
                        Way::Up => moved.pop_last(),
                    };
                }
            }
        }
        if way == Way::Up && more {
            // The others are on the pages before this one.
            moved.retain(|place, _| last.is_some_and(|last| *place <= last));
        }
        if !moved.is_empty() {
            entries.extend(moved.into_values());
            entries.sort_by_key(|entry| place_of(find.sort, entry));
            if way == Way::Down {
                entries.reverse();
            }
            if entries.len() > limit {
                entries.truncate(limit);
                (last, more) = (entries.last().map(|entry| place_of(find.sort, entry)), true);
            }
        }
        let last = last.map(write_place);
        let first = entries.first().map(|entry| write_place(place_of(find.sort, entry)));
        Ok(match way {
            Way::Down => Found {
                entries,
                next: last.filter(|_| more),
                previous: find.after.clone().and_then(|after| first.or(Some(after))),
            },
            Way::Up => {
                entries.reverse();
                Found {
                    entries,
                    next: first.or_else(|| find.before.clone()),
                    previous: last.filter(|_| more),
                }
            }
        })
    }

    /// The entry for the list, if it belongs there.
    async fn found(
        &self,
        access: &Access,
        of: &Of<'_>,
        search: Option<&str>,
        record: &Record,
        draft: Option<Record>,
    ) -> Result<Option<FoundEntry>> {
        let find = of.find;
        let post = Post::from_record(record)?;
        let subject = subject(&post);
        let right_status = match find.status {
            Some(status) => post.status == status,
            None => post.status != PostStatus::Trash,
        };
        let right_language = find.language.as_ref().is_none_or(|language| post.language == *language);
        if !of.types.contains(post.post_type.as_str())
            || find.author.is_some_and(|author| post.author_id != Some(author))
            || !right_status
            || !right_language
            || access.check(Action::Read, &subject).is_err()
        {
            return Ok(None);
        }
        // Who can't see the working copy isn't told that there is one.
        let sees_changes = access.check(Action::History, &subject).is_ok();
        let draft = draft.filter(|_| sees_changes);
        if (find.changed && draft.is_none()) || (of.with_history && !sees_changes) {
            return Ok(None);
        }
        // Only a search for something on the page reads it. One that can't be read has nothing to find there.
        let in_texts = find.in_texts && search.is_some();
        let page = |fields: &Map<String, Json>| {
            let page = fields.get(CONTENT).filter(|_| in_texts || find.lists.is_some());
            page.and_then(|page| Page::from_json(page, &self.elements).ok())
                .unwrap_or_default()
        };
        let (title, slug, page) = match &draft {
            None => (post.title.clone(), post.slug.clone(), page(&post.fields)),
            Some(draft) => {
                let draft = Draft::from_record(draft)?;
                if draft.base_version == record.version {
                    let page = page(&draft.fields);
                    (draft.title, draft.slug, page)
                } else {
                    let body = past::rebased(self.storage, &self.elements, &draft, &post, record.version).await?;
                    (body.title, body.slug, body.page)
                }
            }
        };
        if let Some(wanted) = &find.lists
            && !page.lists().iter().any(|list| list.ty == *wanted)
        {
            return Ok(None);
        }
        let mut found_in = None;
        if let Some(search) = search {
            if in_texts {
                let found = places(&folded(search), &title, &slug, &page);
                if found.count == 0 {
                    return Ok(None);
                }
                found_in = Some(found);
            } else {
                let wanted = folded(search);
                if !folded(&title).contains(&wanted) && !folded(&slug).contains(&wanted) {
                    return Ok(None);
                }
            }
        }
        let draft_changed = draft.as_ref().map(|draft| draft.updated_at);
        let changed_by = if sees_changes {
            let newest = if draft_changed.is_some_and(|at| at >= record.updated_at) {
                Kind::Draft
            } else {
                Kind::Post
            };
            let mut history = self.storage.history(newest, post.id).await?;
            history.pop().map(|last| last.actor)
        } else {
            None
        };
        Ok(Some(FoundEntry {
            id: post.id,
            version: Version {
                live: record.version,
                draft: draft.as_ref().map(|draft| draft.version),
            },
            title,
            slug,
            unpublished_changes: draft.is_some(),
            changed_at: draft_changed.map_or(record.updated_at, |at| at.max(record.updated_at)),
            changed_by,
            created_at: record.created_at,
            allowed: access.allowed(&subject),
            found_in,
            post,
        }))
    }
}

/// The rows of `posts` that can be in the list. [`Content::found`] has the last word.
pub(super) fn posts_query(access: &Access, of: &Of<'_>, search: Option<&str>) -> Query {
    let find = of.find;
    let of_types = |types: &[&str]| Filter::In {
        target: Target::Column("type".into()),
        values: types.iter().map(|ty| Scalar::Text((*ty).to_owned())).collect(),
    };
    let mut query = Query::new(Kind::Post).filter(of_types(&of.types.iter().copied().collect::<Vec<_>>()));
    let status = |status: PostStatus, comparison| Filter::Compare {
        target: Target::Column("status".into()),
        comparison,
        value: Scalar::Text(status.as_str().into()),
    };
    query = query.filter(match find.status {
        Some(wanted) => status(wanted, Comparison::Eq),
        None => status(PostStatus::Trash, Comparison::Ne),
    });
    if let Some(language) = &find.language {
        query = query.column_eq("language", Scalar::Text(language.as_str().into()));
    }
    if let Some(author) = find.author {
        query = query.column_eq("author_id", Scalar::Id(author));
    }
    if find.changed {
        query = query.filter(Filter::HasDraft(None));
    }
    let (all, others): (Vec<&str>, Vec<&str>) = of
        .types
        .iter()
        .partition(|ty| access.has(&roles::capability("edit_others", ty)));
    if !others.is_empty() {
        // Of those, what everybody can see and what is theirs. Only theirs have a history for them.
        let mut seen = vec![
            of_types(&all),
            Filter::Compare {
                target: Target::Column("author_id".into()),
                comparison: Comparison::Eq,
                value: Scalar::Id(access.user()),
            },
        ];
        if !of.with_history {
            seen.push(status(PostStatus::Publish, Comparison::Eq));
        }
        query = query.filter(Filter::Any(seen));
    }
    if let Some(search) = search {
        query = query.filter(Filter::Any(vec![
            contains(find, search),
            Filter::HasDraft(Some(Box::new(contains(find, search)))),
        ]));
    }
    if let Some(ty) = &find.lists {
        query = query.filter(Filter::Any(vec![
            names(ty),
            Filter::HasDraft(Some(Box::new(names(ty)))),
        ]));
    }
    query
}

/// What has this name somewhere in its content.
fn names(ty: &str) -> Filter {
    Filter::MayContain {
        column: FIELDS.into(),
        text: ty.into(),
    }
}

fn drafts_query(find: &Find, search: Option<&str>) -> Query {
    let mut query = Query::new(Kind::Draft);
    if let Some(search) = search {
        query = query.filter(contains(find, search));
    }
    if let Some(ty) = &find.lists {
        query = query.filter(names(ty));
    }
    query
}

fn contains(find: &Find, text: &str) -> Filter {
    let may = |column: &str| Filter::MayContain {
        column: column.into(),
        text: text.into(),
    };
    let mut any = vec![may("title"), may("slug")];
    if find.in_texts {
        any.push(may(FIELDS));
    }
    Filter::Any(any)
}
