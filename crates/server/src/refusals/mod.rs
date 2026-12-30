//! What the core refused, for the Event log (record 0006, Decision 19).
//!
//! Only what people who are signed in and their connected tools were refused is written down. Strangers never get
//! that far, so they can't fill the table. Someone who is signed in can't either: the same again within a day is
//! counted in the same row, and there are only so many rows for one person in a day. What was typed or sent is never
//! written down, nor the reason, which can name things on the site.

use std::time::Duration;

use componentor_accounts::audit::ENTRIES_FOR;
use componentor_accounts::session::now;
use componentor_core::ActorKind;
use componentor_core::access::Refusal;
use laravel::db::{self, Builder, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;

use crate::changes::uuid;

const DAY: Duration = Duration::from_hours(24);

/// How many rows one person and their tools can add in a day. Tries at the same moment may exceed it by a few.
pub const MOST_IN_A_DAY: u64 = 50;

/// Something that was refused, once or several times.
#[derive(Debug, Clone, db::FromRow)]
pub struct Refused {
    pub id: Uuid,
    /// Who asked, or for whom a tool did.
    pub person_id: Uuid,
    pub actor_kind: String,
    pub tool: Option<String>,
    /// What they wanted: the name of an `Action` of the core, or of a [`Place`].
    pub action: String,
    pub entry_id: Option<Uuid>,
    pub times: i64,
    pub happened_at: Timestamp,
    pub last_at: Timestamp,
}

impl Refused {
    #[must_use]
    pub fn is_by_ai(&self) -> bool {
        self.actor_kind == ActorKind::McpClient.as_str()
    }
}

/// Where someone wanted to change something that isn't an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Users,
    Settings,
    Connections,
    Plugins,
}

impl Place {
    pub const ALL: [Self; 4] = [Self::Users, Self::Settings, Self::Connections, Self::Plugins];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Users => "users",
            Self::Settings => "settings",
            Self::Connections => "connections",
            Self::Plugins => "plugins",
        }
    }
}

/// Write down what the core refused. Whoever was refused gets their answer, also when this fails.
pub async fn note(refusal: &Refusal) {
    let actor = &refusal.actor;
    let person = match actor.kind {
        ActorKind::User => actor.id.as_ref().and_then(|id| id.parse().ok()),
        _ => actor.acts_for,
    };
    let Some(person) = person else { return };
    let what = What {
        person: uuid(person),
        kind: actor.kind,
        tool: actor.tool.as_deref(),
        action: refusal.action.as_str(),
        entry: refusal.entry.map(uuid),
    };
    what.note().await;
}

/// Write down that someone in the dashboard may not change something at `place`.
pub async fn note_change(person: Uuid, place: Place) {
    let what = What {
        person,
        kind: ActorKind::User,
        tool: None,
        action: place.as_str(),
        entry: None,
    };
    what.note().await;
}

struct What<'a> {
    person: Uuid,
    kind: ActorKind,
    tool: Option<&'a str>,
    action: &'a str,
    entry: Option<Uuid>,
}

impl What<'_> {
    async fn note(&self) {
        if let Err(error) = self.write().await {
            tracing::error!(%error, "a refusal couldn't be written down");
        }
    }

    async fn write(&self) -> laravel::Result<()> {
        let today = || {
            refusals()
                .use_write_connection()
                .filter(col("person_id").eq(self.person) & col("happened_at").gt(now() - DAY))
        };
        let same = match self.entry {
            Some(entry) => col("entry_id").eq(entry),
            None => col("entry_id").is_null(),
        } & match self.tool {
            Some(tool) => col("tool").eq(tool.to_owned()),
            None => col("tool").is_null(),
        };
        let before: Option<Uuid> = today()
            .filter(col("actor_kind").eq(self.kind.as_str()) & col("action").eq(self.action.to_owned()) & same)
            .value("id")
            .await?;
        if let Some(before) = before {
            refusals()
                .filter(col("id").eq(before))
                .update(values! { times: col("times") + 1, last_at: now() })
                .await?;
            return Ok(());
        }
        if today().count().await? >= MOST_IN_A_DAY {
            return Ok(());
        }
        refusals()
            .insert(values! {
                id: uuid7(),
                person_id: self.person,
                actor_kind: self.kind.as_str(),
                tool: self.tool.map(str::to_owned),
                action: self.action.to_owned(),
                entry_id: self.entry,
                times: 1,
                happened_at: now(),
                last_at: now(),
            })
            .await?;
        Ok(())
    }
}

/// Take away what is older than everything else in the Event log.
pub async fn clean_up() -> laravel::Result<()> {
    refusals()
        .filter(col("happened_at").le(now() - ENTRIES_FOR))
        .delete()
        .await?;
    Ok(())
}

pub fn refusals() -> Builder {
    db::table("refusals")
}
