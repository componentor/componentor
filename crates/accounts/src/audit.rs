//! Who did what, when and to what (record 0003, Decisions 15 and 29).
//!
//! Entries are only added. [`clean_up`] alone takes anything away: addresses after 30 days, and
//! entries after 12 months. An entry never holds a token, a name or an email address.

use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;
use std::pin::Pin;
use std::time::Duration;

use laravel::db::{self, Builder, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;

use crate::session::now;

const DAY: Duration = Duration::from_hours(24);

/// How long the address behind an entry is kept.
pub const ADDRESSES_FOR: Duration = DAY.saturating_mul(30);

/// How many failures of one kind, after one login, are written down in a day. Whoever guesses can't fill
/// the log.
const FAILURES_IN_A_DAY: u64 = 10;

/// How long an entry is kept.
pub const ENTRIES_FOR: Duration = DAY.saturating_mul(365);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    AccountCreated,
    /// Someone deleted their own account.
    AccountDeleted,
    /// Nobody had used it for a long time, and its owner was told in time.
    UnusedAccountDeleted,
    /// Someone asked for their account to be deleted. It waits for some days.
    DeletionAsked,
    /// It was going to be deleted, and someone who is signed in kept it.
    AccountKept,
    /// The time was up, but the person had become the only owner of an organization.
    DeletionDropped,
    /// An empty account was deleted while its login moved to another one.
    AccountRemoved,
    /// It was deleted before, and a restored backup had brought it back.
    DeletedAgain,
    SignedIn,
    /// Signed in again to confirm who it is.
    Confirmed,
    SignedOutEverywhere,
    LoginConnected,
    LoginRemoved,
    /// The provider says that it was deleted there. No person here did it, and the next one neither.
    LoginGone,
    /// That was the only way in, so the account is going to be deleted.
    NoWayIn,
    /// The second step of a sign-in, after the login at a provider.
    SecondStepPassed,
    /// Someone got past a login, but not past the second step.
    SecondStepFailed,
    /// Someone at a browser that is signed in couldn't confirm who they are.
    ConfirmFailed,
    /// They got their first passkey or second step, and the safety period began.
    ProtectionBegan,
    PasskeyAdded,
    PasskeyRemoved,
    /// A passkey was refused because it may have been copied.
    PasskeyRefused,
    PasswordAdded,
    PasswordChanged,
    PasswordRemoved,
    /// Someone tried to sign in, and couldn't. What with is written with it.
    SignInFailed,
    TwoFactorOn,
    TwoFactorOff,
    AppAdded,
    AppRemoved,
    RecoveryCodesAdded,
    RecoveryCodesReplaced,
    RecoveryCodeUsed,
    NameChanged,
    ContactChanged,
    /// Someone downloaded everything we store about them.
    DataDownloaded,
    /// The target of these is the reservation, never the name.
    SiteNameReserved,
    SiteNameReleased,
    SiteNameTakenBack,
    /// A login took away all passkeys and the second step, in the safety period.
    ProtectionUndone,
    /// A site was set up, by its first administrator.
    SiteSetUp,
    /// A backup took the place of the site. No person does this and the next: the server does, for whoever runs it.
    SiteRestored,
    SiteDownloaded,
    /// Every session, link and connection was ended at once.
    EveryoneSignedOut,
    /// The server deleted a copy of the database from before an upgrade, because it was old and nobody could need it.
    OldCopyDeleted,
    /// The same with a site that a backup had replaced.
    ReplacedSiteDeleted,
    /// Someone was invited to a site, or to an organization. The target is the invitation.
    UserInvited,
    InvitationCancelled,
    /// Someone accepted an invitation, and is a user or a member now.
    InvitationAccepted,
    /// A user or a member got another role. The target is that person.
    RoleChanged,
    /// Someone was removed from a site or an organization.
    UserRemoved,
    /// Someone with access to the server made a sign-in link.
    SignInLinkMade,
    /// Someone let an AI tool act for them. The target of these is the connection.
    ConnectionAdded,
    /// They changed what it may do.
    ConnectionChanged,
    ConnectionRenewed,
    /// Someone ended it, or the tool did.
    ConnectionEnded,
    /// It ended because a code or token that works once came twice.
    ConnectionStolen,
    /// Someone let AI tools publish on the site, if their connection may.
    AiPublishingOn,
    AiPublishingOff,
    /// The site may tell componentor.com that it's there, or no longer may.
    ContactOn,
    ContactOff,
    /// Someone asked for a new version of the site's program. What comes with these is the version, such as `0.2.0`.
    UpdateStarted,
    /// It was installed, by itself or because somebody asked. The server says so, and what follows.
    Updated,
    UpdateFailed,
    GoingBackStarted,
    WentBack,
    GoingBackFailed,
    /// Whether the site asks for new versions, and whether patches install themselves.
    UpdateChecksOn,
    UpdateChecksOff,
    PatchesOn,
    PatchesOff,
    /// Someone installed a plugin, and allowed what it asks for. The target of these is the set of plugins that came of it.
    PluginInstalled,
    PluginUpdated,
    PluginOn,
    PluginOff,
    /// It uses the version before again.
    PluginWentBack,
    PluginRemoved,
    PluginBroughtBack,
    /// It failed too often. The site did this, and what follows if nobody asked.
    PluginPaused,
    PluginResumed,
    /// One of these didn't work, and nothing was changed.
    PluginFailed,
    /// Someone said that they trust whoever made a plugin.
    PluginKeyApproved,
    /// Turned off every plugin that is signed with it, too.
    PluginKeyWithdrawn,
    /// Somebody changed what a plugin's page of settings has. The target of this and the next one is the plugin.
    PluginSettings,
    /// Someone took a copy of everything that a plugin has kept.
    PluginCopied,
    /// Someone took a copy of what the plugins have about a person, or deleted it. Whose it was isn't said.
    PersonalDataCopied,
    PersonalDataDeleted,
    /// Someone with access to the server made a person staff of Componentor, or stopped it. The person is the
    /// one it was done to.
    StaffAdded,
    StaffRemoved,
    /// A member of staff looked for a person.
    PersonSearched,
    /// A member of staff opened a person's details. The target of this and the next two is the person.
    PersonOpened,
    PersonBlocked,
    BlockLifted,
    /// A member of staff decided about an appeal, and the block stays. For a decision about site names, the target is
    /// the account.
    AppealRejected,
    /// The block was lifted, or the decision undone, while an appeal waited for an answer.
    AppealGranted,
    /// Someone wrote why a decision about them is wrong. For a block there is no target.
    AppealWritten,
    /// A member of staff looked at an account that may be hoarding site names. The target of these is the account.
    ReviewOpened,
    /// They found that all is well.
    ReviewClosed,
    /// They warned the owner about some names.
    NamesWarned,
    /// They wrote an email about it.
    WarningEmailSent,
    /// They couldn't, or it came back.
    WarningEmailFailed,
    /// The owner explained.
    WarningAnswered,
    /// A member of staff looked at a warning or a decision.
    CaseOpened,
    /// They decided about the names.
    NamesDecided,
    /// Somebody complained about a name, and staff wrote it down.
    ComplaintAdded,
    ComplaintOpened,
    ComplaintClosed,
    /// The target of these is the reservation, never the name.
    SiteNameReleasedByStaff,
    /// They undid that.
    SiteNameGivenBack,
    SiteNameFrozen,
    SiteNameUnfrozen,
    /// A site that we run was made. The target of these is that site.
    SiteMade,
    SiteStarted,
    SiteStopped,
    /// It was deleted. It can be brought back for a while.
    SiteDeleted,
    SiteBroughtBack,
    /// Its maker went on to it from the account page, as its administrator.
    SiteOpened,
    /// The target of this and the rest is the organization.
    OrganizationCreated,
    OrganizationRenamed,
    OrganizationDeleted,
    /// Its members must have two-factor sign-in from now on.
    TwoFactorRequired,
    TwoFactorNotRequired,
    /// Someone left it by themselves.
    OrganizationLeft,
    /// A member of staff looked at it.
    OrganizationOpened,
    /// They stopped it from reserving site names.
    ReservingStopped,
    ReservingAllowed,
    /// Every owner is blocked, and they asked a member to be an owner.
    OwnershipOffered,
    OwnershipOfferTakenBack,
    OwnershipAccepted,
    OwnershipDeclined,
    /// Nobody wants to be an owner, so they told the members that it will be deleted.
    OrganizationEndStarted,
    OrganizationEndCalledOff,
    /// An owner can act again, or nobody else belongs to it any more, so it stays.
    OrganizationEndDropped,
}

