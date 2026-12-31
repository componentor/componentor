//! Everything that happened on the site, in one list (record 0006, Decision 19 and record 0001, Decision 79).
//!
//! Nothing is copied to make it. Each fact is read where it is written down:
//!
//! | Where | What |
//! |---|---|
//! | `changes`, the change log | what people and AI tools did to the content. A sitting is one line, as in the history |
//! | `audit_log` | signing in, users and roles, settings and connections |
//! | `refusals` | what someone wanted to do and may not |
//!
//! A change of a user's role is also in the change log, but has no name there, so it's shown once. Nothing here has
//! an IP address, a secret or what someone wrote.

mod pages;
pub mod report;

use componentor_accounts::audit::{self, Action, ENTRIES_FOR, Lines};
use componentor_accounts::session::now;
use componentor_core::access::roles::MANAGE_OPTIONS;
use componentor_core::access::users::Standing;
use componentor_core::ports::{ChangeQuery, Seq, Storage as _, StoredChange};
use componentor_core::{ActorKind, Id, Timestamp};
use componentor_store_laravel::LaravelStore;
use laravel::db::col;
use laravel::str::Uuid;

pub use pages::{Cursor, Place};
use pages::{Found, Way};

use crate::changes::{id, uuid};
use crate::refusals::{Refused, refusals};

/// Whether the person that a line is about, and not only the one who did it, is a user.
#[must_use]
pub fn is_about_a_user(line: &audit::Line) -> bool {
    matches!(line.action.as_str(), "role_changed" | "user_removed")
}

/// Whether what a line is about is a set of plugins.
#[must_use]
pub fn is_about_a_plugin(line: &audit::Line) -> bool {
    line.action.starts_with("plugin_")
}

/// What a change of the plugins was about.
#[derive(Debug, Clone, laravel::db::FromRow)]
pub struct PluginChange {
    pub id: Uuid,
    pub slug: String,
    pub version: String,
    /// What was approved with it, with a space between each.
    pub granted: Option<String>,
    /// The name of the key that was approved with it, or withdrawn.
    pub key_name: Option<String>,
    /// The plugins that were turned off with their key.
    pub turned_off: Option<String>,
}

/// The changes of plugins that these lines are about.
pub async fn plugin_changes(lines: impl Iterator<Item = &audit::Line>) -> laravel::Result<Vec<PluginChange>> {
    let (mut sets, mut plugins) = (Vec::new(), Vec::new());
    for line in lines.filter(|line| is_about_a_plugin(line)) {
        let is_of_one = [Action::PluginSettings, Action::PluginCopied].map(Action::as_str);
        let of_one = is_of_one.contains(&line.action.as_str());
        if of_one { &mut plugins } else { &mut sets }.extend(line.target_id);
    }
    let mut all: Vec<PluginChange> = Vec::new();
    if !sets.is_empty() {
        all = laravel::db::table("package_sets")
            .filter(col("id").is_in(sets))
            .select(["id", "slug", "version", "granted", "key_name", "turned_off"])
            .get()
            .await?;
    }
    if !plugins.is_empty() {
        let found: Vec<(Uuid, String)> = laravel::db::table("installed_packages")
            .filter(col("id").is_in(plugins))
            .select(["id", "slug"])
            .get()
            .await?;
        all.extend(found.into_iter().map(|(id, slug)| PluginChange {
            id,
            slug,
            version: String::new(),
            granted: None,
            key_name: None,
            turned_off: None,
        }));
    }
    Ok(all)
}

/// How many events are on one page.
pub const A_PAGE: usize = 50;

/// Who may read it: whoever may change the site's settings. It shows what everyone does.
#[must_use]
pub fn may_read(access: &Standing) -> bool {
    access.has(MANAGE_OPTIONS)
}

/// The parts of the site that someone can ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Content,
    SignIn,
    Users,
    Settings,
    Connections,
    Plugins,
    Refused,
}

