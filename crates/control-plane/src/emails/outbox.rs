//! Emails that wait, until they're sent or given up.
//!
//! Several copies of the app send at the same time. One claims an email before it sends, so that no other does. If it
//! stops before it has noted the answer, another one sends the email again when the claim is over: a rare second copy
//! is better than an email about someone's account that never comes.

use std::time::Duration;

use componentor_email::{Address, Field, Message, Outcome, Problem, Reason, Sender};
use laravel::db::{self, Builder, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;
use laravel::{foundation, task};

use super::letter::{self, FROM, REPLIES_TO};
use super::office::Office;
use super::{Event, addresses, reports};
use crate::people;
use crate::session::now;
use crate::unused;

const MINUTE: Duration = Duration::from_mins(1);
const HOUR: Duration = Duration::from_hours(1);
const DAY: Duration = Duration::from_hours(24);

/// Several changes within this time become one email, except the first.
const TOGETHER: Duration = MINUTE.saturating_mul(10);

/// How long we try (Decision 7).
pub(super) const TRIED_FOR: Duration = DAY.saturating_mul(3);

/// How long to wait after each try that failed. The last one counts for all that follow.
const WAITS: [Duration; 8] = [
    MINUTE,
    MINUTE.saturating_mul(5),
    MINUTE.saturating_mul(15),
    MINUTE.saturating_mul(30),
    HOUR,
    HOUR.saturating_mul(2),
    HOUR.saturating_mul(4),
    HOUR.saturating_mul(6),
];

/// How long one copy has for one email. The plugin gives up sooner.
const CLAIMED_FOR: Duration = MINUTE.saturating_mul(5);

/// How long we remember which email went to which address, without its text. A supplier may tell us only days later
/// that it didn't arrive.
const SENT_KEPT_FOR: Duration = DAY.saturating_mul(7);

/// How long after the last email to a deleted account the supplier is asked to forget its addresses. By then it knows
/// whether that email arrived.
const FORGOTTEN_AFTER: Duration = DAY.saturating_mul(3);

/// How many failures in a row end the round. The next one begins within a minute.
const FAILURES_IN_A_ROW: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// What changed in the account. The content is a list of [`Event`].
    Changes,
    /// The account is deleted. The content is the same, with what else hadn't been told yet.
    Deleted,
    /// Nobody uses the account, and it will be deleted. It has no content: the letter looks again whether that is so.
    Unused,
    /// Someone is asked to be the owner of an organization. The content is its ID, and the letter looks again.
    OwnerWanted,
    /// An organization will be deleted. The same goes for this.
    OrganizationEnds,
    /// We have stopped a site, because staff took or froze its name. The content is the ID of the name, and the letter
    /// looks whether it's still so.
    SiteStopped,
    /// Somebody has deleted a site. The same goes for this.
    SiteDeleted,
    /// For staff: somebody has reported a site. The content is the ID of the complaint.
    SiteReported,
    /// A notice to everyone. The content is its ID.
    Notice,
    /// Not an email: the supplier must forget the address of a deleted account.
    Forget,
    /// Not an email: the supplier must stop refusing the address.
    Unblock,
}

impl Kind {
    const ALL: [Self; 11] = [
        Self::Changes,
        Self::Deleted,
        Self::Unused,
        Self::OwnerWanted,
        Self::OrganizationEnds,
        Self::SiteStopped,
        Self::SiteDeleted,
        Self::SiteReported,
        Self::Notice,
        Self::Forget,
        Self::Unblock,
    ];

    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::Changes => "changes",
            Self::Deleted => "deleted",
            Self::Unused => "unused",
            Self::OwnerWanted => "owner_wanted",
            Self::OrganizationEnds => "organization_ends",
            Self::SiteStopped => "site_stopped",
            Self::SiteDeleted => "site_deleted",
            Self::SiteReported => "site_reported",
            Self::Notice => "notice",
            Self::Forget => "forget",
            Self::Unblock => "unblock",
        }
    }
}