/// What someone sees on their account page, because it changes how they get in or how we reach them, or is
/// a reason to look (Decision 46). A site name that was released, and a site that was deleted,
/// can come back for some days.
const SHOWN: [Action; 22] = [
    Action::DeletionAsked,
    Action::AccountKept,
    Action::DeletionDropped,
    Action::LoginConnected,
    Action::LoginRemoved,
    Action::LoginGone,
    Action::NoWayIn,
    Action::PasskeyAdded,
    Action::PasskeyRemoved,
    Action::PasskeyRefused,
    Action::TwoFactorOn,
    Action::TwoFactorOff,
    Action::AppAdded,
    Action::AppRemoved,
    Action::RecoveryCodesAdded,
    Action::RecoveryCodesReplaced,
    Action::RecoveryCodeUsed,
    Action::ContactChanged,
    Action::DataDownloaded,
    Action::SiteNameReleased,
    Action::SiteDeleted,
    Action::ProtectionUndone,
];

impl Action {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AccountCreated => "account_created",
            Self::AccountDeleted => "account_deleted",
            Self::UnusedAccountDeleted => "unused_account_deleted",
            Self::DeletionAsked => "deletion_asked",
            Self::AccountKept => "account_kept",
            Self::DeletionDropped => "deletion_dropped",
            Self::AccountRemoved => "account_removed",
            Self::DeletedAgain => "deleted_again",
            Self::SignedIn => "signed_in",
            Self::Confirmed => "confirmed",
            Self::SignedOutEverywhere => "signed_out_everywhere",
            Self::LoginConnected => "login_connected",
            Self::LoginRemoved => "login_removed",
            Self::LoginGone => "login_gone",
            Self::NoWayIn => "no_way_in",
            Self::SecondStepPassed => "second_step_passed",
            Self::SecondStepFailed => "second_step_failed",
            Self::ConfirmFailed => "confirm_failed",
            Self::ProtectionBegan => "protection_began",
            Self::PasskeyAdded => "passkey_added",
            Self::PasskeyRemoved => "passkey_removed",
            Self::PasskeyRefused => "passkey_refused",
            Self::PasswordAdded => "password_added",
            Self::PasswordChanged => "password_changed",
            Self::PasswordRemoved => "password_removed",
            Self::SignInFailed => "sign_in_failed",
            Self::TwoFactorOn => "two_factor_on",
            Self::TwoFactorOff => "two_factor_off",
            Self::AppAdded => "app_added",
            Self::AppRemoved => "app_removed",
            Self::RecoveryCodesAdded => "recovery_codes_added",
            Self::RecoveryCodesReplaced => "recovery_codes_replaced",
            Self::RecoveryCodeUsed => "recovery_code_used",
            Self::NameChanged => "name_changed",
            Self::ContactChanged => "contact_changed",
            Self::DataDownloaded => "data_downloaded",
            Self::SiteNameReserved => "site_name_reserved",
            Self::SiteNameReleased => "site_name_released",
            Self::SiteNameTakenBack => "site_name_taken_back",
            Self::ProtectionUndone => "protection_undone",
            Self::SiteSetUp => "site_set_up",
            Self::SiteRestored => "site_restored",
            Self::SiteDownloaded => "site_downloaded",
            Self::EveryoneSignedOut => "everyone_signed_out",
            Self::OldCopyDeleted => "old_copy_deleted",
            Self::ReplacedSiteDeleted => "replaced_site_deleted",
            Self::UserInvited => "user_invited",
            Self::InvitationCancelled => "invitation_cancelled",
            Self::InvitationAccepted => "invitation_accepted",
            Self::RoleChanged => "role_changed",
            Self::UserRemoved => "user_removed",
            Self::SignInLinkMade => "sign_in_link_made",
            Self::ConnectionAdded => "connection_added",
            Self::ConnectionChanged => "connection_changed",
            Self::ConnectionRenewed => "connection_renewed",
            Self::ConnectionEnded => "connection_ended",
            Self::ConnectionStolen => "connection_stolen",
            Self::AiPublishingOn => "ai_publishing_on",
            Self::AiPublishingOff => "ai_publishing_off",
            Self::ContactOn => "contact_on",
            Self::ContactOff => "contact_off",
            Self::UpdateStarted => "update_started",
            Self::Updated => "updated",
            Self::UpdateFailed => "update_failed",
            Self::GoingBackStarted => "going_back_started",
            Self::WentBack => "went_back",
            Self::GoingBackFailed => "going_back_failed",
            Self::UpdateChecksOn => "update_checks_on",
            Self::UpdateChecksOff => "update_checks_off",
            Self::PatchesOn => "patches_on",
            Self::PatchesOff => "patches_off",
            Self::PluginInstalled => "plugin_installed",
            Self::PluginUpdated => "plugin_updated",
            Self::PluginOn => "plugin_on",
            Self::PluginOff => "plugin_off",
            Self::PluginWentBack => "plugin_went_back",
            Self::PluginRemoved => "plugin_removed",
            Self::PluginBroughtBack => "plugin_brought_back",
            Self::PluginPaused => "plugin_paused",
            Self::PluginResumed => "plugin_resumed",
            Self::PluginFailed => "plugin_failed",
            Self::PluginKeyApproved => "plugin_key_approved",
            Self::PluginKeyWithdrawn => "plugin_key_withdrawn",
            Self::PluginSettings => "plugin_settings",
            Self::PluginCopied => "plugin_copied",
            Self::PersonalDataCopied => "personal_data_copied",
            Self::PersonalDataDeleted => "personal_data_deleted",
            Self::StaffAdded => "staff_added",
            Self::StaffRemoved => "staff_removed",
            Self::PersonSearched => "person_searched",
            Self::PersonOpened => "person_opened",
            Self::PersonBlocked => "person_blocked",
            Self::BlockLifted => "block_lifted",
            Self::AppealRejected => "appeal_rejected",
            Self::AppealGranted => "appeal_granted",
            Self::AppealWritten => "appeal_written",
            Self::ReviewOpened => "review_opened",
            Self::ReviewClosed => "review_closed",
            Self::NamesWarned => "names_warned",
            Self::WarningEmailSent => "warning_email_sent",
            Self::WarningEmailFailed => "warning_email_failed",
            Self::WarningAnswered => "warning_answered",
            Self::CaseOpened => "case_opened",
            Self::NamesDecided => "names_decided",
            Self::ComplaintAdded => "complaint_added",
            Self::ComplaintOpened => "complaint_opened",
            Self::ComplaintClosed => "complaint_closed",
            Self::SiteNameReleasedByStaff => "site_name_released_by_staff",
            Self::SiteNameGivenBack => "site_name_given_back",
            Self::SiteNameFrozen => "site_name_frozen",
            Self::SiteNameUnfrozen => "site_name_unfrozen",
            Self::SiteMade => "site_made",
            Self::SiteStarted => "site_started",
            Self::SiteStopped => "site_stopped",
            Self::SiteDeleted => "site_deleted",
            Self::SiteBroughtBack => "site_brought_back",
            Self::SiteOpened => "site_opened",
            Self::OrganizationCreated => "organization_created",
            Self::OrganizationRenamed => "organization_renamed",
            Self::OrganizationDeleted => "organization_deleted",
            Self::TwoFactorRequired => "two_factor_required",
            Self::TwoFactorNotRequired => "two_factor_not_required",
            Self::OrganizationLeft => "organization_left",
            Self::OrganizationOpened => "organization_opened",
            Self::ReservingStopped => "reserving_stopped",
            Self::ReservingAllowed => "reserving_allowed",
            Self::OwnershipOffered => "ownership_offered",
            Self::OwnershipOfferTakenBack => "ownership_offer_taken_back",
            Self::OwnershipAccepted => "ownership_accepted",
            Self::OwnershipDeclined => "ownership_declined",
            Self::OrganizationEndStarted => "organization_end_started",
            Self::OrganizationEndCalledOff => "organization_end_called_off",
            Self::OrganizationEndDropped => "organization_end_dropped",
        }
    }
}