impl What {
    pub const ALL: [Self; 7] = [
        Self::Content,
        Self::SignIn,
        Self::Users,
        Self::Settings,
        Self::Connections,
        Self::Plugins,
        Self::Refused,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Content => "content",
            Self::SignIn => "sign-in",
            Self::Users => "users",
            Self::Settings => "settings",
            Self::Connections => "connections",
            Self::Plugins => "plugins",
            Self::Refused => "refused",
        }
    }

    /// What of it is in the audit log. Everything that this server writes there is in one of these.
    #[must_use]
    pub const fn actions(self) -> &'static [Action] {
        match self {
            Self::Content | Self::Refused => &[],
            Self::SignIn => &[
                Action::SignedIn,
                Action::Confirmed,
                Action::ConfirmFailed,
                Action::SecondStepFailed,
                Action::SignedOutEverywhere,
                Action::SignInLinkMade,
                Action::PasskeyAdded,
                Action::PasskeyRemoved,
                Action::PasskeyRefused,
                Action::PasswordAdded,
                Action::PasswordChanged,
                Action::PasswordRemoved,
                Action::SignInFailed,
                Action::TwoFactorOn,
                Action::TwoFactorOff,
                Action::AppAdded,
                Action::AppRemoved,
                Action::RecoveryCodesAdded,
                Action::RecoveryCodesReplaced,
                Action::RecoveryCodeUsed,
            ],
            Self::Users => &[
                Action::UserInvited,
                Action::InvitationCancelled,
                Action::InvitationAccepted,
                Action::RoleChanged,
                Action::UserRemoved,
                Action::NameChanged,
                Action::PersonalDataCopied,
                Action::PersonalDataDeleted,
            ],
            Self::Settings => &[
                Action::SiteSetUp,
                Action::SiteRestored,
                Action::SiteDownloaded,
                Action::EveryoneSignedOut,
                Action::OldCopyDeleted,
                Action::ReplacedSiteDeleted,
                Action::AiPublishingOn,
                Action::AiPublishingOff,
                Action::ContactOn,
                Action::ContactOff,
                Action::UpdateStarted,
                Action::Updated,
                Action::UpdateFailed,
                Action::GoingBackStarted,
                Action::WentBack,
                Action::GoingBackFailed,
                Action::UpdateChecksOn,
                Action::UpdateChecksOff,
                Action::PatchesOn,
                Action::PatchesOff,
            ],
            Self::Connections => &[
                Action::ConnectionAdded,
                Action::ConnectionChanged,
                Action::ConnectionRenewed,
                Action::ConnectionEnded,
                Action::ConnectionStolen,
            ],
            Self::Plugins => &[
                Action::PluginInstalled,
                Action::PluginUpdated,
                Action::PluginOn,
                Action::PluginOff,
                Action::PluginWentBack,
                Action::PluginRemoved,
                Action::PluginBroughtBack,
                Action::PluginPaused,
                Action::PluginResumed,
                Action::PluginFailed,
                Action::PluginKeyApproved,
                Action::PluginKeyWithdrawn,
                Action::PluginSettings,
                Action::PluginCopied,
            ],
        }
    }
}

/// Whether someone did it themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Through {
    People,
    Ai,
}

impl Through {
    pub const ALL: [Self; 2] = [Self::People, Self::Ai];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::People => "people",
            Self::Ai => "ai",
        }
    }

    const fn kind(self) -> ActorKind {
        match self {
            Self::People => ActorKind::User,
            Self::Ai => ActorKind::McpClient,
        }
    }
}

/// Which events to show.
#[derive(Debug, Clone, Default)]
pub struct Asked {
    /// Only what this person did, also through a tool.
    pub person: Option<Uuid>,
    pub through: Option<Through>,
    pub what: Option<What>,
    /// Only what is about these entries.
    pub entries: Option<Vec<Id>>,
    pub at: Place,
}

/// Something that happened, as it is written down where it was found.
#[derive(Debug, Clone)]
pub enum Event {
    /// One thing that was done to an entry or a content type.
    Changed(StoredChange),
    Audited(audit::Line),
    Refused(Refused),
}

impl Event {
    #[must_use]
    pub fn at(&self) -> Timestamp {
        let (id, at) = match self {
            Self::Changed(change) => return change.event.created_at,
            Self::Audited(line) => (line.id, line.happened_at),
            Self::Refused(refused) => (refused.id, refused.happened_at),
        };
        // These know the second. Their IDs begin with the millisecond, which puts what happened in one second in order.
        let second = at.as_millisecond();
        let exact = i64::try_from(id.as_u128() >> 80).unwrap_or_default();
        Timestamp::from_unix_millis(if exact.div_euclid(1_000) * 1_000 == second {
            exact
        } else {
            second
        })
    }
}

/// One page of the log, the newest first.
#[derive(Debug, Default)]
pub struct Page {
    pub events: Vec<Event>,
    pub newer: Option<Cursor>,
    pub older: Option<Cursor>,
}

/// Read a page of the log. Whether someone may is asked before this, with [`may_read`].
pub async fn read(asked: &Asked) -> laravel::Result<Page> {
    let page = read_at(asked, &asked.at).await?;
    // The newest events don't fill a page of their own, so it's the first page.
    if matches!(asked.at, Place::After(_)) && page.newer.is_none() {
        return read_at(asked, &Place::Newest).await;
    }
    Ok(page)
}