/// One row, as whoever has claimed it reads it.
#[derive(Debug, db::FromRow)]
struct Row {
    id: Uuid,
    person_id: Uuid,
    address: String,
    kind: String,
    content: Option<String>,
    tries: i64,
    until: Timestamp,
}

const ROW: [&str; 7] = ["id", "person_id", "address", "kind", "content", "tries", "until"];

/// Tell one address about something that happened. Needs the person's lock, in the same transaction.
pub(super) async fn add(person: Uuid, address: &str, kind: Kind, event: &Event) -> laravel::Result<()> {
    if let Some((id, mut events)) = waiting(person, address).await? {
        join(&mut events, event);
        emails()
            .filter(col("id").eq(id))
            .update(values! { content: serde_json::to_string(&events)? })
            .await?;
        if kind == Kind::Deleted {
            // There won't be more, so it goes now.
            emails()
                .filter(col("id").eq(id))
                .update(values! { kind: kind.as_str(), send_at: now(), until: now() + TRIED_FOR })
                .await?;
        }
        return Ok(());
    }
    let send_at = match kind {
        Kind::Changes => after_the_last(person, address).await?,
        _ => now(),
    };
    let content = serde_json::to_string(&[event])?;
    insert(person, address, kind, Some(content), send_at).await
}

/// The email to this address that nobody has begun to send, locked, with what it says so far.
async fn waiting(person: Uuid, address: &str) -> laravel::Result<Option<(Uuid, Vec<Event>)>> {
    let id: Option<Uuid> = changes_to(person, address)
        .filter(col("tries").eq(0) & col("sent_at").is_null())
        .value("id")
        .await?;
    let Some(id) = id else { return Ok(None) };
    // Whoever sends it may have claimed it a moment ago.
    let content: Option<Option<String>> = emails()
        .filter(col("id").eq(id) & col("tries").eq(0) & col("sent_at").is_null())
        .lock_for_update()
        .value("content")
        .await?;
    let Some(content) = content.flatten() else {
        return Ok(None);
    };
    Ok(Some((id, serde_json::from_str(&content)?)))
}

/// Nobody can make an email long by doing the same again and again.
fn join(events: &mut Vec<Event>, event: &Event) {
    let same = events
        .iter()
        .position(|other| (&other.what, &other.login) == (&event.what, &event.login));
    let mut event = event.clone();
    if let Some(same) = same {
        event.times += events.remove(same).times;
    }
    events.push(event);
}

/// Now, or [`TOGETHER`] after the last email about changes to this address.
async fn after_the_last(person: Uuid, address: &str) -> laravel::Result<Timestamp> {
    #[derive(db::FromRow)]
    struct Last {
        made_at: Timestamp,
        sent_at: Option<Timestamp>,
    }
    let last: Option<Last> = changes_to(person, address)
        .select(["made_at", "sent_at"])
        .order_by(col("id").desc())
        .first()
        .await?;
    let next = last.map(|last| last.sent_at.unwrap_or(last.made_at) + TOGETHER);
    Ok(next.map_or_else(now, |next| next.max(now())))
}

fn changes_to(person: Uuid, address: &str) -> Builder {
    emails()
        .use_write_connection()
        .filter(col("person_id").eq(person) & col("address").eq(address) & col("kind").eq(Kind::Changes.as_str()))
}

async fn insert(
    person: Uuid,
    address: &str,
    kind: Kind,
    content: Option<String>,
    send_at: Timestamp,
) -> laravel::Result<()> {
    emails()
        .insert(values! {
            id: uuid7(),
            person_id: person,
            address: address,
            kind: kind.as_str(),
            content: content,
            can_wait: false,
            made_at: now(),
            send_at: send_at,
            until: send_at + TRIED_FOR,
        })
        .await?;
    Ok(())
}