/// Who asks for something, and from where.
#[derive(Debug, Clone, Copy)]
pub struct By {
    pub person: Uuid,
    pub ip: IpAddr,
}

/// Add an entry. Inside a transaction it's kept only if the rest is.
pub async fn record(by: By, action: Action, target: Option<Uuid>, provider: Option<&str>) -> laravel::Result<()> {
    add(by.person, Some(by.ip), action, target, provider).await
}

/// Add an entry about something that the app did by itself.
pub async fn record_by_app(person: Uuid, action: Action) -> laravel::Result<()> {
    add(person, None, action, None, None).await
}

/// The same with what it was done to.
pub async fn record_by_app_about(person: Uuid, action: Action, target: Uuid) -> laravel::Result<()> {
    add(person, None, action, Some(target), None).await
}

/// The same with the provider that it's about.
pub async fn record_by_app_to(person: Uuid, action: Action, target: Uuid, provider: &str) -> laravel::Result<()> {
    add(person, None, action, Some(target), Some(provider)).await
}

/// The same with one more word about it, such as a version.
pub async fn record_by_app_with(person: Uuid, action: Action, with: &str) -> laravel::Result<()> {
    add(person, None, action, None, Some(with)).await
}

/// An entry that was just added, for an app that does more than write it down.
#[derive(Debug, Clone)]
pub struct Happened {
    pub person: Uuid,
    pub action: Action,
    pub target: Option<Uuid>,
    /// The key of the provider, if it's about a login.
    pub provider: Option<String>,
}

