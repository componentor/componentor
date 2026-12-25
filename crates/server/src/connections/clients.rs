//! The programs that ask to be connected. Each has a `client_id`, in one of two ways:
//!
//! - **A document of its own** (Client ID Metadata Document): the `client_id` is an address, and the document
//!   there describes the program. So whoever has that site vouches for it. This is what tools use today.
//! - **Registration** (RFC 7591): any program can call `/oauth/register`, say what it likes about itself, and get
//!   a `client_id`. Nobody vouches for it. The older tools need it.
//!
//! No program has a secret here. A secret in a program that people install isn't one, and PKCE does its work.

use std::net::IpAddr;

use componentor_accounts::rate_limits::{self, TooMany, Who};
use componentor_accounts::session::{hex, now};
use componentor_core::ports::Rng as _;
use laravel::db::{self, Builder, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;
use serde_json::{Value as Json, json};

use super::documents::{self, Documents};
use super::{hash, limits, names, redirects};
use crate::changes::SystemRandom;

/// How many addresses to send people back to one program can have.
const MOST_REDIRECTS: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Document,
    Registered,
}

impl Kind {
    const fn key(self) -> &'static str {
        match self {
            Self::Document => "document",
            Self::Registered => "registered",
        }
    }
}

/// A program that can be connected.
#[derive(Debug, Clone)]
pub struct Client {
    pub id: Uuid,
    pub client_id: String,
    pub kind: Kind,
    /// What it calls itself, cleaned. Can be empty.
    pub name: String,
    pub redirect_uris: Vec<String>,
}

#[derive(Debug, db::FromRow)]
struct Row {
    id: Uuid,
    client_id: String,
    kind: String,
    name: String,
    redirect_uris: String,
    fresh_until: Option<Timestamp>,
}

impl From<Row> for Client {
    fn from(row: Row) -> Self {
        Self {
            id: row.id,
            client_id: row.client_id,
            kind: if row.kind == Kind::Document.key() {
                Kind::Document
            } else {
                Kind::Registered
            },
            name: row.name,
            redirect_uris: serde_json::from_str(&row.redirect_uris).unwrap_or_default(),
        }
    }
}

impl Client {
    /// The site that vouches for what this program says, if one does.
    #[must_use]
    pub fn vouched_by(&self) -> Option<String> {
        (self.kind == Kind::Document).then(|| redirects::host(&self.client_id))
    }

    /// The site that surely has to do with it, when the code goes to `redirect_uri`.
    #[must_use]
    pub fn site(&self, redirect_uri: &str) -> String {
        self.vouched_by().unwrap_or_else(|| redirects::host(redirect_uri))
    }

    /// Whether it has a name that people trust, but comes from somewhere else.
    #[must_use]
    pub fn pretends(&self, redirect_uri: &str) -> bool {
        names::pretends(&self.name, &self.site(redirect_uri))
    }

    /// What the history and the lists call it. A program without a name, or with one that isn't its own, is
    /// called after its site.
    #[must_use]
    pub fn tool(&self, redirect_uri: &str) -> String {
        if self.name.is_empty() || self.pretends(redirect_uri) {
            self.site(redirect_uri).chars().take(64).collect()
        } else {
            self.name.clone()
        }
    }
}

/// Why a program can't be connected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unknown {
    /// Nothing is registered with this `client_id`, or it was forgotten.
    NotRegistered,
    /// Its document couldn't be fetched, or says something else than its address.
    NoDocument,
    /// This person has had too many fetched.
    TooMany(TooMany),
}

/// The program with this `client_id`, for someone who is signed in. If it has a document, that is fetched when
/// the last one is too old.
pub async fn find(
    person: Uuid,
    client_id: &str,
    documents: &dyn Documents,
) -> laravel::Result<Result<Client, Unknown>> {
    let row: Option<Row> = with(client_id).use_write_connection().first().await?;
    let Some(address) = documents::address(client_id) else {
        let registered = row.filter(|row| row.kind == Kind::Registered.key());
        return Ok(registered.map(Client::from).ok_or(Unknown::NotRegistered));
    };
    if let Some(row) = row
        && row.fresh_until.is_some_and(|until| until > now())
    {
        return Ok(Ok(row.into()));
    }
    if let Err(too_many) = rate_limits::attempt(limits::FETCH_DOCUMENT, Who::Person(person)).await? {
        return Ok(Err(Unknown::TooMany(too_many)));
    }
    let Some(fetched) = documents.fetch(&address).await else {
        return Ok(Err(Unknown::NoDocument));
    };
    let Some(about) = serde_json::from_slice(&fetched.body)
        .ok()
        .and_then(|json| read_document(client_id, &json))
    else {
        return Ok(Err(Unknown::NoDocument));
    };
    Ok(Ok(keep(client_id, about, now() + fetched.keep_for).await?))
}

/// What a program says about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
struct About {
    name: String,
    redirect_uris: Vec<String>,
}

