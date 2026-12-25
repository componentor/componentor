//! What a person who has the library open is told about changes by others (record 0006, decision 10).
//!
//! As with entries, news says that a picture changed, and never what it is now.

use serde_json::{Value as Json, json};

use super::Library;
use crate::access::{Action, Caller, PictureSubject};
use crate::operations::Host;
use crate::operations::body::actor_to_json;
use crate::ports::{Seq, Storage, StoredChange};
use crate::record::Kind;
use crate::{Actor, Id, Result, Timestamp};

/// One change of one picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PictureNews {
    /// Its last position in the log. Whoever has seen it goes on from there.
    pub seq: Seq,
    /// The picture.
    pub picture: Id,
    /// What was done, such as `upload` or `trash`.
    pub action: Option<String>,
    /// Who did it.
    pub by: Actor,
    /// When.
    pub at: Timestamp,
}

impl PictureNews {
    /// It as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({
            "picture": self.picture.to_string(),
            "action": self.action,
            "by": actor_to_json(&self.by),
            "at": self.at.unix_millis(),
        })
    }
}

impl<S: Storage, H: Host> Library<'_, S, H> {
    /// What of `changes`, which follow each other in the log, `caller` may know: every change of a picture, if they
    /// may see pictures now, and otherwise nothing.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn news(&self, caller: &Caller, changes: &[StoredChange]) -> Result<Vec<PictureNews>> {
        let is_picture = |change: &&StoredChange| change.event.kind == Kind::Media;
        let mut changes = changes.iter().filter(is_picture).peekable();
        if changes.peek().is_none() {
            return Ok(Vec::new());
        }
        let access = self.access(caller).await?;
        if access
            .check_picture(Action::UsePicture, PictureSubject::default())
            .is_err()
        {
            return Ok(Vec::new());
        }
        let news = changes.map(|change| PictureNews {
            seq: change.seq,
            picture: change.event.entity_id,
            action: change.event.action.clone(),
            by: change.event.actor.clone(),
            at: change.event.created_at,
        });
        Ok(news.collect())
    }
}