/// What an app does with each entry, inside the transaction that adds it. See [`Accounts`](crate::Accounts).
pub type Listener = fn(Happened) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send>>;

pub(crate) struct Listening(pub Option<Listener>);

async fn add(
    person: Uuid,
    ip: Option<IpAddr>,
    action: Action,
    target: Option<Uuid>,
    provider: Option<&str>,
) -> laravel::Result<()> {
    entries()
        .insert(values! {
            id: uuid7(),
            person_id: person,
            action: action.as_str(),
            target_id: target,
            provider: provider.map(str::to_owned),
            ip_address: ip.map(|ip| ip.to_canonical().to_string()),
            happened_at: now(),
        })
        .await?;
    match laravel::resolve::<Listening>().await?.0 {
        Some(listener) => {
            let provider = provider.map(str::to_owned);
            listener(Happened {
                person,
                action,
                target,
                provider,
            })
            .await
        }
        None => Ok(()),
    }
}

/// A change of one kind, however often it happened.
#[derive(Debug, Clone, db::FromRow)]
pub struct Change {
    pub action: String,
    /// The provider's key, if it's about a login.
    pub provider: Option<String>,
    pub times: i64,
    pub last_at: Timestamp,
}

/// What changed in how this person gets in, in the last 30 days: one line for each kind and provider, with
/// the latest first. Someone who took over an account can't hide a change from this by signing in once
/// more, nor by making other changes again and again.
pub async fn changes(person: Uuid) -> laravel::Result<Vec<Change>> {
    entries()
        .filter(col("person_id").eq(person) & col("happened_at").gt(now() - ADDRESSES_FOR))
        .filter(col("action").is_in(SHOWN.map(Action::as_str)))
        .group_by(["action", "provider"])
        .select([
            col("action").into(),
            col("provider").into(),
            col("*").count().alias("times"),
            col("happened_at").max().alias("last_at"),
        ])
        .order_by(col("last_at").desc())
        .order_by(col("action"))
        .get()
        .await
}

