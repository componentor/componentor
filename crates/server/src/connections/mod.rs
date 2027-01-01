//! Connected AI tools (record 0006, Decisions 11 to 14 and 21): signing in to a site from another program, with
//! OAuth 2.1 as the MCP specification of 2026-07-28 asks for it.
//!
//! A tool sends someone to this site, where they choose what it may do. From then on there is a
//! [`Connection`] between the two, and the tool acts for that person until it ends.
//!
//! | Module | What it does |
//! |---|---|
//! | `addresses` | the site's own addresses for tools, and who may call them from where |
//! | `clients` | the programs, and how they say who they are |
//! | `documents` | fetching what a program says about itself, without asking the wrong server |
//! | `limits` | how often, how many and for how long |
//! | `names` | what a program calls itself, and whether it's a name that belongs to someone else |
//! | `redirects` | where people may be sent back to |
//! | `requests` | what a tool asks for when it sends someone here |
//! | `tokens` | what proves that a request comes from a connected tool |
//!
//! What a tool may do is up to the core, which asks at each call what the person may do right now.

pub mod addresses;
pub mod clients;
pub mod documents;
pub mod limits;
pub(crate) mod names;
pub mod redirects;
pub mod requests;
pub mod tokens;

use componentor_accounts::audit::{self, Action, By};
use componentor_accounts::notes::{self, NOTED_WITHIN};
use componentor_accounts::people::TRIES;
use componentor_accounts::session::{hex, now};
use componentor_core::Error;
use componentor_core::access::roles::MANAGE_OPTIONS;
use componentor_core::access::users::Standing;
use componentor_core::access::{self, Caller, Permissions, Through};
use componentor_store_laravel::LaravelStore;
use laravel::db::{self, Builder, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;
use sha2::{Digest, Sha256};

use self::addresses::Door;
use crate::changes;
use crate::people;

/// A tool that acts for a person, until one of them ends it or the time is up.
#[derive(Debug, Clone, db::FromRow)]
#[allow(clippy::struct_excessive_bools, reason = "each is a switch that the person sees")]
pub struct Connection {
    pub id: Uuid,
    pub person_id: Uuid,
    client_id: Uuid,
    /// What the history calls it.
    pub tool: String,
    may_read: bool,
    may_write: bool,
    may_trash: bool,
    may_create_types: bool,
    may_upload: bool,
    may_change_templates: bool,
    may_write_css: bool,
    may_use_plugins: bool,
    may_publish: bool,
    /// It opens the API, and not the MCP server.
    pub is_for_api: bool,
    pub redirect_uri: String,
    code_challenge: String,
    pub agreed_at: Timestamp,
    /// When the person must have renewed it.
    pub renew_by: Timestamp,
    pub connected_at: Option<Timestamp>,
    pub last_used_at: Timestamp,
}

impl Connection {
    /// What the person lets it do. What it really may do can be less.
    #[must_use]
    pub const fn may(&self) -> Permissions {
        Permissions {
            read: self.may_read,
            write: self.may_write,
            trash: self.may_trash,
            types: self.may_create_types,
            upload: self.may_upload,
            templates: self.may_change_templates,
            css: self.may_write_css,
            plugins: self.may_use_plugins,
            publish: self.may_publish,
        }
    }

    /// What its tokens open.
    #[must_use]
    pub const fn door(&self) -> Door {
        if self.is_for_api { Door::Api } else { Door::Mcp }
    }

    /// When it ends if nobody uses it.
    #[must_use]
    pub fn unused_until(&self) -> Timestamp {
        self.last_used_at + limits::UNUSED_FOR
    }

    /// The same, with a use that isn't written down yet: that is done after the answer.
    fn used_at(mut self, at: Option<Timestamp>) -> Self {
        self.last_used_at = at.map_or(self.last_used_at, |at| at.max(self.last_used_at));
        self
    }

    fn is_live(&self) -> bool {
        self.connected_at.is_some() && self.renew_by > now() && self.unused_until() > now()
    }

    /// Who is calling, as the core knows them.
    #[must_use]
    pub fn caller(&self) -> Caller {
        Caller {
            user: changes::id(self.person_id),
            through: Through::Ai(access::Connection {
                id: self.id.to_string(),
                tool: self.tool.clone(),
                may: self.may(),
            }),
        }
    }
}

/// What someone agreed to on their own site.
#[derive(Debug, Clone, Copy)]
pub struct Agreement<'a> {
    pub client: &'a clients::Client,
    pub redirect_uri: &'a str,
    pub code_challenge: &'a str,
    pub may: Permissions,
    pub door: Door,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Agreed {
    /// The code to send to the tool.
    Done(String),
    /// The person has as many as one can have.
    TooMany,
    /// The program was forgotten at this moment.
    Gone,
}

/// Someone lets a tool act for them. The tool is connected once it has exchanged the code.
pub async fn agree(by: By, agreement: Agreement<'_>) -> laravel::Result<Agreed> {
    db::transaction_with_attempts(TRIES, async |_| {
        // Waits if the person is being removed at this moment, and finds nobody after that.
        if componentor_accounts::people::lock(by.person).await?.is_none() {
            return Ok(Agreed::Gone);
        }
        if live().filter(col("person_id").eq(by.person)).count().await? >= limits::MOST_CONNECTIONS {
            return Ok(Agreed::TooMany);
        }
        if !clients::note_use(agreement.client.id).await? {
            return Ok(Agreed::Gone);
        }
        let (id, may) = (uuid7(), agreement.may);
        connections()
            .insert(values! {
                id: id,
                person_id: by.person,
                client_id: agreement.client.id,
                tool: agreement.client.tool(agreement.redirect_uri),
                may_read: may.read,
                may_write: may.write,
                may_trash: may.trash,
                may_create_types: may.types,
                may_upload: may.upload,
                may_change_templates: may.templates,
                may_write_css: may.css,
                may_use_plugins: may.plugins,
                may_publish: may.publish,
                is_for_api: agreement.door == Door::Api,
                redirect_uri: agreement.redirect_uri,
                code_challenge: agreement.code_challenge,
                agreed_at: now(),
                renew_by: now() + limits::RENEW_WITHIN,
                last_used_at: now(),
            })
            .await?;
        audit::record(by, Action::ConnectionAdded, Some(id), None).await?;
        Ok(Agreed::Done(tokens::make(id, tokens::Kind::Code).await?))
    })
    .await
}

/// The connection that an access token is for, if it opens this door, still works, and the person is still a user of the site.
/// This is the only way from a token to a [`Caller`].
pub async fn with_token(token: &str, door: Door) -> laravel::Result<Option<Connection>> {
    let Some(connection) = tokens::connection_of(token).await? else {
        return Ok(None);
    };
    if connection.door() != door || !people::is_user(connection.person_id).await? {
        return Ok(None);
    }
    Ok(Some(connection))
}

/// The connection with this ID, for something that it asked for a moment ago, if it still works and the person is still a
/// user of the site.
pub async fn working(id: Uuid) -> laravel::Result<Option<Connection>> {
    match get(id).await? {
        Some(connection) if people::is_user(connection.person_id).await? => Ok(Some(connection)),
        _ => Ok(None),
    }
}

const USE_OF: &str = "connection ";

/// What the note is about that says when this connection was last used.
fn use_of(id: Uuid) -> String {
    format!("{USE_OF}{id}")
}

/// The connections that were used after `then` and whose note about that isn't written yet. Ask it before the database.
fn used_after(then: Timestamp) -> Vec<Uuid> {
    let notes = notes::waiting_from_after(then);
    let ids = notes.iter().filter_map(|about| about.strip_prefix(USE_OF));
    ids.filter_map(|id| id.parse().ok()).collect()
}

/// Note that a tool uses its connection.
pub fn note_use(connection: &Connection) {
    if connection.last_used_at + NOTED_WITHIN <= now() {
        let id = connection.id;
        notes::note_time(use_of(id), move |at| async move {
            let used = one(id).filter(col("last_used_at").lt(at));
            used.update(values! { last_used_at: at }).await.map(drop)
        });
    }
}

/// The connection with this ID, if it still works.
pub async fn get(id: Uuid) -> laravel::Result<Option<Connection>> {
    live().filter(col("id").eq(id)).first().await
}

/// Every connection that works, of one person or of everyone, the newest first.
pub async fn list(person: Option<Uuid>) -> laravel::Result<Vec<Connection>> {
    let all = match person {
        Some(person) => live().filter(col("person_id").eq(person)),
        None => live(),
    };
    all.order_by(col("agreed_at").desc())
        .order_by(col("id").desc())
        .limit(500)
        .get()
        .await
}

/// Let a tool do something else than before. Only the person it acts for can. Says whether there is such a
/// connection.
pub async fn change(by: By, id: Uuid, may: Permissions) -> laravel::Result<bool> {
    db::transaction_with_attempts(TRIES, async |_| {
        let changed = theirs(by, id)
            .update(values! {
                may_read: may.read,
                may_write: may.write,
                may_trash: may.trash,
                may_create_types: may.types,
                may_upload: may.upload,
                may_change_templates: may.templates,
                may_write_css: may.css,
                may_use_plugins: may.plugins,
                may_publish: may.publish,
            })
            .await?;
        if changed == 0 {
            return Ok(false);
        }
        audit::record(by, Action::ConnectionChanged, Some(id), None).await?;
        Ok(true)
    })
    .await
}

/// Let a tool go on for another 30 days. Only the person it acts for can.
pub async fn renew(by: By, id: Uuid) -> laravel::Result<bool> {
    db::transaction_with_attempts(TRIES, async |_| {
        let renewed = theirs(by, id)
            .update(values! { renew_by: now() + limits::RENEW_WITHIN, last_used_at: now() })
            .await?;
        if renewed == 0 {
            return Ok(false);
        }
        audit::record(by, Action::ConnectionRenewed, Some(id), None).await?;
        Ok(true)
    })
    .await
}

/// End a connection. The next call of the tool is refused. People can end their own, and whoever may change the
/// site's settings can end everyone's. Anyone else gets [`Error::NotAllowed`].
pub async fn end(by: By, id: Uuid) -> laravel::Result<bool> {
    db::transaction_with_attempts(TRIES, async |_| {
        let person: Option<Uuid> = one(id).lock_for_update().value("person_id").await?;
        if person.is_some_and(|person| person != by.person) {
            let access = Standing::of(&LaravelStore::new(), changes::id(by.person)).await?;
            if !access.has(MANAGE_OPTIONS) {
                return Err(Error::NotAllowed("it's someone else's connection".into()).into());
            }
        }
        if !delete(id).await? {
            return Ok(false);
        }
        audit::record(by, Action::ConnectionEnded, Some(id), None).await?;
        Ok(true)
    })
    .await
}

/// End every connection of someone who is being removed, in the same transaction.
pub async fn end_all_of(person: Uuid) -> laravel::Result<()> {
    let ids: Vec<Uuid> = connections().filter(col("person_id").eq(person)).pluck("id").await?;
    for id in ids {
        delete(id).await?;
    }
    Ok(())
}

/// Delete a connection with everything that was given out over it, inside a transaction.
async fn delete(id: Uuid) -> laravel::Result<bool> {
    // The row first, so that whoever holds it is done, and nobody makes another token after this.
    let there = one(id).delete().await? == 1;
    tokens::delete_of(id).await?;
    people::links::forget_of_connection(id).await?;
    Ok(there)
}

/// Delete what is over. It's refused from that moment, so this only saves space.
pub async fn clean_up() -> laravel::Result<()> {
    let over = || {
        let unused = now() - limits::UNUSED_FOR;
        connections().use_write_connection().filter(
            col("renew_by").le(now())
                | (col("last_used_at").le(unused) & col("id").is_not_in(used_after(unused)))
                | (col("connected_at").is_null() & col("agreed_at").le(now() - limits::CODE_FOR)),
        )
    };
    let ids: Vec<Uuid> = over().pluck("id").await?;
    for id in ids {
        db::transaction_with_attempts(TRIES, async |_| {
            // Unless someone has renewed it since.
            let still: Option<Uuid> = over().filter(col("id").eq(id)).lock_for_update().value("id").await?;
            if still.is_some() {
                delete(id).await?;
            }
            Ok(())
        })
        .await?;
    }
    tokens::clean_up().await?;
    clients::clean_up().await
}

fn connections() -> Builder {
    db::table("connections")
}

fn one(id: Uuid) -> Builder {
    connections().filter(col("id").eq(id))
}

fn live() -> Builder {
    let unused = now() - limits::UNUSED_FOR;
    connections().use_write_connection().filter(
        col("connected_at").is_not_null()
            & col("renew_by").gt(now())
            & (col("last_used_at").gt(unused) | col("id").is_in(used_after(unused))),
    )
}

fn theirs(by: By, id: Uuid) -> Builder {
    live().filter(col("id").eq(id) & col("person_id").eq(by.person))
}

/// What is stored instead of a token or a long name.
fn hash(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes()))
}
