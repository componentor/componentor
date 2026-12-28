//! What the templates show of entries: who, when, and where they stand.

use std::collections::BTreeMap;

use componentor_core::access::{Action, users};
use componentor_core::content::all_with_ids;
use componentor_core::operations::FoundEntry;
use componentor_core::{Actor, ActorKind, Id, Kind, Timestamp};
use componentor_design::initials;
use componentor_store_laravel::LaravelStore;
use serde::Serialize;

use super::super::visit::Visit;
use super::state;
use crate::people::Person;

/// Who did something, for `by()` in the templates.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Who {
    /// `you`, `ai`, or initials.
    pub mark: String,
    /// The name of the person or the tool. Empty when nobody knows.
    pub name: String,
}

/// A time, as text for browsers without scripts and as data for those that show it in the person's own zone.
#[derive(Debug, Clone, Serialize)]
pub struct When {
    pub iso: String,
    pub day: String,
    /// With the time, which is in UTC until a script knows better.
    pub moment: String,
}

impl When {
    pub fn new(visit: &Visit, at: Timestamp) -> Self {
        let iso = laravel::time::Timestamp::from_millisecond(at.unix_millis())
            .map(|time| time.to_string())
            .unwrap_or_default();
        let day = visit.language.date(&iso).unwrap_or_default();
        let time = iso.get(11..16).unwrap_or_default();
        Self {
            moment: format!("{day}, {time} UTC"),
            day,
            iso,
        }
    }
}

/// The names of some users, also of those who have left.
#[derive(Debug, Default)]
pub struct Names(BTreeMap<Id, String>);

impl Names {
    pub async fn of(ids: impl IntoIterator<Item = Id>) -> laravel::Result<Self> {
        let users = all_with_ids(&LaravelStore::new(), Kind::User, ids).await?;
        Ok(Self(
            users.into_iter().map(|user| (user.id, users::name_of(&user))).collect(),
        ))
    }

    /// Everyone behind some entries: their authors, and who changed them last.
    pub async fn behind(entries: &[FoundEntry]) -> laravel::Result<Self> {
        let people = entries.iter().flat_map(|entry| {
            let by = entry.changed_by.as_ref().and_then(user_of);
            entry.post.author_id.into_iter().chain(by)
        });
        Self::of(people).await
    }

    pub fn get(&self, id: Id) -> String {
        self.0.get(&id).cloned().unwrap_or_default()
    }

    pub fn who(&self, person: &Person, actor: &Actor) -> Who {
        let user = user_of(actor);
        let name = user.map(|user| self.get(user)).unwrap_or_default();
        match actor.kind {
            ActorKind::User if user == Some(crate::changes::id(person.id)) => Who {
                mark: "you".into(),
                name,
            },
            ActorKind::User => Who {
                mark: initials(&name),
                name,
            },
            ActorKind::McpClient => Who {
                mark: "ai".into(),
                name: actor.tool.clone().unwrap_or_default(),
            },
            _ => {
                let name = actor.tool.clone().unwrap_or_else(|| "Componentor".into());
                Who {
                    mark: initials(&name),
                    name,
                }
            }
        }
    }
}

/// The person behind a change: who made it, or whom a tool acted for.
pub fn user_of(actor: &Actor) -> Option<Id> {
    match actor.kind {
        ActorKind::User => actor.id.as_ref().and_then(|id| id.parse().ok()),
        _ => actor.acts_for,
    }
}

/// An entry in a list.
#[derive(Debug, Serialize)]
#[allow(clippy::struct_excessive_bools)] // Each is a button that is there or not.
pub struct Row {
    pub id: String,
    pub version: String,
    pub ty: String,
    pub title: String,
    pub state: &'static str,
    pub language: String,
    pub author: String,
    pub who: Option<Who>,
    pub when: When,
    pub may_edit: bool,
    pub may_publish: bool,
    pub may_unpublish: bool,
    pub may_trash: bool,
    pub may_restore: bool,
    pub may_delete: bool,
    /// Where visitors see it, for someone who may only read it.
    pub address: Option<String>,
}

impl Row {
    pub fn new(visit: &Visit, person: &Person, names: &Names, entry: &FoundEntry) -> Self {
        let state = state(entry.post.status, entry.unpublished_changes);
        let may = |action| entry.allowed.contains(&action);
        let in_trash = state == "trash";
        Self {
            id: entry.id.to_string(),
            version: entry.version.to_string(),
            ty: entry.post.post_type.clone(),
            title: entry.title.clone(),
            state,
            language: entry.post.language.as_str().to_owned(),
            author: entry.post.author_id.map(|id| names.get(id)).unwrap_or_default(),
            who: entry.changed_by.as_ref().map(|actor| names.who(person, actor)),
            when: When::new(visit, entry.changed_at),
            may_edit: may(Action::Edit),
            may_publish: may(Action::Publish) && matches!(state, "draft" | "pending" | "changed"),
            may_unpublish: may(Action::Unpublish) && entry.post.status.is_live(),
            may_trash: may(Action::Trash) && !in_trash,
            may_restore: may(Action::Restore) && in_trash,
            may_delete: may(Action::Delete) && in_trash,
            address: None,
        }
    }
}
