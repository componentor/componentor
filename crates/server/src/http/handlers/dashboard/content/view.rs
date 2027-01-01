//! What the templates show of entries: who, when, and where they stand.

use std::collections::BTreeMap;

use componentor_core::access::{Action, users};
use componentor_core::content::all_with_ids;
use componentor_core::operations::{EntryView, FoundEntry};
use componentor_core::{Actor, ActorKind, Error, Id, Kind, Timestamp};
use componentor_design::initials;
use componentor_store_laravel::LaravelStore;
use serde::Serialize;

use super::super::visit::Visit;
use super::{Desk, caller, state};
use crate::mcp::IN_THE_BROWSER;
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

    /// Everyone who has something to do with one entry: its author, and those who have changed it. Who else is on the site is
    /// nothing for whoever writes here. Somebody who joins in later is named in the news about it.
    pub async fn around(desk: &Desk, person: &Person, entry: &EntryView) -> laravel::Result<Self> {
        let past = match desk.content().history(&caller(person), entry.id).await {
            Ok(items) => items,
            Err(Error::Refused(_)) => Vec::new(),
            Err(error) => return Err(error.into()),
        };
        let people = past.iter().filter_map(|item| user_of(&item.by));
        Self::of(people.chain(entry.post.author_id)).await
    }

    /// As the scripts look them up, by the id of the user. A tool in the browser has a name that depends on the language.
    pub fn for_script(&self, visit: &Visit) -> BTreeMap<String, String> {
        let people = self.0.iter().map(|(id, name)| (id.to_string(), name.clone()));
        let tool = (IN_THE_BROWSER.to_owned(), name_of_tool(visit, Some(IN_THE_BROWSER)));
        people.chain([tool]).collect()
    }

    pub fn get(&self, id: Id) -> String {
        self.0.get(&id).cloned().unwrap_or_default()
    }

    pub fn who(&self, visit: &Visit, person: &Person, actor: &Actor) -> Who {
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
                name: name_of_tool(visit, actor.tool.as_deref()),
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

/// What a tool is called. One in the browser has no name of its own.
pub fn name_of_tool(visit: &Visit, tool: Option<&str>) -> String {
    let name = tool.unwrap_or_default();
    match visit.text("ai-in-the-browser") {
        Ok(ours) if name == IN_THE_BROWSER => ours,
        _ => name.to_owned(),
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
    /// Whether it was chosen as the front page, also when it isn't published yet, and whether this person can make it that.
    pub is_front: bool,
    pub may_be_front: bool,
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
            who: entry.changed_by.as_ref().map(|actor| names.who(visit, person, actor)),
            when: When::new(visit, entry.changed_at),
            may_edit: may(Action::Edit),
            may_publish: may(Action::Publish) && matches!(state, "draft" | "pending" | "changed"),
            may_unpublish: may(Action::Unpublish) && entry.post.status.is_live(),
            may_trash: may(Action::Trash) && !in_trash,
            may_restore: may(Action::Restore) && in_trash,
            may_delete: may(Action::Delete) && in_trash,
            is_front: false,
            may_be_front: false,
            address: None,
        }
    }
}
