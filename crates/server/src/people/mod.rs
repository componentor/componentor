//! The people who use the dashboard (record 0006, Decisions 23 to 25): setting up a site, signing in, inviting
//! others and what each may do.
//!
//! A person is two rows with the same ID. `users` is one of the site's records and holds their name, address
//! and roles, with the rules in `componentor_core::access`. `people` holds how they get in, with the rules in
//! `componentor_accounts`. Whatever changes both does it in one transaction.

pub mod commands;
pub mod from_there;
pub mod invitations;
pub mod limits;
pub mod links;
pub mod passwords;
pub mod setup;

use std::collections::HashMap;
use std::net::IpAddr;
use std::time::Duration;

use componentor_accounts::audit::{self, Action, By};
use componentor_accounts::notes::{self, NOTED_WITHIN};
use componentor_accounts::passkeys::{self, Added, Question};
use componentor_accounts::people::{Asker, TRIES};
use componentor_accounts::session::{self, now};
use componentor_accounts::{people, second_step};
use componentor_core::access::identities;
use componentor_core::access::users::{self, NewUser, Standing};
use componentor_core::content::menu::Viewer;
use componentor_core::content::user;
use componentor_core::operations::QUIET_MINUTES;
use componentor_core::ports::Storage as _;
use componentor_core::{Actor, Id, Kind, Query, Record, Scalar};
use componentor_store_laravel::LaravelStore;
use laravel::config::config;
use laravel::db::{self, Builder, col, values};
use laravel::http::Request;
use laravel::session::Session;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::changes::{self, Changes, id, retry};
use crate::connections;

/// The longest name, in letters.
pub const LONGEST_NAME: usize = 100;

/// Someone who can use the dashboard, as they are now.
#[derive(Debug, Clone)]
pub struct Person {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    /// See `componentor_accounts::people`.
    pub round: i64,
    /// What they chose for the dashboard. Nothing follows the browser.
    pub language: Option<String>,
    pub theme: Option<String>,
    pub access: Standing,
    /// When they were last here before now, to say what happened since. Nothing the first time.
    pub away_since: Option<Timestamp>,
    /// The last page they opened, give or take a minute.
    last_there_at: Option<Timestamp>,
}

/// How someone gets in, and what they chose.
#[derive(Debug, db::FromRow)]
struct Row {
    session_round: i64,
    language: Option<String>,
    theme: Option<String>,
    last_there_at: Option<Timestamp>,
    away_since: Option<Timestamp>,
}

/// Both rows of someone who is a user of the site now.
async fn rows(person: Uuid) -> laravel::Result<Option<(Row, Record)>> {
    let row: Option<Row> = one(person)
        .use_write_connection()
        .select(["session_round", "language", "theme", "last_there_at", "away_since"])
        .first()
        .await?;
    let user = LaravelStore::new().load(Kind::User, id(person)).await?;
    Ok(row.zip(user.filter(users::is_active)))
}

/// Who is signed in with this session, if they're still a user of the site and no other browser has signed this
/// one out.
pub async fn signed_in(session: &Session) -> laravel::Result<Option<Uuid>> {
    let Some(person) = session::person(session) else {
        return Ok(None);
    };
    let rows = rows(person).await?;
    let same_round = rows.is_some_and(|(row, _)| session::round(session) == Some(row.session_round));
    Ok(same_round.then_some(person))
}

/// Who looks at a page of the site, whose routes have no session. It only looks, so visiting the site keeps nobody signed
/// in. Whoever isn't signed in, or not any more, is a visitor like any other.
pub async fn viewer(request: &Request) -> laravel::Result<Viewer> {
    let Some((person, round)) = session::look(request).await? else {
        return Ok(Viewer::Visitor);
    };
    match rows(person).await? {
        Some((row, _)) if row.session_round == round => {
            let standing = Standing::of(&LaravelStore::new(), id(person)).await?;
            Ok(Viewer::User(standing.roles))
        }
        _ => Ok(Viewer::Visitor),
    }
}

/// Whether this person is a user of the site right now.
pub async fn is_user(person: Uuid) -> laravel::Result<bool> {
    Ok(rows(person).await?.is_some())
}

/// The person with this ID, if they're a user of the site.
pub async fn find(person: Uuid) -> laravel::Result<Option<Person>> {
    let Some((row, user)) = rows(person).await? else {
        return Ok(None);
    };
    Ok(Some(Person {
        id: person,
        name: text(&user, "display_name"),
        email: text(&user, "email"),
        round: row.session_round,
        language: row.language,
        theme: row.theme,
        access: Standing::of(&LaravelStore::new(), id(person)).await?,
        away_since: row.away_since,
        last_there_at: row.last_there_at,
    }))
}