/// One email about a notice to the contact address of everyone who can be reached. Every other email goes first.
pub(super) async fn add_notice(notice: Uuid) -> laravel::Result<u64> {
    add_for_all(Kind::Notice, notice, contacts().get().await?).await
}

/// One email about an organization, a site or a report to the contact address of each of these people who can be reached.
pub(super) async fn add_for(kind: Kind, about: Uuid, people: &[Uuid]) -> laravel::Result<()> {
    // Databases take only so many values in one question.
    for some in people.chunks(AT_ONCE) {
        let readers = contacts().filter(col("id").is_in(some.to_vec())).get().await?;
        add_for_all(kind, about, readers).await?;
    }
    Ok(())
}

const AT_ONCE: usize = 200;

#[derive(db::FromRow)]
struct Reader {
    id: Uuid,
    email: String,
}

/// Everyone whose contact address takes our emails, as [`Reader`].
fn contacts() -> Builder {
    let unreachable = super::table("unreachable_addresses").filter(
        col("unreachable_addresses.person_id").eq(col("people.id"))
            & col("unreachable_addresses.address").eq(col("people.email")),
    );
    db::table("people")
        .use_write_connection()
        .select(["id", "email"])
        .filter(!db::exists(unreachable))
}

async fn add_for_all(kind: Kind, about: Uuid, readers: Vec<Reader>) -> laravel::Result<u64> {
    let mut count = 0;
    for some in readers.chunks(AT_ONCE) {
        let rows: Vec<_> = some
            .iter()
            .map(|reader| {
                values! {
                    id: uuid7(),
                    person_id: reader.id,
                    address: &reader.email,
                    kind: kind.as_str(),
                    content: about.to_string(),
                    can_wait: kind == Kind::Notice,
                    made_at: now(),
                    send_at: now(),
                    until: now() + TRIED_FOR,
                }
            })
            .collect();
        count += emails().insert(rows).await?;
    }
    Ok(count)
}

/// Tell the contact address that nobody uses the account, unless such an email waits or went out lately. Needs the
/// person's lock.
pub(super) async fn add_unused(person: Uuid) -> laravel::Result<()> {
    let is_told = emails()
        .use_write_connection()
        .filter(col("person_id").eq(person) & col("kind").eq(Kind::Unused.as_str()))
        .exists()
        .await?;
    if is_told {
        return Ok(());
    }
    if let Some(address) = addresses::contact(person).await? {
        insert(person, &address, Kind::Unused, None, now()).await?;
    }
    Ok(())
}

/// Ask the supplier to take emails to this address again.
pub(super) async fn unblock(person: Uuid, address: &str) -> laravel::Result<()> {
    if Office::get().await?.abilities().is_some_and(|can| can.forgets) {
        insert(person, address, Kind::Unblock, None, now()).await?;
        send_after_commit().await?;
    }
    Ok(())
}

pub(super) async fn delete(person: Uuid) -> laravel::Result<()> {
    emails()
        .filter(col("person_id").eq(person) & col("kind").ne(Kind::Deleted.as_str()))
        .delete()
        .await?;
    Ok(())
}

/// Send as soon as the transaction is over, without holding anyone up. A command or a test leaves it to the next
/// round.
pub(super) async fn send_after_commit() -> laravel::Result<()> {
    db::after_commit(async || {
        if foundation::host().is_some_and(|host| host.is_server()) {
            // While the app stops, nothing new begins. The next copy sends it.
            let _ = task::background(send_due());
        }
        Ok(())
    })
    .await
}

/// Send everything whose time has come. Safe to run from several copies of the app at once.
pub async fn send_due() -> laravel::Result<()> {
    let office = Office::get().await?;
    let Some(sender) = office.sender() else { return Ok(()) };
    let Some(turn) = office.begin() else { return Ok(()) };
    loop {
        send_all(&office, sender).await?;
        if !turn.has_more() {
            return Ok(());
        }
    }
}