/// Read a document from its address. `None` when it's about something else, or a program that can't work here.
fn read_document(client_id: &str, json: &Json) -> Option<About> {
    let secret = ["client_secret", "client_secret_expires_at"]
        .iter()
        .any(|key| json.get(key).is_some());
    if json.get("client_id")?.as_str()? != client_id || secret || !works_without_secret(json) {
        return None;
    }
    let name = json.get("client_name")?.as_str()?;
    read_about(name, json).ok()
}

/// Whether a program can ask for tokens without proving who it is. Some name several ways, and one is enough.
fn works_without_secret(json: &Json) -> bool {
    let several = json
        .get("token_endpoint_auth_methods_supported")
        .and_then(Json::as_array);
    let none = |way: &Json| way == "none";
    json.get("token_endpoint_auth_method").is_none_or(none) || several.is_some_and(|ways| ways.iter().any(none))
}

/// Why a registration is refused (RFC 7591, section 3.2.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wrong {
    Redirects,
    Other(&'static str),
}

fn read_about(name: &str, json: &Json) -> Result<About, Wrong> {
    for (key, needed) in [("grant_types", "authorization_code"), ("response_types", "code")] {
        if let Some(all) = json.get(key)
            && !all.as_array().is_some_and(|all| all.iter().any(|one| one == needed))
        {
            return Err(Wrong::Other("only the authorization code flow works here"));
        }
    }
    let all = json
        .get("redirect_uris")
        .and_then(Json::as_array)
        .ok_or(Wrong::Redirects)?;
    if all.len() > MOST_REDIRECTS {
        return Err(Wrong::Redirects);
    }
    // Some name an address of an app's own too. Nobody is sent there, and the others work.
    let redirect_uris: Vec<String> = all
        .iter()
        .filter_map(Json::as_str)
        .filter(|address| redirects::read(address).is_some())
        .map(str::to_owned)
        .collect();
    if redirect_uris.is_empty() {
        return Err(Wrong::Redirects);
    }
    Ok(About {
        name: names::clean(name),
        redirect_uris,
    })
}

async fn keep(client_id: &str, about: About, until: Timestamp) -> laravel::Result<Client> {
    let redirect_uris = serde_json::to_string(&about.redirect_uris)?;
    let update = async || {
        with(client_id)
            .update(values! { name: &about.name, redirect_uris: &redirect_uris, fresh_until: until })
            .await
    };
    update().await?;
    if with(client_id).use_write_connection().count().await? == 0 {
        let added = add(Kind::Document, client_id, &about, Some(until)).await;
        match added {
            // Someone else connected the same program at this moment.
            Err(error) if db::is_unique_violation(&error) => {
                update().await?;
            }
            added => added?,
        }
    }
    let row: Row = with(client_id).use_write_connection().first_or_fail().await?;
    Ok(row.into())
}

async fn add(kind: Kind, client_id: &str, about: &About, until: Option<Timestamp>) -> laravel::Result<()> {
    clients()
        .insert(values! {
            id: uuid7(),
            client_hash: hash(client_id),
            client_id: client_id,
            kind: kind.key(),
            name: &about.name,
            redirect_uris: serde_json::to_string(&about.redirect_uris)?,
            fresh_until: until,
            created_at: now(),
        })
        .await?;
    Ok(())
}

/// What a request to register is answered with.
#[derive(Debug, Clone, PartialEq)]
pub enum Registered {
    Done(Json),
    /// The code and the explanation of the error.
    No(&'static str, &'static str),
    TooMany(TooMany),
}

/// Register a program that has no document. Anyone can, also strangers, so there can't be many that nobody has
/// connected.
pub async fn register(ip: IpAddr, json: &Json) -> laravel::Result<Registered> {
    if let Err(too_many) = rate_limits::attempt(limits::REGISTER, ip).await? {
        return Ok(Registered::TooMany(too_many));
    }
    let name = json.get("client_name").and_then(Json::as_str).unwrap_or_default();
    let about = match read_about(name, json) {
        Ok(about) => about,
        Err(Wrong::Redirects) => {
            let says = "`redirect_uris` must be a list of at most 20 addresses, with one that starts with https:// or \
                        leads to this computer (http://localhost or http://127.0.0.1)";
            return Ok(Registered::No("invalid_redirect_uri", says));
        }
        Err(Wrong::Other(says)) => return Ok(Registered::No("invalid_client_metadata", says)),
    };
    make_room().await?;
    let mut random = [0; 16];
    SystemRandom.fill_bytes(&mut random)?;
    let client_id = format!("componentor_client_{}", hex(&random));
    add(Kind::Registered, &client_id, &about, None).await?;
    Ok(Registered::Done(json!({
        "client_id": client_id,
        "client_id_issued_at": now().as_second(),
        "client_name": about.name,
        "redirect_uris": about.redirect_uris,
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        // Also when it asked for another way. It must use what the answer says.
        "token_endpoint_auth_method": "none",
    })))
}

