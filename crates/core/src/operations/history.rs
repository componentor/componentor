//! What happened to an entry, and what differs between two of its versions.

use serde_json::{Value as Json, json};

use super::body::{Body, Part, actor_to_json};
use super::entry::Version;
use super::past::Past;
use super::{Content, Host};
use crate::access::{Action, Caller};
use crate::content::fields;
use crate::ports::Storage;
use crate::schema::Location;
use crate::{Actor, Error, Id, Result, Timestamp};

/// One change of an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryItem {
    /// The change's id, to undo it by.
    pub change: Id,
    /// What was done, such as `edit` or `publish`. `None` when it followed from a change to another entry, such
    /// as a price that is the same in every language.
    pub action: Option<String>,
    /// Who did it, and through what.
    pub by: Actor,
    /// When.
    pub at: Timestamp,
    /// The version it led to.
    pub version: Version,
}

impl HistoryItem {
    /// It as JSON, for the API.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({
            "change": self.change.to_string(),
            "action": self.action,
            "by": actor_to_json(&self.by),
            "at": self.at.unix_millis(),
            "version": self.version.to_string(),
        })
    }
}

impl<S: Storage, H: Host> Content<'_, S, H> {
    /// Every change of an entry that is kept, newest first.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see it.
    pub async fn history(&self, caller: &Caller, id: Id) -> Result<Vec<HistoryItem>> {
        self.load_for(caller, id, Action::History).await?;
        let past = Past::load(self.storage, &self.elements, id).await?;
        let mut items: Vec<HistoryItem> = Vec::new();
        for (index, info) in past.infos.iter().enumerate() {
            let Some(version) = past.version_after(index + 1) else {
                continue;
            };
            // The entry and its working copy, changed together.
            if let Some(last) = items.last_mut().filter(|last| last.change == info.operation_id) {
                last.version = version;
                continue;
            }
            items.push(HistoryItem {
                change: info.operation_id,
                action: info.action.clone(),
                by: info.actor.clone(),
                at: info.created_at,
                version,
            });
        }
        items.reverse();
        Ok(items)
    }

    /// One change of an entry, by its id, with what differs from the version before it, as in
    /// [`compare`](Self::compare). `None` instead of that for the change that made the entry.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see it, and [`Error::Invalid`] when there is no such change.
    pub async fn one_change(&self, caller: &Caller, id: Id, change: Id) -> Result<(HistoryItem, Option<Json>)> {
        let mut items = self.history(caller, id).await?.into_iter();
        let Some(item) = items.find(|item| item.change == change) else {
            return Err(Error::Invalid(
                "this entry has no such change. A newer save may have taken its place, so read the history again"
                    .into(),
            ));
        };
        let differs = match items.next() {
            Some(before) => Some(self.compare(caller, id, before.version, item.version).await?),
            None => None,
        };
        Ok((item, differs))
    }

    /// What differs between two versions of an entry: for each part what it was and what it is, and for texts
    /// which words went and came.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not see them, and [`Error::Invalid`] when there is no such
    /// version.
    pub async fn compare(&self, caller: &Caller, id: Id, from: Version, to: Version) -> Result<Json> {
        let (_, loaded) = self.load_for(caller, id, Action::History).await?;
        let past = Past::load(self.storage, &self.elements, id).await?;
        let at = |version| past.version_after(past.position(version)?).ok_or(Error::NotFound);
        let (from, to) = (at(from)?, at(to)?);
        let mut states = past.states([from, to]);
        let (was, now) = (states.at(from).await?, states.at(to).await?);
        let location = Location::PostType(loaded.state.post.post_type.clone());
        let schema = fields::of(self.storage, &location).await?;
        let mut parts = Vec::new();
        for part in was.body.changes(&now.body) {
            let mut json = part.to_json();
            match &part {
                Part::Block(..) => continue,
                Part::Field(place) | Part::Order(place) => {
                    let sent = |body: &Body| fields::sent(&schema, place, body.value(&part)).unwrap_or_default();
                    json["was"] = sent(&was.body);
                    json["now"] = sent(&now.body);
                }
                _ => {
                    json["was"] = was.body.value(&part);
                    json["now"] = now.body.value(&part);
                }
            }
            parts.push(json);
        }
        let mut blocks = Vec::new();
        for difference in was.body.page.differences_within(&now.body.page, &self.effort) {
            blocks.push(difference.to_json());
            self.effort.rest().await;
        }
        Ok(json!({
            "from": from.to_string(),
            "to": to.to_string(),
            "status": { "was": was.post.status.as_str(), "now": now.post.status.as_str() },
            "parts": parts,
            "blocks": blocks,
        }))
    }
}