async fn send_all(office: &Office, sender: &Sender) -> laravel::Result<()> {
    let mut failures = 0;
    loop {
        // A few at a time, so that a warning isn't stuck behind thousands of notices.
        let due: Vec<Uuid> = emails()
            .use_write_connection()
            .filter(col("sent_at").is_null() & col("send_at").le(now()) & is_free())
            .order_by(col("can_wait"))
            .order_by(col("send_at"))
            .order_by(col("id"))
            .limit(10)
            .pluck("id")
            .await?;
        if due.is_empty() {
            return Ok(());
        }
        for id in due {
            if office.is_resting() {
                return Ok(());
            }
            match send_one(office, sender, id).await? {
                Went::Well => failures = 0,
                Went::Wrong => failures += 1,
                Went::Nowhere => return Ok(()),
            }
            if failures == FAILURES_IN_A_ROW {
                return Ok(());
            }
        }
    }
}

/// Nobody is sending it, or whoever was has stopped.
fn is_free() -> db::Condition {
    col("claimed_until").is_null() | col("claimed_until").le(now())
}

enum Went {
    Well,
    /// This one has to wait.
    Wrong,
    /// All of them have to wait.
    Nowhere,
}

async fn send_one(office: &Office, sender: &Sender, id: Uuid) -> laravel::Result<Went> {
    let claim = uuid7();
    let is_mine = emails()
        .filter(col("id").eq(id) & col("sent_at").is_null() & is_free())
        .update(values! { claim: claim, claimed_until: now() + CLAIMED_FOR, tries: col("tries") + 1 })
        .await?;
    if is_mine == 0 {
        return Ok(Went::Well);
    }
    let mine = || emails().filter(col("id").eq(id) & col("claim").eq(claim));
    let row: Option<Row> = mine().use_write_connection().select(ROW).first().await?;
    let Some(row) = row else { return Ok(Went::Well) };
    let kind = Kind::ALL.into_iter().find(|kind| kind.as_str() == row.kind);
    let Some(kind) = kind.filter(|_| now() < row.until) else {
        give_up(&row, "it waited too long");
        mine().delete().await?;
        return Ok(Went::Well);
    };

    let (after, reason) = match kind {
        Kind::Forget | Kind::Unblock => {
            // Someone may have made an account with it since then.
            if kind == Kind::Unblock || !addresses::is_used(&row.address).await? {
                match sender.forget(&row.address).await {
                    Ok(()) => {
                        mine().delete().await?;
                        return Ok(Went::Well);
                    }
                    Err(later) => (later.after, later.reason),
                }
            } else {
                mine().delete().await?;
                return Ok(Went::Well);
            }
        }
        Kind::Changes
        | Kind::Deleted
        | Kind::Unused
        | Kind::OwnerWanted
        | Kind::OrganizationEnds
        | Kind::SiteStopped
        | Kind::SiteDeleted
        | Kind::SiteReported
        | Kind::Notice => {
            let content = row.content.as_deref().unwrap_or_default();
            let letter = letter::write(kind, row.person_id, &row.address, content).await?;
            let Some(letter) = letter else {
                mine().delete().await?;
                return Ok(Went::Well);
            };
            let message = Message {
                id: row.id.to_string(),
                from: Address::named(FROM, "Componentor"),
                to: Address::new(&row.address),
                reply_to: Some(Address::new(REPLIES_TO)),
                subject: letter.subject.clone(),
                text: letter.text(),
                html: Some(letter.html()?),
            };
            match sender.send(&message).await {
                Outcome::Accepted { .. } => {
                    accepted(&row, claim, kind, sender.abilities().forgets).await?;
                    return Ok(Went::Well);
                }
                Outcome::Refused { reason } => {
                    refused(&row, claim, kind, reason, sender.abilities().forgets).await?;
                    return Ok(Went::Well);
                }
                Outcome::TryAgain { after, reason, .. } => (after, reason),
            }
        }
    };

    let tries = usize::try_from(row.tries).unwrap_or(usize::MAX);
    let wait = WAITS[tries.saturating_sub(1).min(WAITS.len() - 1)].max(after.unwrap_or_default());
    let needs_a_person = reason.problem.needs_a_person();
    if needs_a_person {
        tracing::error!("emails can't be sent until someone puts it right: {reason}");
    } else {
        tracing::warn!("an email waits, because {reason}");
    }
    if now() + wait >= row.until {
        give_up(&row, &reason.to_string());
        after_the_last_try(&row, claim, kind, sender.abilities().forgets).await?;
    } else {
        mine()
            .update(values! { send_at: now() + wait, claim: None::<Uuid>, claimed_until: None::<Timestamp> })
            .await?;
    }
    if let Some(after) = after {
        // It asks us, not this one email, to wait.
        office.rest_until(now() + after);
        return Ok(Went::Nowhere);
    }
    Ok(if needs_a_person { Went::Nowhere } else { Went::Wrong })
}

