//! Emails about an account (record 0007, Decisions 3 to 9).
//!
//! What happened and its email are saved in one transaction, and sent right after:
//!
//! - this file says what is worth an email, and to whom;
//! - `addresses.rs` knows the addresses of an account, also those that just left it;
//! - `outbox.rs` keeps emails until they're sent, and tries again;
//! - `letter.rs` writes them, when they're sent;
//! - `office.rs` opens the supplier that the settings name;
//! - `reports.rs` hears from the supplier what couldn't be delivered.
//!
//! The email plugin sends. Nothing here knows which supplier that is. Without one, nothing is saved.

pub mod addresses;
mod letter;
mod office;
mod outbox;
mod reports;

use componentor_accounts::audit::Happened;
use laravel::db;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

pub use self::letter::{Letter, REPLIES_TO};
pub(crate) use self::office::hears_back;
pub use self::office::{EmailProvider, Office};
pub use self::outbox::{clean_up, send_due};
pub use self::reports::{Taken, take};

use self::outbox::Kind;
use crate::audit::Action;
use crate::hosting;
use crate::session::now;

/// Something that happened in an account, as an email tells it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Event {
    /// The name of an [`Action`].
    what: String,
    /// The key of the provider, if it's about a login.
    login: Option<String>,
    /// The last time.
    at: Timestamp,
    times: u32,
    /// The addresses of the sites that go with the account, if it goes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    sites: Vec<String>,
}

/// What is worth an email to every address of the account (Decision 9), and no more. A changed contact address has
/// [`contact_changed`].
const TOLD: [Action; 19] = [
    Action::LoginConnected,
    Action::LoginRemoved,
    Action::LoginGone,
    Action::NoWayIn,
    Action::PasskeyAdded,
    Action::PasskeyRemoved,
    Action::AppAdded,
    Action::AppRemoved,
    Action::RecoveryCodesAdded,
    Action::RecoveryCodesReplaced,
    Action::TwoFactorOn,
    Action::TwoFactorOff,
    Action::ProtectionBegan,
    Action::ProtectionUndone,
    Action::DeletionAsked,
    Action::AccountKept,
    Action::DeletionDropped,
    Action::AccountDeleted,
    Action::UnusedAccountDeleted,
];

/// The accounts crate calls this for each entry in the log, in the same transaction.
pub(crate) async fn happened(entry: Happened) -> laravel::Result<()> {
    // The person of this entry is the one who asked. The account that goes is the other one.
    let person = match (entry.action, entry.target) {
        (Action::AccountRemoved, Some(removed)) => removed,
        (action, _) if TOLD.contains(&action) => entry.person,
        _ => return Ok(()),
    };
    if !Office::is_open().await? {
        return Ok(());
    }
    let kind = match entry.action {
        Action::AccountRemoved | Action::AccountDeleted | Action::UnusedAccountDeleted => Kind::Deleted,
        _ => Kind::Changes,
    };
    let to = addresses::every(person).await?;
    tell(person, to, kind, entry.action, entry.provider).await
}

/// Someone changed where we reach them. Both addresses are told, and no other. Needs the person's lock.
pub(crate) async fn contact_changed(person: Uuid, before: &str, after: &str) -> laravel::Result<()> {
    if !Office::is_open().await? {
        return Ok(());
    }
    let to = vec![before.to_owned(), after.to_owned()];
    tell(person, to, Kind::Changes, Action::ContactChanged, None).await
}

async fn tell(person: Uuid, to: Vec<String>, kind: Kind, action: Action, login: Option<String>) -> laravel::Result<()> {
    let goes = matches!(
        action,
        Action::DeletionAsked | Action::NoWayIn | Action::AccountDeleted | Action::UnusedAccountDeleted
    );
    let event = Event {
        sites: if goes {
            hosting::go_with(person).await?
        } else {
            Vec::new()
        },
        what: action.as_str().to_owned(),
        login,
        at: now(),
        times: 1,
    };
    for address in addresses::reachable(person, to).await? {
        outbox::add(person, &address, kind, &event).await?;
    }
    outbox::send_after_commit().await
}

/// Email everyone about a notice, in the transaction that saves it. Says how many emails wait now.
pub(crate) async fn notice(id: Uuid) -> laravel::Result<u64> {
    if !Office::is_open().await? {
        return Ok(0);
    }
    let count = outbox::add_notice(id).await?;
    outbox::send_after_commit().await?;
    Ok(count)
}

/// Ask these members whether they want to be the owner of an organization. In the transaction that decides it.
pub(crate) async fn ask_for_an_owner(organization: Uuid, members: &[Uuid]) -> laravel::Result<()> {
    to_members(Kind::OwnerWanted, organization, members).await
}

/// Tell these members that an organization will be deleted. In the transaction that decides it.
pub(crate) async fn tell_of_the_end(organization: Uuid, members: &[Uuid]) -> laravel::Result<()> {
    to_members(Kind::OrganizationEnds, organization, members).await
}

/// Tell these people that we have stopped the site with this name. In the transaction that decides it.
pub(crate) async fn site_stopped(name: Uuid, people: &[Uuid]) -> laravel::Result<()> {
    to_members(Kind::SiteStopped, name, people).await
}

/// Tell these people that somebody has deleted the site with this name. In the transaction that does it.
pub(crate) async fn site_deleted(name: Uuid, people: &[Uuid]) -> laravel::Result<()> {
    to_members(Kind::SiteDeleted, name, people).await
}

/// Tell staff that a visitor has reported a site. In the transaction that saves it.
pub(crate) async fn site_reported(complaint: Uuid, staff: &[Uuid]) -> laravel::Result<()> {
    to_members(Kind::SiteReported, complaint, staff).await
}

async fn to_members(kind: Kind, about: Uuid, people: &[Uuid]) -> laravel::Result<()> {
    if !Office::is_open().await? {
        return Ok(());
    }
    outbox::add_for(kind, about, people).await?;
    outbox::send_after_commit().await
}

/// The kind of the email about an unused account.
pub(crate) const UNUSED: &str = Kind::Unused.as_str();

/// Tell the contact address that the account isn't used. Needs the person's lock.
pub(crate) async fn unused(person: Uuid) -> laravel::Result<()> {
    outbox::add_unused(person).await?;
    outbox::send_after_commit().await
}

/// Everything here of a person whose account is being deleted, except the email that says so.
pub(crate) async fn delete(person: Uuid) -> laravel::Result<()> {
    outbox::delete(person).await?;
    addresses::delete(person).await
}

/// Whether our emails reach people. Pages promise an email only then.
pub async fn arrive() -> laravel::Result<bool> {
    Ok(Office::get().await?.abilities().is_some_and(|can| can.delivers))
}

fn table(name: &str) -> db::Builder {
    db::table(name.to_owned())
}
