//! What a person who has something open is told about changes by others (record 0006, decision 10).
//!
//! News says that an entry changed, never what it says now. Whoever wants to know reads the entry, with the rights
//! they have then.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value as Json, json};

use super::body::actor_to_json;
use super::entry::{Loaded, Version, is_public, subject};
use super::{Content, Host};
use crate::access::{Access, Action, Caller, Subject};
use crate::content::{Post, PostStatus};
use crate::ports::{Seq, Storage, StoredChange};
use crate::record::{Kind, Record};
use crate::{Actor, Id, Operation, Result, Timestamp};

/// One change of one entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct News {
    /// Its last position in the log. Whoever has seen it goes on from there.
    pub seq: Seq,
    /// The entry.
    pub entry: Id,
    /// Its type, such as `post`.
    pub post_type: String,
    /// The version it has now, which can be newer than this change. `None` when it's deleted for good.
    pub version: Option<Version>,
    /// What was done, such as `edit` or `keep`. `None` when it followed from a change to another entry, or when the
    /// person may not see the entry's history.
    pub action: Option<String>,
    /// Who did it. `None` when the person may not see the entry's history.
    pub by: Option<Actor>,
    /// When.
    pub at: Timestamp,
}

impl News {
    /// It as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({
            "entry": self.entry.to_string(),
            "type": self.post_type,
            "version": self.version.map(|version| version.to_string()),
            "action": self.action,
            "by": self.by.as_ref().map(actor_to_json),
            "at": self.at.unix_millis(),
        })
    }
}

/// What an entry is called, where it's only mentioned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Called {
    /// Its title. The newest there is.
    pub title: String,
    /// Its type, such as `post`.
    pub post_type: String,
    /// Whether it still exists. In the trash counts.
    pub is_there: bool,
}

/// What a person may know about a change.
pub(super) struct Known {
    pub(super) title: String,
    pub(super) post_type: String,
    pub(super) version: Option<Version>,
    /// Where it stands.
    pub(super) status: PostStatus,
    /// Whether they may see who works on it, and that there is a working copy.
    history: bool,
}

impl<S: Storage, H: Host> Content<'_, S, H> {
    /// What of `changes`, which follow each other in the log, `caller` may know. What they may do is read now, so
    /// someone who has lost a right a moment ago is told nothing.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn news(&self, caller: &Caller, changes: &[StoredChange]) -> Result<Vec<News>> {
        let is_entry = |change: &&StoredChange| matches!(change.event.kind, Kind::Post | Kind::Draft | Kind::Kept);
        let mut found: Vec<News> = Vec::new();
        let mut entries: BTreeMap<Id, Option<Known>> = BTreeMap::new();
        let mut access = None;
        let mut last = None;
        for change in changes.iter().filter(is_entry) {
            let id = change.event.entity_id;
            if access.is_none() {
                access = Some(self.access(caller).await?);
            }
            let Some(access) = &access else { break };
            let known = match entries.entry(id) {
                Entry::Occupied(known) => known.into_mut(),
                Entry::Vacant(place) => place.insert(self.known(access, id).await?),
            };
            let Some(known) = known else { continue };
            // Whoever only sees what is live, isn't told about work on it.
            if !known.history && change.event.kind != Kind::Post {
                continue;
            }
            let news = News {
                seq: change.seq,
                entry: id,
                post_type: known.post_type.clone(),
                version: known.version,
                action: change.event.action.clone().filter(|_| known.history),
                by: known.history.then(|| change.event.actor.clone()),
                at: change.event.created_at,
            };
            // One change can write an entry, its working copy and what is kept.
            let same = last == Some((change.event.operation_id, id));
            last = Some((change.event.operation_id, id));
            match found.last_mut().filter(|_| same) {
                Some(before) => *before = news,
                None => found.push(news),
            }
        }
        Ok(found)
    }

    /// What entries are called, also those that are gone. Without the ones whose history `caller` may not see.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn called(&self, caller: &Caller, ids: impl IntoIterator<Item = Id>) -> Result<BTreeMap<Id, Called>> {
        let ids: BTreeSet<Id> = ids.into_iter().collect();
        let mut called = BTreeMap::new();
        if ids.is_empty() {
            return Ok(called);
        }
        let access = self.access(caller).await?;
        for id in ids {
            if let Some(known) = self.known(&access, id).await?.filter(|known| known.history) {
                let is_there = known.version.is_some();
                called.insert(
                    id,
                    Called {
                        title: known.title,
                        post_type: known.post_type,
                        is_there,
                    },
                );
            }
        }
        Ok(called)
    }

    pub(super) async fn known(&self, access: &Access, id: Id) -> Result<Option<Known>> {
        if let Some(loaded) = self.load_any(id).await? {
            let Loaded { version, state, .. } = loaded;
            let subject = subject(&state.post);
            let history = access.check(Action::History, &subject).is_ok();
            let may = history || (is_public(state.post.status) && access.check(Action::Read, &subject).is_ok());
            return Ok(may.then(|| Known {
                title: state.body.title,
                post_type: state.post.post_type.clone(),
                status: state.post.status,
                version: Some(Version {
                    draft: version.draft.filter(|_| history),
                    ..version
                }),
                history,
            }));
        }
        // It's deleted for good. What it was says who may know.
        let Some(last) = self.storage.history(Kind::Post, id).await?.pop() else {
            return Ok(None);
        };
        let Some(revision) = self.storage.revision(Kind::Post, id, last.number).await? else {
            return Ok(None);
        };
        debug_assert_eq!(last.operation, Operation::Delete);
        let post = Post::from_record(&Record::from_snapshot(&revision.snapshot)?)?;
        let was: Subject = subject(&post);
        Ok(access.check(Action::History, &was).is_ok().then_some(Known {
            title: post.title,
            post_type: was.post_type,
            version: None,
            status: post.status,
            history: true,
        }))
    }
}