/// How long someone must have been gone before they come back. The same pause ends a sitting in the history.
const GONE_AFTER: Duration = Duration::from_mins(QUIET_MINUTES.unsigned_abs());

/// Someone opens a page. After a pause this is a new visit, and what happened since the last one is news to them.
pub fn note_visit(person: &mut Person) {
    let (last, now) = (person.last_there_at, now());
    if last.is_some_and(|last| now < last + NOTED_WITHIN) {
        return;
    }
    if last.is_none_or(|last| now >= last + GONE_AFTER) {
        person.away_since = last;
    }
    person.last_there_at = Some(now);
    // When two pages open at once, the first one counts.
    let unchanged = match last {
        Some(last) => col("last_there_at").eq(last),
        None => col("last_there_at").is_null(),
    };
    let there = one(person.id).filter(unchanged);
    let away_since = person.away_since;
    notes::note(format!("visit {}", person.id), async move {
        there
            .update(values! { last_there_at: now, away_since: away_since })
            .await
            .map(drop)
    });
}

/// What this person is called, also when they can't sign in any more. Nothing when they never were here.
pub async fn name_of(person: Uuid) -> laravel::Result<Option<String>> {
    let user = LaravelStore::new().load(Kind::User, id(person)).await?;
    Ok(user.map(|user| text(&user, "display_name")))
}

/// The user with this address, if there is one.
pub async fn with_email(email: &str) -> laravel::Result<Option<Uuid>> {
    let query = Query::new(Kind::User).column_eq("email", Scalar::Text(email.to_owned()));
    let found = LaravelStore::new().query(&query.limit(1)).await?.records;
    Ok(found
        .first()
        .filter(|user| users::is_active(user))
        .map(|user| changes::uuid(user.id)))
}

/// A user in the list.
#[derive(Debug, Clone, Serialize)]
pub struct Listed {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub role: Option<String>,
    pub last_signed_in_at: Option<Timestamp>,
}

/// Every user of the site, by name.
pub async fn list() -> laravel::Result<Vec<Listed>> {
    let users = users::list(&LaravelStore::new()).await?;
    #[derive(db::FromRow)]
    struct Row {
        id: Uuid,
        last_signed_in_at: Option<Timestamp>,
    }
    let rows: Vec<Row> = db::table("people").select(["id", "last_signed_in_at"]).get().await?;
    let seen: HashMap<Uuid, Option<Timestamp>> = rows.into_iter().map(|row| (row.id, row.last_signed_in_at)).collect();
    Ok(users
        .into_iter()
        .map(|(user, roles)| {
            let id = changes::uuid(user.id);
            Listed {
                id,
                name: text(&user, "display_name"),
                email: text(&user, "email"),
                role: roles.into_iter().next(),
                last_signed_in_at: seen.get(&id).copied().flatten(),
            }
        })
        .collect())
}

/// How someone who is new gets in the next time.
#[derive(Debug, Clone, Copy)]
pub enum WayIn<'a> {
    Passkey {
        /// What it's called in their list.
        name: &'a str,
        answer: &'a passkeys::NewPasskey,
        question: &'a Question,
    },
    Password(&'a passwords::Hash),
    /// Their account at componentor.com, by its ID.
    There(Uuid),
    /// Only with links that the server prints, until they add something else.
    ServerLinks,
}

/// Someone to be.
#[derive(Debug, Clone, Copy)]
pub struct Newcomer<'a> {
    pub id: Uuid,
    pub name: &'a str,
    pub email: &'a str,
    pub way_in: WayIn<'a>,
}

/// The device's answer wasn't good, or came too late. Whatever was being written is undone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BadPasskey;

impl std::fmt::Display for BadPasskey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the new passkey can't be used")
    }
}

impl std::error::Error for BadPasskey {}

/// Add someone who has everything they need to get in. Runs inside the transaction of what let them.
async fn arrive(mut changes: Changes, new: Newcomer<'_>, role: Id, ip: IpAddr) -> laravel::Result<()> {
    let storage = LaravelStore::new();
    let user = NewUser {
        id: id(new.id),
        name: new.name,
        email: new.email,
    };
    users::add(&storage, &mut changes, user, role).await?;
    if let WayIn::There(there) = new.way_in {
        identities::add(&mut changes, user.id, from_there::KEY, &there.to_string())?;
    }
    storage.apply(&changes.build()).await?;
    db::table("people").insert(values! { id: new.id }).await?;
    let asker = Asker {
        by: By { person: new.id, ip },
        round: 0,
    };
    match new.way_in {
        WayIn::Passkey { name, answer, question } => {
            if passkeys::add(asker, name, answer, question).await? != Added::Done {
                return Err(BadPasskey.into());
            }
        }
        WayIn::Password(hash) => {
            passwords::set(asker, hash).await?;
        }
        WayIn::There(_) | WayIn::ServerLinks => {}
    }
    Ok(())
}

