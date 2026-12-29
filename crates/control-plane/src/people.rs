//! People, their logins and their accounts (record 0003, Decisions 12, 13, 17 and 41).
//!
//! Everything that changes how someone gets in locks their row in `people` first and reads after that.
//! So two changes at the same moment happen one after the other, on every copy of the app.

use laravel::db::{self, Builder, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;

pub use componentor_accounts::people::{Asker, Entry, Removed};
pub(crate) use componentor_accounts::people::{TRIES, end_every_session, lock, lock_for, start_new_round};

use crate::audit::{self, Action, By};
use crate::bans::{self, blocked_logins};
use crate::roles::Role;
use crate::session::{self, Proof, now};
use crate::sign_in::{Identity, apple};
use crate::{
    deleted, details, emails, fair_names, hosting, leaving, no_way_in, notices, organizations, passkeys, safety,
    second_step, site_names, staff, terms,
};

pub(crate) const PERSONAL: &str = "personal";
pub(crate) const OWNER: &str = Role::Owner.as_str();

#[derive(Debug, Clone, db::FromRow)]
pub struct Person {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    /// Sessions of an earlier round are over.
    pub session_round: i64,
}

/// A way in to someone's account.
#[derive(Debug, Clone, db::FromRow)]
pub struct Login {
    pub id: Uuid,
    pub provider: String,
    pub email: Option<String>,
    pub connected_at: Timestamp,
}

/// A login, with whose it is.
#[derive(Debug, Clone, db::FromRow)]
pub(crate) struct LoginAt {
    pub id: Uuid,
    pub person_id: Uuid,
    pub provider: String,
    pub email: Option<String>,
    pub connected_at: Timestamp,
}

const LOGIN: [&str; 4] = ["id", "provider", "email", "connected_at"];

pub async fn find(id: Uuid) -> laravel::Result<Option<Person>> {
    people()
        .use_write_connection()
        .select(["id", "name", "email", "session_round"])
        .filter(col("id").eq(id))
        .first()
        .await
}

/// A person's logins, oldest first.
pub async fn logins(person: Uuid) -> laravel::Result<Vec<Login>> {
    identities()
        .use_write_connection()
        .select(LOGIN)
        .filter(col("person_id").eq(person))
        .order_by(col("connected_at"))
        .order_by(col("id"))
        .get()
        .await
}

/// This login, if it opens the person's account.
pub async fn login_of(person: Uuid, identity: &Identity) -> laravel::Result<Option<Login>> {
    login(identity)
        .use_write_connection()
        .select(LOGIN)
        .filter(col("person_id").eq(person))
        .first()
        .await
}

/// The login of whoever has this ID at a provider, if it opens an account.
pub(crate) async fn login_at(provider: &str, user_id: &str) -> laravel::Result<Option<LoginAt>> {
    identities()
        .use_write_connection()
        .select(["id", "person_id", "provider", "email", "connected_at"])
        .filter(col("provider").eq(provider) & col("provider_user_id").eq(user_id))
        .first()
        .await
}

/// The person whose account this login opens.
pub async fn owner(identity: &Identity) -> laravel::Result<Option<Uuid>> {
    login(identity).use_write_connection().value("person_id").await
}

/// Whose account a login opens, and the round of their sessions. Disconnecting the login starts a new round.
pub async fn entry(identity: &Identity) -> laravel::Result<Option<Entry>> {
    login(identity)
        .use_write_connection()
        .join("people", col("people.id").eq(col("identities.person_id")))
        .select([
            col("people.id").alias("person"),
            col("people.session_round").alias("round"),
        ])
        .first()
        .await
}

/// The providers someone with this address already signs in with, if there's such an account. Only
/// addresses that a provider has verified count.
pub async fn providers_for(email: &str) -> laravel::Result<Option<Vec<String>>> {
    let person: Option<Uuid> = match people()
        .use_write_connection()
        .filter(col("email").eq(email))
        .value("id")
        .await?
    {
        Some(person) => Some(person),
        None => {
            identities()
                .use_write_connection()
                .filter(col("email").eq(email) & col("email_verified").eq(true))
                .value("person_id")
                .await?
        }
    };
    let Some(person) = person else { return Ok(None) };

    let mut providers: Vec<String> = logins(person).await?.into_iter().map(|login| login.provider).collect();
    providers.dedup();
    Ok(Some(providers))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Created {
    New(Uuid),
    /// The login or its address belongs to an account by now.
    Taken,
    /// There's no verified address to reach the person at.
    NoAddress,
    /// The login belonged to someone who was blocked and deleted the account.
    Blocked,
}

/// Make a person with a personal account, whose only member they are. They must have been told that this
/// accepts the terms.
pub async fn create(identity: &Identity, ip: std::net::IpAddr) -> laravel::Result<Created> {
    let Some(email) = identity.verified_email() else {
        return Ok(Created::NoAddress);
    };
    if providers_for(email).await?.is_some() {
        return Ok(Created::Taken);
    }

    let made = db::transaction_with_attempts(TRIES, async |_| {
        let (person, account, now) = (uuid7(), uuid7(), now());
        // First, because it waits for whoever deletes an account with this login right now.
        let login = add_login(person, identity).await?;
        if blocked_logins::blocks(identity).await? {
            identities().filter(col("id").eq(login)).delete().await?;
            return Ok(Created::Blocked);
        }
        people()
            .insert(values! {
                id: person,
                name: &identity.name,
                email: email,
                created_at: now,
                last_signed_in_at: now,
            })
            .await?;
        terms::accept(person).await?;
        accounts()
            .insert(values! { id: account, kind: PERSONAL, name: &identity.name, created_at: now })
            .await?;
        memberships()
            .insert(values! { account_id: account, person_id: person, role: OWNER, created_at: now })
            .await?;
        let by = By { person, ip };
        audit::record(by, Action::AccountCreated, Some(account), Some(&identity.provider)).await?;
        Ok(Created::New(person))
    })
    .await;

    match made {
        // Someone else was a moment faster, or the same person in another window.
        Err(error) if db::is_unique_violation(&error) => Ok(Created::Taken),
        made => made,
    }
}

/// Note a sign-in, with the address as the provider gives it now. The contact address stays.
pub async fn signed_in(by: By, identity: &Identity) -> laravel::Result<()> {
    // Whoever disconnects this login at the same moment holds the same lock. Without it the database can
    // stop one of the two with a deadlock.
    db::transaction_with_attempts(TRIES, async |_| {
        lock(by.person).await?;
        let theirs = login_of(by.person, identity).await?;
        let before = match &theirs {
            Some(login) => verified_address(login.id).await?,
            None => None,
        };
        login(identity)
            .filter(col("person_id").eq(by.person))
            .update(values! { email: identity.email.clone(), email_verified: identity.email_verified })
            .await?;
        if let Some(before) = before {
            emails::addresses::may_have_left(by.person, &before).await?;
        }
        note_sign_in(by, &identity.provider).await
    })
    .await
}

/// Note a sign-in, with the key of a provider or [`passkeys::KEY`].
pub async fn note_sign_in(by: By, with: &str) -> laravel::Result<()> {
    people()
        .filter(col("id").eq(by.person))
        .update(values! { last_signed_in_at: now(), told_unused_at: None::<Timestamp> })
        .await?;
    audit::record(by, Action::SignedIn, None, Some(with)).await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Connected {
    Done,
    /// It was connected to this account before.
    Already,
    /// It opens another account. Only an empty one can be removed.
    Elsewhere {
        empty: bool,
    },
    /// The account has [`MOST_LOGINS`] already.
    Full,
    /// The login belonged to someone who was blocked and deleted the account.
    Blocked,
    /// The account itself is gone, or this browser was signed out a moment ago.
    Nobody,
}

/// How many logins an account can have, so that nobody can fill it without end.
pub const MOST_LOGINS: usize = 20;

/// Connect a login to a person's account.
pub async fn connect(asker: Asker, identity: &Identity) -> laravel::Result<Connected> {
    let by = asker.by;
    let done = db::transaction_with_attempts(TRIES, async |_| {
        if !lock_for(asker).await? {
            return Ok(Connected::Nobody);
        }
        if let Some(owner) = owner(identity).await? {
            return elsewhere(by.person, owner).await;
        }
        if logins(by.person).await?.len() >= MOST_LOGINS {
            return Ok(Connected::Full);
        }
        let id = add_login(by.person, identity).await?;
        if blocked_logins::blocks(identity).await? {
            identities().filter(col("id").eq(id)).delete().await?;
            return Ok(Connected::Blocked);
        }
        audit::record(by, Action::LoginConnected, Some(id), Some(&identity.provider)).await?;
        Ok(Connected::Done)
    })
    .await;

    match done {
        Err(error) if db::is_unique_violation(&error) => match owner(identity).await? {
            Some(owner) => elsewhere(by.person, owner).await,
            None => Err(error),
        },
        done => done,
    }
}

async fn elsewhere(person: Uuid, owner: Uuid) -> laravel::Result<Connected> {
    if owner == person {
        return Ok(Connected::Already);
    }
    let empty = is_empty(owner).await?;
    Ok(Connected::Elsewhere { empty })
}

/// Delete the empty account that a login opens, and connect the login to a person's own account. The
/// person must have proved that both are theirs.
pub async fn connect_from_empty(asker: Asker, identity: &Identity) -> laravel::Result<Connected> {
    let by = asker.by;
    let Some(other) = owner(identity).await? else {
        return connect(asker, identity).await;
    };
    if other == by.person {
        return Ok(Connected::Already);
    }

    db::transaction_with_attempts(TRIES, async |_| {
        let (may_ask, _) = lock_both(asker, other).await?;
        if !may_ask {
            return Ok(Connected::Nobody);
        }
        // Everything could have changed before the locks.
        if owner(identity).await? != Some(other) || !is_empty(other).await? {
            return Ok(Connected::Elsewhere { empty: false });
        }
        if logins(by.person).await?.len() >= MOST_LOGINS {
            return Ok(Connected::Full);
        }

        // First, because the email about it needs the addresses.
        audit::record(by, Action::AccountRemoved, Some(other), None).await?;
        login(identity)
            .update(values! { person_id: by.person, connected_at: now() })
            .await?;
        delete(other).await?;

        let id = login(identity).value("id").await?;
        audit::record(by, Action::LoginConnected, id, Some(&identity.provider)).await?;
        Ok(Connected::Done)
    })
    .await
}

/// Lock the person who asks, and another one. Says whether the browser that asks is still signed in, and whether
/// the other person is there.
///
/// Always in the same order, so that two of these can't wait for each other.
pub(crate) async fn lock_both(asker: Asker, other: Uuid) -> laravel::Result<(bool, bool)> {
    let me = asker.by.person;
    let (mut may_ask, mut is_there) = (false, false);
    for person in [me.min(other), me.max(other)] {
        if person == me {
            may_ask = lock_for(asker).await?;
        } else {
            is_there = lock(person).await?.is_some();
        }
    }
    Ok((may_ask, is_there))
}

/// Hold up every other change to what an account has: reserving a name, and what staff decide about its names. Says
/// whether the account is there. Whoever locks people too does that first.
pub(crate) async fn lock_account(account: Uuid) -> laravel::Result<bool> {
    let id: Option<Uuid> = accounts()
        .filter(col("id").eq(account))
        .lock_for_update()
        .value("id")
        .await?;
    Ok(id.is_some())
}

/// Delete a person with everything that is only theirs, also an organization with nobody else in it. The log stays
/// (Decision 30), and so does the note about a block, for a while (Decision 29).
///
/// Every new table with something of a person's must be added here. The test
/// `nothing_of_a_deleted_person_stays` fails until it is.
pub async fn delete(person: Uuid) -> laravel::Result<()> {
    bans::person_deleted(person).await?;
    session::end_all(person).await?;
    staff::delete(person).await?;
    second_step::delete(person).await?;
    passkeys::delete(person).await?;
    terms::delete(person).await?;
    notices::delete(person).await?;
    apple::delete_notices(person).await?;
    identities().filter(col("person_id").eq(person)).delete().await?;
    let account = personal_account(person).await?;
    if let Some(account) = account.clone().value("id").await? {
        lock_account(account).await?;
        fair_names::account_deleted(account).await?;
        hosting::account_deleted(account).await?;
        site_names::account_deleted(account).await?;
    }
    hosting::person_deleted(person).await?;
    organizations::person_deleted(person).await?;
    // After the memberships: an organization that writes to its members at this moment has looked at them, so either its
    // email is here by now, or there will be none.
    emails::delete(person).await?;
    account.delete().await?;
    people().filter(col("id").eq(person)).delete().await?;
    deleted::remember(person).await
}

/// The personal account of a person, for a change to it.
pub(crate) async fn personal_account(person: Uuid) -> laravel::Result<Builder> {
    let theirs: Vec<Uuid> = memberships()
        .filter(col("person_id").eq(person))
        .pluck("account_id")
        .await?;
    Ok(accounts().filter(col("id").is_in(theirs) & col("kind").eq(PERSONAL)))
}

/// The ID of the personal account, which everyone has.
pub async fn personal_account_id(person: Uuid) -> laravel::Result<Option<Uuid>> {
    personal_account(person).await?.use_write_connection().value("id").await
}

/// Whether an account holds nothing that anyone could miss (Decision 41): one login, no
/// passkey, no second step, no site name, no open warning, and nothing but the personal account. Nor does it wait to be
/// deleted, is it blocked or staff's.
///
/// Every new table with something of a person's or an account's must be counted here. The test
/// `an_account_with_anything_in_it_is_not_empty` fails until it is.
pub async fn is_empty(person: Uuid) -> laravel::Result<bool> {
    if identities().filter(col("person_id").eq(person)).count().await? != 1 {
        return Ok(false);
    }
    if second_step::has_strong_proof(person).await? {
        return Ok(false);
    }
    // Someone who waits for 7 days can still keep the account. No other way may be quicker.
    if leaving::waits(person).await?.is_some() {
        return Ok(false);
    }
    if bans::is_blocked(person).await? || staff::standing(person).await?.is_some() {
        return Ok(false);
    }
    let theirs: Vec<Uuid> = memberships()
        .filter(col("person_id").eq(person))
        .pluck("account_id")
        .await?;
    let [account] = theirs[..] else { return Ok(false) };
    if site_names::has_any(account).await? || fair_names::is_anything_open(account).await? {
        return Ok(false);
    }
    let kind: Option<String> = accounts().filter(col("id").eq(account)).value("kind").await?;
    let members = memberships().filter(col("account_id").eq(account)).count().await?;
    Ok(kind.as_deref() == Some(PERSONAL) && members == 1)
}

/// Take away a login. One must stay whose provider is among those that are `on`, so that the person
/// can always get in. A passkey doesn't count here: a lost device must never mean a lost account
/// (Decision 17).
///
/// The oldest login stays until another one has been connected for [`safety::PERIOD`]. Otherwise, whoever
/// steals it could connect their own, disconnect it, and leave its owner nothing to undo that with.
/// `proof` is how the person proved who they are: with a passkey or a second step that can't be undone
/// any more, they may do it at once.
///
/// It signs out every other browser: whoever got in with that login is out at once. We also stop writing to
/// its address, if another login has one.
pub async fn remove_login(asker: Asker, id: Uuid, on: &[&str], proof: Proof) -> laravel::Result<Removed> {
    let by = asker.by;
    db::transaction_with_attempts(TRIES, async |_| {
        if !lock_for(asker).await? {
            return Ok(Removed::NotTheirs);
        }
        let logins = logins(by.person).await?;
        let Some(login) = logins.iter().find(|login| login.id == id) else {
            return Ok(Removed::NotTheirs);
        };
        // Oldest first.
        let left: Vec<_> = logins
            .iter()
            .filter(|other| other.id != id && on.contains(&other.provider.as_str()))
            .collect();
        let Some(oldest) = left.first() else {
            return Ok(Removed::LastOne);
        };
        let is_older = (oldest.connected_at, oldest.id) < (login.connected_at, login.id);
        let mut from = oldest.connected_at + safety::PERIOD;
        if !is_older && now() < from && !safety::is_proved_for_good(by.person, proof).await? {
            if let Some(period) = safety::period(by.person).await? {
                from = from.min(period.until());
            }
            let provider = login.provider.clone();
            return Ok(Removed::NotYet { provider, from });
        }

        let verified_address = verified_address(id).await?;
        identities()
            .filter(col("id").eq(id) & col("person_id").eq(by.person))
            .delete()
            .await?;
        if let Some(address) = verified_address {
            emails::addresses::may_have_left(by.person, &address).await?;
        }
        details::keep_reachable(by.person, Some(by.ip)).await?;
        start_new_round(asker).await?;
        audit::record(by, Action::LoginRemoved, Some(id), Some(&login.provider)).await?;
        Ok(Removed::Done(login.provider.clone()))
    })
    .await
}

/// A provider says that this login was deleted there (Decision 40). Unlike [`remove_login`], it can be the last one: it
/// opens nothing any more, whatever we do. Needs the person's lock, in the same transaction.
pub(crate) async fn login_is_gone(login: &LoginAt) -> laravel::Result<()> {
    let person = login.person_id;
    let address = verified_address(login.id).await?;
    identities().filter(col("id").eq(login.id)).delete().await?;
    if let Some(address) = address {
        emails::addresses::may_have_left(person, &address).await?;
    }
    details::keep_reachable(person, None).await?;
    session::end_started_with(person, &login.provider, now()).await?;
    audit::record_by_app_to(person, Action::LoginGone, login.id, &login.provider).await?;
    no_way_in::begins_if_so(person).await
}

async fn verified_address(login: Uuid) -> laravel::Result<Option<String>> {
    let address: Option<Option<String>> = identities()
        .use_write_connection()
        .filter(col("id").eq(login) & col("email_verified").eq(true))
        .value("email")
        .await?;
    Ok(address.flatten())
}

async fn add_login(person: Uuid, identity: &Identity) -> laravel::Result<Uuid> {
    let id = uuid7();
    identities()
        .insert(values! {
            id: id,
            person_id: person,
            provider: &identity.provider,
            provider_user_id: &identity.user_id,
            email: identity.email.clone(),
            email_verified: identity.email_verified,
            connected_at: now(),
        })
        .await?;
    Ok(id)
}

fn login(identity: &Identity) -> Builder {
    identities().filter(col("provider").eq(&identity.provider) & col("provider_user_id").eq(&identity.user_id))
}

fn people() -> Builder {
    db::table("people")
}

fn identities() -> Builder {
    db::table("identities")
}

fn accounts() -> Builder {
    db::table("accounts")
}

fn memberships() -> Builder {
    db::table("memberships")
}