/// One entry, as others than the person may see it. Without the address.
#[derive(Debug, Clone, db::FromRow)]
pub struct Line {
    pub id: Uuid,
    pub person_id: Uuid,
    /// The name of an [`Action`].
    pub action: String,
    pub target_id: Option<Uuid>,
    /// The key of what someone signed in with.
    pub provider: Option<String>,
    pub happened_at: Timestamp,
}

/// Which entries [`lines`] gives.
#[derive(Debug, Clone)]
pub struct Lines {
    /// Only what this person did.
    pub person: Option<Uuid>,
    /// Only these actions.
    pub actions: Vec<Action>,
    /// Only what came before this entry.
    pub before: Option<Uuid>,
    /// Only what came after this entry.
    pub after: Option<Uuid>,
    /// The newest first, or the oldest.
    pub newest_first: bool,
    pub limit: u64,
}

/// What everyone did, for a log that an administrator reads.
pub async fn lines(asked: &Lines) -> laravel::Result<Vec<Line>> {
    let actions: Vec<&str> = asked.actions.iter().map(|action| action.as_str()).collect();
    let mut lines = entries()
        .filter(col("action").is_in(actions) & col("happened_at").gt(now() - ENTRIES_FOR))
        .select(["id", "person_id", "action", "target_id", "provider", "happened_at"]);
    if let Some(person) = asked.person {
        lines = lines.filter(col("person_id").eq(person));
    }
    if let Some(before) = asked.before {
        lines = lines.filter(col("id").lt(before));
    }
    if let Some(after) = asked.after {
        lines = lines.filter(col("id").gt(after));
    }
    let id = col("id");
    lines
        .order_by(if asked.newest_first { id.desc() } else { id.asc() })
        .limit(asked.limit)
        .get()
        .await
}