/// Someone has just signed in with `with`.
pub async fn note_sign_in(by: By, with: &str) -> laravel::Result<()> {
    one(by.person).update(values! { last_signed_in_at: now() }).await?;
    audit::record(by, Action::SignedIn, None, Some(with)).await
}

/// What someone chose for the dashboard. Nothing follows the browser.
pub async fn choose_look(person: Uuid, language: Option<&str>, theme: Option<&str>) -> laravel::Result<()> {
    one(person)
        .update(values! { language: language.map(str::to_owned), theme: theme.map(str::to_owned) })
        .await?;
    Ok(())
}

/// Give yourself another name.
pub async fn rename(by: By, name: &str) -> laravel::Result<()> {
    retry(|| async {
        db::transaction_with_attempts(TRIES, async |_| {
            let storage = LaravelStore::new();
            let user = storage.load(Kind::User, id(by.person)).await?;
            let Some(user) = user.filter(users::is_active) else {
                return Ok(());
            };
            let after = user.clone().with("display_name", Scalar::Text(name.to_owned()));
            let mut changes = changes::by(Actor::user(user.id))?;
            user::save(&storage, &mut changes, &user, after).await?;
            storage.apply(&changes.build()).await?;
            audit::record(by, Action::NameChanged, None, None).await
        })
        .await
    })
    .await
}

/// Give a user another role. It counts from their next request, because what they may do is read at each one. The core refuses what `by` may not do, and to leave the site without an
/// administrator.
pub async fn change_role(by: By, user: Uuid, role: &str) -> laravel::Result<()> {
    retry(|| async {
        db::transaction_with_attempts(TRIES, async |_| {
            let storage = LaravelStore::new();
            let access = Standing::of(&storage, id(by.person)).await?;
            let mut changes = changes::by(Actor::user(access.user()))?;
            users::change_role(&storage, &mut changes, &access, id(user), role).await?;
            storage.apply(&changes.build()).await?;
            audit::record(by, Action::RoleChanged, Some(user), None).await
        })
        .await
    })
    .await
}

/// Take a user off the site, with everything about how they get in. They are signed out everywhere.
pub async fn remove(by: By, user: Uuid) -> laravel::Result<()> {
    retry(|| async {
        db::transaction_with_attempts(TRIES, async |_| {
            let storage = LaravelStore::new();
            let access = Standing::of(&storage, id(by.person)).await?;
            let mut changes = changes::by(Actor::user(access.user()))?;
            users::remove(&storage, &mut changes, &access, id(user)).await?;
            storage.apply(&changes.build()).await?;
            // Waits for a passkey that is being added at the same moment, and it finds nobody after this.
            people::lock(user).await?;
            passkeys::delete(user).await?;
            passwords::delete(user).await?;
            second_step::delete(user).await?;
            links::forget_of(user).await?;
            connections::end_all_of(user).await?;
            one(user).delete().await?;
            audit::record(by, Action::UserRemoved, Some(user), None).await
        })
        .await
    })
    .await?;
    session::end_all(user).await
}

/// Whether browsers allow passkeys at the site's address: on `localhost`, or on a domain with HTTPS.
#[must_use]
pub fn passkeys_work() -> bool {
    let url = &config().app.url;
    let (scheme, rest) = url.split_once("://").unwrap_or(("", url));
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit_once(':').map_or(host, |(host, _)| host);
    let is_address = host.starts_with('[') || host.parse::<IpAddr>().is_ok();
    host == "localhost" || (scheme == "https" && !host.is_empty() && !is_address)
}

/// Whether what someone sends to the site can't be read on its way, as far as `APP_URL` says. On the same computer nothing
/// is on its way.
#[must_use]
pub fn is_encrypted() -> bool {
    let url = &config().app.url;
    let host = url
        .strip_prefix("http://")
        .map(|rest| rest.split(['/', ':', '?', '#']).next().unwrap_or_default());
    host.is_none_or(|host| host == "localhost" || host == "127.0.0.1")
}

/// A name without what can't be seen, or nothing if it's empty or too long.
#[must_use]
pub fn name(typed: &str) -> Option<String> {
    let name: String = typed.chars().filter(|one| !one.is_control()).collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    (!name.is_empty() && name.chars().count() <= LONGEST_NAME).then_some(name)
}

fn text(record: &Record, column: &str) -> String {
    match record.get(column) {
        Some(Scalar::Text(text)) => text.clone(),
        _ => String::new(),
    }
}

fn one(person: Uuid) -> Builder {
    db::table("people").filter(col("id").eq(person))
}
