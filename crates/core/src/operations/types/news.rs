//! What a person who has a page open is told about changes of content types by others (record 0006, decision 10).

use serde_json::{Value as Json, json};

use super::Types;
use crate::access::{Action, Caller};
use crate::operations::Host;
use crate::operations::body::actor_to_json;
use crate::ports::{Seq, Storage, StoredChange};
use crate::record::Kind;
use crate::{Actor, Id, Result, Timestamp};

/// One change of one content type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeNews {
    /// Its position in the log. Whoever has seen it goes on from there.
    pub seq: Seq,
    /// The id of the type's row.
    pub id: Id,
    /// What was done, such as `change_type`.
    pub action: Option<String>,
    /// Who did it.
    pub by: Actor,
    /// When.
    pub at: Timestamp,
}

impl TypeNews {
    /// It as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({
            "content_type": self.id.to_string(),
            "action": self.action,
            "by": actor_to_json(&self.by),
            "at": self.at.unix_millis(),
        })
    }
}

impl<S: Storage, H: Host> Types<'_, S, H> {
    /// What of `changes`, which follow each other in the log, `caller` may know: every change of a type, if they may change them
    /// now, and otherwise nothing.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn news(&self, caller: &Caller, changes: &[StoredChange]) -> Result<Vec<TypeNews>> {
        let ours = |change: &&StoredChange| change.event.kind == Kind::PostType;
        if !changes.iter().any(|change| ours(&change)) {
            return Ok(Vec::new());
        }
        let access = self.access(caller).await?;
        if access.check(Action::ChangeType, &super::subject("")).is_err() {
            return Ok(Vec::new());
        }
        let news = changes.iter().filter(ours).map(|change| TypeNews {
            seq: change.seq,
            id: change.event.entity_id,
            action: change.event.action.clone(),
            by: change.event.actor.clone(),
            at: change.event.created_at,
        });
        Ok(news.collect())
    }
}