/// Forget the oldest registrations when too many wait for someone to connect them. A real one waits a minute or
/// so. If new ones were refused instead, a stranger could keep everyone out for a day.
async fn make_room() -> laravel::Result<()> {
    let waiting = || unused().filter(col("kind").eq(Kind::Registered.key()));
    let many = waiting().count().await?;
    let Some(over) = (many + 1)
        .checked_sub(limits::MOST_UNUSED_CLIENTS)
        .filter(|over| *over > 0)
    else {
        return Ok(());
    };
    let oldest: Vec<Uuid> = waiting()
        .order_by(col("created_at"))
        .order_by(col("id"))
        .limit(over)
        .pluck("id")
        .await?;
    waiting().filter(col("id").is_in(oldest)).delete().await?;
    Ok(())
}

/// Note that someone connects with this program, inside their transaction. Says whether it still exists: the
/// row stays locked, so it can't be forgotten at the same moment.
pub(super) async fn note_use(id: Uuid) -> laravel::Result<bool> {
    let one = || clients().filter(col("id").eq(id));
    let there: Option<Uuid> = one().lock_for_update().value("id").await?;
    if there.is_some() {
        one().update(values! { last_used_at: now() }).await?;
    }
    Ok(there.is_some())
}

/// Forget the programs that nobody has connected.
pub(super) async fn clean_up() -> laravel::Result<()> {
    let connected = || db::table("connections").select(["client_id"]);
    unused()
        .filter(col("created_at").le(now() - limits::FORGET_UNUSED_CLIENT_AFTER))
        .delete()
        .await?;
    clients()
        .filter(col("last_used_at").le(now() - limits::FORGET_CLIENT_AFTER))
        .filter(col("id").is_not_in(connected()))
        .delete()
        .await?;
    Ok(())
}

/// Nobody has ever agreed to connect these.
fn unused() -> Builder {
    clients().use_write_connection().filter(col("last_used_at").is_null())
}

fn with(client_id: &str) -> Builder {
    clients().filter(col("client_hash").eq(hash(client_id)))
}

fn clients() -> Builder {
    db::table("connected_clients")
}

#[cfg(test)]
mod tests {
    use serde_json::{Value as Json, json};

    use super::{Client, Kind, read_document};

    const ID: &str = "https://claude.ai/oauth/client";

    fn with(more: &Json) -> Json {
        let mut json = json!({
            "client_id": ID, "client_name": "Claude", "redirect_uris": ["https://claude.ai/callback"],
        });
        for (key, value) in more.as_object().unwrap() {
            json[key] = value.clone();
        }
        json
    }

    #[test]
    fn a_document_is_about_its_own_address() {
        assert!(read_document(ID, &with(&json!({}))).is_some());
        for wrong in [
            json!({ "client_id": "https://claude.ai/oauth/other" }),
            json!({ "client_id": null }),
            json!({ "client_name": null }),
            json!({ "redirect_uris": [] }),
            json!({ "redirect_uris": "https://claude.ai/callback" }),
            json!({ "redirect_uris": ["javascript:alert(1)", "http://example.com/"] }),
            json!({ "client_secret": "x" }),
            json!({ "token_endpoint_auth_method": "private_key_jwt" }),
            json!({ "grant_types": ["client_credentials"] }),
            json!({ "response_types": ["token"] }),
        ] {
            assert!(read_document(ID, &with(&wrong)).is_none(), "{wrong}");
        }
        assert!(read_document(ID, &json!([])).is_none());
    }

    /// As in ChatGPT's own document.
    #[test]
    fn a_program_that_can_do_without_a_secret_does() {
        let several = json!({
            "token_endpoint_auth_method": "private_key_jwt",
            "token_endpoint_auth_methods_supported": ["none", "private_key_jwt"],
        });
        assert!(read_document(ID, &with(&several)).is_some());
    }

    #[test]
    fn addresses_that_nobody_is_sent_to_are_left_out() {
        let mixed = json!({ "redirect_uris": ["cursor://back", "http://localhost/back", "http://example.com/"] });
        assert_eq!(
            read_document(ID, &with(&mixed)).unwrap().redirect_uris,
            ["http://localhost/back"]
        );
    }

    #[test]
    fn a_false_name_is_never_what_the_history_says() {
        let client = |kind, client_id: &str, name: &str| Client {
            id: laravel::str::uuid7(),
            client_id: client_id.into(),
            kind,
            name: name.into(),
            redirect_uris: Vec::new(),
        };
        let there = "https://evil.example/back";
        assert_eq!(client(Kind::Document, ID, "Claude").tool(there), "Claude");
        assert_eq!(
            client(Kind::Document, "https://evil.example/c", "Claude").tool(there),
            "evil.example"
        );
        assert_eq!(client(Kind::Registered, "x", "Claude").tool(there), "evil.example");
        assert_eq!(
            client(Kind::Registered, "x", "Claude").tool("https://claude.ai/back"),
            "Claude"
        );
        assert_eq!(client(Kind::Registered, "x", "Notes").tool(there), "Notes");
        assert_eq!(client(Kind::Registered, "x", "").tool(there), "evil.example");
    }
}
