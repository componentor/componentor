//! What a person who has a page open is told about changes of menus by others (record 0006, decision 10).
//!
//! As with entries, news says that something changed, and never what it is now.

use serde_json::{Value as Json, json};

use super::Menus;
use crate::access::{Action, Caller};
use crate::operations::Host;
use crate::operations::body::actor_to_json;
use crate::ports::{Seq, Storage, StoredChange};
use crate::record::Kind;
use crate::{Actor, Id, Result, Timestamp};

/// One change of one menu, or of what a location shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuNews {
    /// Its last position in the log. Whoever has seen it goes on from there.
    pub seq: Seq,
    /// The menu. `None` when it's about a location.
    pub menu: Option<Id>,
    /// What was done, such as `change` or `place`.
    pub action: Option<String>,
    /// Who did it.
    pub by: Actor,
    /// When.
    pub at: Timestamp,
}

impl MenuNews {
    /// It as JSON.
    #[must_use]
    pub fn to_json(&self) -> Json {
        json!({
            "menu": self.menu.map(|menu| menu.to_string()),
            "action": self.action,
            "by": actor_to_json(&self.by),
            "at": self.at.unix_millis(),
        })
    }
}

impl<S: Storage, H: Host> Menus<'_, S, H> {
    /// What of `changes`, which follow each other in the log, `caller` may know: every change of a menu or a location,
    /// if they may see menus now, and otherwise nothing.
    ///
    /// # Errors
    ///
    /// Returns an error when storage fails.
    pub async fn news(&self, caller: &Caller, changes: &[StoredChange]) -> Result<Vec<MenuNews>> {
        let is_menu = |change: &&StoredChange| matches!(change.event.kind, Kind::Menu | Kind::MenuLocation);
        let mut changes = changes.iter().filter(is_menu).peekable();
        if changes.peek().is_none() || self.access(caller).await?.check_menu(Action::UseMenu, None).is_err() {
            return Ok(Vec::new());
        }
        let news = changes.map(|change| MenuNews {
            seq: change.seq,
            menu: (change.event.kind == Kind::Menu).then_some(change.event.entity_id),
            action: change.event.action.clone(),
            by: change.event.actor.clone(),
            at: change.event.created_at,
        });
        Ok(news.collect())
    }
}