fn give_up(row: &Row, why: &str) {
    tracing::error!(email = %row.id, kind = row.kind, "an email is given up: {why}");
}

async fn accepted(row: &Row, claim: Uuid, kind: Kind, forgets: bool) -> laravel::Result<()> {
    if kind == Kind::Deleted {
        return after_the_last_try(row, claim, kind, forgets).await;
    }
    db::transaction_with_attempts(people::TRIES, async |_| {
        if kind == Kind::Unused && people::lock(row.person_id).await?.is_some() {
            unused::told(row.person_id).await?;
        }
        claimed(row, claim)
            .update(values! {
                content: None::<String>, sent_at: now(), claim: None::<Uuid>, claimed_until: None::<Timestamp>,
            })
            .await?;
        Ok(())
    })
    .await
}

async fn refused(row: &Row, claim: Uuid, kind: Kind, reason: Reason, forgets: bool) -> laravel::Result<()> {
    if matches!(reason.problem, Problem::Address | Problem::Message(Field::To)) {
        tracing::warn!(email = %row.id, kind = row.kind, "an email can't be delivered: {reason}");
        db::transaction_with_attempts(people::TRIES, async |_| {
            if people::lock(row.person_id).await?.is_some() {
                addresses::cannot_be_reached(row.person_id, &row.address).await?;
            }
            Ok(())
        })
        .await?;
    } else {
        give_up(row, &reason.to_string());
    }
    after_the_last_try(row, claim, kind, forgets).await
}

/// Nothing more goes to this address with this email. After a deletion, the supplier must forget it too.
async fn after_the_last_try(row: &Row, claim: Uuid, kind: Kind, forgets: bool) -> laravel::Result<()> {
    if kind == Kind::Deleted && forgets {
        let at = now() + FORGOTTEN_AFTER;
        claimed(row, claim)
            .update(values! {
                kind: Kind::Forget.as_str(), content: None::<String>, send_at: at, until: at + TRIED_FOR, tries: 0,
                claim: None::<Uuid>, claimed_until: None::<Timestamp>,
            })
            .await?;
    } else {
        claimed(row, claim).delete().await?;
    }
    Ok(())
}

fn claimed(row: &Row, claim: Uuid) -> Builder {
    emails().filter(col("id").eq(row.id) & col("claim").eq(claim))
}

/// Safe to run from several copies of the app at once.
pub async fn clean_up() -> laravel::Result<()> {
    emails()
        .filter(col("sent_at").le(now() - SENT_KEPT_FOR))
        .delete()
        .await?;
    // Only when nothing sends any more, such as after the supplier is taken out of the settings.
    let forgotten = emails()
        .filter(col("sent_at").is_null() & col("until").le(now() - HOUR))
        .delete()
        .await?;
    if forgotten > 0 {
        tracing::error!("{forgotten} emails are given up: nothing has sent them");
    }
    addresses::clean_up().await?;
    reports::clean_up().await
}

pub(super) fn emails() -> Builder {
    super::table("emails")
}