/// Note a failed second step after a login at `provider`, or a failed check of someone who is signed in.
/// What was typed is never written down. Tries at the same moment may exceed the most in a day by a few.
pub async fn record_failure(by: By, action: Action, provider: Option<&str>) -> laravel::Result<()> {
    if may_record_failure(by.person, action, provider).await? {
        record(by, action, None, provider).await?;
    }
    Ok(())
}

/// Whether [`record_failure`] would write one more down today.
pub async fn may_record_failure(person: Uuid, action: Action, provider: Option<&str>) -> laravel::Result<bool> {
    let today = failures_of(person, action, now() - DAY);
    let today = match provider {
        Some(provider) => today.filter(col("provider").eq(provider)),
        None => today,
    };
    Ok(today.count().await? < FAILURES_IN_A_DAY)
}

/// Failures of one kind, after one login.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failures {
    pub action: Action,
    pub provider: Option<String>,
    /// On how many days (UTC). How many there were isn't known exactly.
    pub days: usize,
    pub last_at: Timestamp,
}

/// The failures of the last 30 days, in one line for each kind and login, however many there were.
pub async fn failures(person: Uuid) -> laravel::Result<Vec<Failures>> {
    #[derive(db::FromRow)]
    struct Row {
        provider: Option<String>,
        happened_at: Timestamp,
    }
    let mut all: Vec<Failures> = Vec::new();
    for action in [Action::SecondStepFailed, Action::ConfirmFailed] {
        let rows: Vec<Row> = failures_of(person, action, now() - ADDRESSES_FOR)
            .select(["provider", "happened_at"])
            .order_by(col("happened_at").desc())
            .get()
            .await?;
        let mut by_login: BTreeMap<Option<String>, (Timestamp, BTreeSet<i64>)> = BTreeMap::new();
        for row in rows {
            let day = row.happened_at.as_second().div_euclid(24 * 60 * 60);
            let (_, days) = by_login
                .entry(row.provider)
                .or_insert((row.happened_at, BTreeSet::new()));
            days.insert(day);
        }
        all.extend(by_login.into_iter().map(|(provider, (last_at, days))| Failures {
            action,
            provider,
            days: days.len(),
            last_at,
        }));
    }
    Ok(all)
}

fn failures_of(person: Uuid, action: Action, since: Timestamp) -> Builder {
    entries().filter(col("person_id").eq(person) & col("action").eq(action.as_str()) & col("happened_at").gt(since))
}

/// Safe to run from several copies of the app at once.
pub async fn clean_up() -> laravel::Result<()> {
    entries()
        .filter(col("happened_at").le(now() - ENTRIES_FOR))
        .delete()
        .await?;
    entries()
        .filter(col("happened_at").le(now() - ADDRESSES_FOR) & col("ip_address").is_not_null())
        .update(values! { ip_address: None::<String> })
        .await?;
    Ok(())
}

fn entries() -> Builder {
    db::table("audit_log")
}
