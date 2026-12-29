//! Reading how an entry was at many versions, without a query for each.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use serde_json::Value as Json;

use super::Version;
use super::body::Body;
use super::entry::State;
use crate::changeset::conflict;
use crate::content::{Draft, Post};
use crate::page::Elements;
use crate::ports::Storage;
use crate::record::{Kind, Record};
use crate::{Id, Result};

/// The most revisions of a kind that are read at once, and wait in memory until it's their turn.
const AT_ONCE: usize = 50;
/// The same in bytes, as JSON. How many revisions that is, the last one that was read says.
const BYTES_AT_ONCE: usize = 4 * 1024 * 1024;
/// How many live entries stay in memory: the one at hand, the one its working copy was made from, and the one before.
const LIVE: usize = 3;

/// A live entry as it was, and what it says.
pub(super) struct Live {
    post: Arc<Post>,
    pub body: Body,
}

impl Live {
    pub fn read(snapshot: &Json, elements: &Elements) -> Result<Self> {
        let post = Post::from_record(&Record::from_snapshot(snapshot)?)?;
        let body = Body::of_post(&post, elements)?;
        Ok(Self {
            post: post.into(),
            body,
        })
    }
}

/// Reads versions of an entry in an order that is known before. Then the revisions they are made of can be read a
/// number at a time, whichever way it goes through them, and only those.
pub(super) struct States<'a, S> {
    storage: &'a S,
    elements: &'a Elements,
    id: Id,
    /// The versions that are still to come.
    to_come: VecDeque<Version>,
    /// Snapshots that were read, for the versions to come.
    ahead: BTreeMap<(Kind, u64), Json>,
    /// How many to read at once.
    at_once: usize,
    /// The last live entries, newest use first. `None` for one that isn't kept.
    live: VecDeque<(u64, Option<Arc<Live>>)>,
    /// The last working copy. It's in several versions when what is live changes under it.
    draft: Option<(u64, Draft)>,
    last: Option<(Version, Arc<State>)>,
}

impl<'a, S: Storage> States<'a, S> {
    pub fn new(storage: &'a S, elements: &'a Elements, id: Id, versions: impl IntoIterator<Item = Version>) -> Self {
        Self {
            storage,
            elements,
            id,
            to_come: versions.into_iter().collect(),
            ahead: BTreeMap::new(),
            // Nobody knows yet how large they are.
            at_once: 1,
            live: VecDeque::new(),
            draft: None,
            last: None,
        }
    }

    /// The entry as it was at `version`, the next of those to come.
    pub async fn at(&mut self, version: Version) -> Result<Arc<State>> {
        debug_assert_eq!(self.to_come.front(), Some(&version), "it was said before");
        self.to_come.pop_front();
        if let Some((last, state)) = &self.last
            && *last == version
        {
            return Ok(Arc::clone(state));
        }
        // A save that took the place of one of them just now, so whoever asks starts over.
        let id = self.id;
        let gone = || conflict(Kind::Draft, id);
        let live = self.live(version.live).await?.ok_or_else(gone)?;
        let body = match version.draft {
            None => live.body.clone(),
            Some(number) => {
                let draft = match self.draft.take() {
                    Some((other, draft)) if other == number => draft,
                    _ => {
                        let snapshot = self.snapshot(Kind::Draft, number).await?.ok_or_else(gone)?;
                        Draft::from_record(&Record::from_snapshot(&snapshot)?)?
                    }
                };
                let base = match draft.base_version {
                    base if base == version.live => None,
                    base => self.live(base).await?,
                };
                let body = Body::of_draft(&draft, base.as_deref().map(|base| &base.body), &live.body)?;
                self.draft = Some((number, draft));
                body
            }
        };
        let state = Arc::new(State {
            post: Arc::clone(&live.post),
            body,
        });
        self.last = Some((version, Arc::clone(&state)));
        Ok(state)
    }

    async fn live(&mut self, number: u64) -> Result<Option<Arc<Live>>> {
        let known = self.live.iter().position(|(other, _)| *other == number);
        let live = match known.and_then(|index| self.live.remove(index)) {
            Some((_, live)) => live,
            None => match self.snapshot(Kind::Post, number).await? {
                Some(snapshot) => Some(Arc::new(Live::read(&snapshot, self.elements)?)),
                None => None,
            },
        };
        self.live.push_front((number, live.clone()));
        self.live.truncate(LIVE);
        Ok(live)
    }

    /// A snapshot, which is read together with the next ones of its kind when it isn't here yet.
    async fn snapshot(&mut self, kind: Kind, number: u64) -> Result<Option<Json>> {
        if let Some(snapshot) = self.ahead.remove(&(kind, number)) {
            return Ok(Some(snapshot));
        }
        let waiting = self.ahead.keys().filter(|(other, _)| *other == kind).count();
        let mut numbers = BTreeSet::from([number]);
        for version in &self.to_come {
            if numbers.len() + waiting >= self.at_once {
                break;
            }
            let next = match kind {
                Kind::Post => Some(version.live),
                _ => version.draft,
            };
            let is_here = |next: &u64| {
                self.ahead.contains_key(&(kind, *next))
                    || match kind {
                        Kind::Post => self.live.iter().any(|(live, _)| live == next),
                        _ => self.draft.as_ref().is_some_and(|(draft, _)| draft == next),
                    }
            };
            numbers.extend(next.filter(|next| !is_here(next)));
        }
        let numbers: Vec<u64> = numbers.into_iter().collect();
        let revisions = self.storage.revisions_numbered(kind, self.id, &numbers).await?;
        if let Some(last) = revisions.last() {
            let bytes = last.snapshot.to_string().len();
            self.at_once = (BYTES_AT_ONCE / bytes.max(1)).clamp(1, AT_ONCE);
        }
        let read = revisions.into_iter().map(|one| ((kind, one.number), one.snapshot));
        self.ahead.extend(read);
        Ok(self.ahead.remove(&(kind, number)))
    }
}
