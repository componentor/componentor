//! What a person who has a page open is told about changes of icon sets by others (record 0006, decision 10).

use serde_json::{Value as Json, json};

use super::Icons;
use crate::access::{Action, Caller};
use crate::operations::Host;
use crate::operations::body::actor_to_json;
use crate::ports::{Seq, Storage, StoredChange};
use crate::record::Kind;
use crate::{Actor, Result, Timestamp};

/// One change of the icon sets. It says that something changed, and never what it is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconNews {
    /// Its last position in the log. Whoever has seen it goes on from there.
    pub seq: Seq,
    /// What was done, such as `add`.
    pub action: Option<String>,
    /// Who did it.
    pub by: Actor,
    /// When.
    pub at: Timestamp,
}

impl IconNews {
    /// It as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({
            "icons": true,
            "action": self.action,
            "by": actor_to_json(&self.by),
            "at": self.at.unix_millis(),
        })
    }
}

impl<S: Storage, H: Host> Icons<'_, S, H> {
    /// What of `changes`, which follow each other in the log, `caller` may know: one for each thing that somebody did,
    /// however many icons it was about.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn news(&self, caller: &Caller, changes: &[StoredChange]) -> Result<Vec<IconNews>> {
        let ours = |change: &&StoredChange| matches!(change.event.kind, Kind::IconSet | Kind::Icon);
        let mut changes = changes.iter().filter(ours).peekable();
        if changes.peek().is_none() || self.access(caller).await?.check_icon(Action::UseIcon, None).is_err() {
            return Ok(Vec::new());
        }
        let mut news: Vec<IconNews> = Vec::new();
        let mut last = None;
        for change in changes {
            if last == Some(change.event.operation_id) {
                if let Some(one) = news.last_mut() {
                    one.seq = change.seq;
                    one.action = one.action.take().or_else(|| change.event.action.clone());
                }
                continue;
            }
            last = Some(change.event.operation_id);
            news.push(IconNews {
                seq: change.seq,
                action: change.event.action.clone(),
                by: change.event.actor.clone(),
                at: change.event.created_at,
            });
        }
        Ok(news)
    }
}