async fn read_at(asked: &Asked, at: &Place) -> laravel::Result<Page> {
    let way = |source| at.way(source);
    let changed = changed(asked, way(0)).await?;
    let audited = audited(asked, way(1)).await?;
    let refused = refused(asked, way(2)).await?;
    Ok(pages::merge(at, A_PAGE, [changed, audited, refused]))
}

/// One more than a page says whether there is another.
const ONE_MORE: usize = A_PAGE + 1;

/// The rows that one thing can write with its name: the entry, its working copy, and what is kept.
const ROWS_OF_ONE: usize = 3;

async fn changed(asked: &Asked, way: Way) -> laravel::Result<Vec<Found>> {
    if asked.what.is_some_and(|what| what != What::Content) {
        return Ok(Vec::new());
    }
    let seq = |position: u128| Seq(i64::try_from(position).unwrap_or(i64::MAX));
    let query = ChangeQuery {
        user: asked.person.map(id),
        actor_kind: asked.through.map(Through::kind),
        entities: asked.entries.clone(),
        named: true,
        // Of a sitting only the last save, which is the one that the history has.
        standing: true,
        since: Some(Timestamp::from_unix_millis((now() - ENTRIES_FOR).as_millisecond())),
        before: way.below().map(seq),
        // Everything after the position before it.
        after: way.from().map(|position| Seq(seq(position).0 - 1)),
        newest_first: way.is_newest_first(),
        limit: u32::try_from((ONE_MORE + 1) * ROWS_OF_ONE).unwrap_or(u32::MAX),
        ..ChangeQuery::default()
    };
    let mut found: Vec<Found> = Vec::new();
    for change in LaravelStore::new().changes(&query).await? {
        let position = u128::try_from(change.seq.0).unwrap_or_default();
        let same = |one: &&mut Found| match &one.event {
            Event::Changed(before) => {
                let (before, now) = (&before.event, &change.event);
                (before.operation_id, before.entity_id) == (now.operation_id, now.entity_id)
            }
            _ => false,
        };
        // Its rows are written together, so they're beside each other or nearly.
        match found.iter_mut().rev().take(ROWS_OF_ONE).find(same) {
            Some(one) => one.also_at(position),
            None => found.push(Found::at(position, Event::Changed(change))),
        }
    }
    // The last one may have more rows than were read.
    found.truncate(ONE_MORE);
    Ok(found)
}

async fn audited(asked: &Asked, way: Way) -> laravel::Result<Vec<Found>> {
    let actions: Vec<Action> = match asked.what {
        Some(what) => what.actions().to_vec(),
        None => What::ALL.iter().flat_map(|what| what.actions()).copied().collect(),
    };
    if actions.is_empty() || asked.through == Some(Through::Ai) || asked.entries.is_some() {
        return Ok(Vec::new());
    }
    let lines = Lines {
        person: asked.person,
        actions,
        before: way.below().map(Uuid::from_u128),
        after: way.from().map(|position| Uuid::from_u128(position.saturating_sub(1))),
        newest_first: way.is_newest_first(),
        limit: ONE_MORE as u64,
    };
    let lines = audit::lines(&lines).await?;
    Ok(lines
        .into_iter()
        .map(|line| Found::at(line.id.as_u128(), Event::Audited(line)))
        .collect())
}

async fn refused(asked: &Asked, way: Way) -> laravel::Result<Vec<Found>> {
    if asked.what.is_some_and(|what| what != What::Refused) {
        return Ok(Vec::new());
    }
    let mut rows = refusals().filter(col("happened_at").gt(now() - ENTRIES_FOR));
    if let Some(person) = asked.person {
        rows = rows.filter(col("person_id").eq(person));
    }
    if let Some(through) = asked.through {
        rows = rows.filter(col("actor_kind").eq(through.kind().as_str()));
    }
    if let Some(entries) = &asked.entries {
        rows = rows.filter(col("entry_id").is_in(entries.iter().map(|id| uuid(*id)).collect::<Vec<_>>()));
    }
    if let Some(below) = way.below() {
        rows = rows.filter(col("id").lt(Uuid::from_u128(below)));
    }
    if let Some(from) = way.from() {
        rows = rows.filter(col("id").ge(Uuid::from_u128(from)));
    }
    let order = col("id");
    let order = if way.is_newest_first() {
        order.desc()
    } else {
        order.asc()
    };
    let rows: Vec<Refused> = rows.order_by(order).limit(ONE_MORE as u64).get().await?;
    Ok(rows
        .into_iter()
        .map(|refused| Found::at(refused.id.as_u128(), Event::Refused(refused)))
        .collect())
}
