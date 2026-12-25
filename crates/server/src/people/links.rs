//! Links that open something: setting up the site, signing in without a passkey, invitations (record 0001,
//! Decision 77; record 0003, Decision 14), a draft that an AI tool shows (record 0006, Decision 15), and the address that
//! an AI tool sends one picture to (record 0009, Decision 22).
//!
//! A link holds 256 random bits, and the database only their SHA-256 hash. They come after the `#`, which
//! browsers keep to themselves. So no log has them, here or in a proxy, and neither has the next site someone
//! goes to. The page there sends them on.
//!
//! Opening a link uses nothing up, because chat programs and mail scanners open links too. What it opens does,
//! in the same transaction. Only a preview can be opened again, until its time is up.
//!
//! An address for a picture is for a program and not for a browser, so its code is in the path. A log can have it, but
//! by then it's used up.

use std::time::Duration;

use componentor_accounts::session::{hex, now};
use laravel::config::config;
use laravel::db::{self, Builder, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;
use sha2::{Digest, Sha256};

use componentor_core::ports::Rng as _;

use crate::changes::SystemRandom;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Set up the site.
    Setup,
    /// Sign in as someone. Only whoever runs commands on the server can make one.
    SignIn,
    /// Become a user of the site.
    Invitation,
    /// See how a draft looks, as much as the AI connection that made it may.
    Preview,
    /// Send one picture, as the AI connection that asked for it. No page opens it.
    Upload,
}

/// The random bytes in a code, which is written with two letters or digits for each.
const RANDOM: usize = 32;
const CODE_LENGTH: usize = 2 * RANDOM;

/// The page that every link leads to that a person opens.
pub const PAGE: &str = "/dashboard/link";

impl Purpose {
    /// Those that lead to [`PAGE`].
    const OPENED: [Self; 4] = [Self::Setup, Self::SignIn, Self::Invitation, Self::Preview];

    const fn key(self) -> &'static str {
        match self {
            Self::Setup => "setup",
            Self::SignIn => "sign_in",
            Self::Invitation => "invitation",
            Self::Preview => "preview",
            Self::Upload => "upload",
        }
    }

    /// How long a link works.
    #[must_use]
    pub const fn lasts(self) -> Duration {
        match self {
            Self::Setup => Duration::from_hours(24),
            Self::SignIn | Self::Preview => Duration::from_mins(15),
            Self::Invitation => Duration::from_hours(7 * 24),
            Self::Upload => Duration::from_mins(10),
        }
    }
}

/// A link that still works.
#[derive(Debug, Clone, db::FromRow)]
pub struct Link {
    pub id: Uuid,
    /// Whom a sign-in link is for, or who sent an invitation.
    pub person_id: Option<Uuid>,
    /// Whom an invitation is for.
    pub email: Option<String>,
    /// The role an invitation gives.
    pub role: Option<String>,
    /// The entry that a preview shows, and the AI connection that made it.
    pub entry_id: Option<Uuid>,
    pub connection_id: Option<Uuid>,
    pub created_at: Timestamp,
    pub expires_at: Timestamp,
}

/// What a new link is about.
#[derive(Debug, Clone, Copy, Default)]
pub struct About<'a> {
    pub person: Option<Uuid>,
    pub email: Option<&'a str>,
    pub role: Option<&'a str>,
    pub entry: Option<Uuid>,
    pub connection: Option<Uuid>,
}

/// Make a link. Its address is known only now: nobody can read it from the database.
pub async fn make(purpose: Purpose, about: About<'_>) -> laravel::Result<(Uuid, String)> {
    let (id, code) = make_code(purpose, about).await?;
    let site = config().app.url.trim_end_matches('/').to_owned();
    Ok((id, format!("{site}{PAGE}#{code}")))
}

/// Make a link, and give its code for an address of its own.
pub async fn make_code(purpose: Purpose, about: About<'_>) -> laravel::Result<(Uuid, String)> {
    let mut random = [0; RANDOM];
    SystemRandom.fill_bytes(&mut random)?;
    let code = hex(&random);
    let id = uuid7();
    db::table("links")
        .insert(values! {
            id: id,
            purpose: purpose.key(),
            code_hash: hash(&code),
            person_id: about.person,
            email: about.email.map(str::to_owned),
            role: about.role.map(str::to_owned),
            entry_id: about.entry,
            connection_id: about.connection,
            created_at: now(),
            expires_at: now() + purpose.lasts(),
        })
        .await?;
    Ok((id, code))
}

/// The link with this code and what it's for, if it still works and a person can open it.
pub async fn find(code: &str) -> laravel::Result<Option<(Purpose, Link)>> {
    // Anybody can ask, as often as they like. What can't be a code costs the database nothing.
    if code.len() != CODE_LENGTH || !code.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Ok(None);
    }
    for purpose in Purpose::OPENED {
        if let Some(link) = with_code(purpose, code).await? {
            return Ok(Some((purpose, link)));
        }
    }
    Ok(None)
}

/// The link with this code, if it's for this and still works.
pub async fn with_code(purpose: Purpose, code: &str) -> laravel::Result<Option<Link>> {
    live(purpose).filter(col("code_hash").eq(hash(code))).first().await
}

/// How many links of one kind an AI connection has made that still work.
pub async fn count_of(purpose: Purpose, connection: Uuid) -> laravel::Result<u64> {
    live(purpose).filter(col("connection_id").eq(connection)).count().await
}

/// The link with this ID, if it still works.
pub async fn get(purpose: Purpose, id: Uuid) -> laravel::Result<Option<Link>> {
    live(purpose).filter(col("id").eq(id)).first().await
}

/// Use up a link. Of two people at the same moment, the database lets one through. Run it first in the
/// transaction of what the link opens, so that the link still works if that fails.
pub async fn use_up(purpose: Purpose, id: Uuid) -> laravel::Result<bool> {
    let used = live(purpose).filter(col("id").eq(id)).delete().await?;
    Ok(used == 1)
}

/// Every link of one kind that still works, the newest first.
pub async fn list(purpose: Purpose) -> laravel::Result<Vec<Link>> {
    live(purpose)
        .order_by(col("created_at").desc())
        .order_by(col("id").desc())
        .get()
        .await
}

/// Take away every link of one kind.
pub async fn forget_all(purpose: Purpose) -> laravel::Result<()> {
    of(purpose).delete().await?;
    Ok(())
}

/// Take away every invitation for this address, also one that has expired.
pub async fn forget_invitation_for(email: &str) -> laravel::Result<()> {
    of(Purpose::Invitation).filter(col("email").eq(email)).delete().await?;
    Ok(())
}

/// Take away every link that a person sent, or that signs them in.
pub async fn forget_of(person: Uuid) -> laravel::Result<()> {
    db::table("links").filter(col("person_id").eq(person)).delete().await?;
    Ok(())
}

/// Take away every link that an AI connection made, because it ends.
pub async fn forget_of_connection(connection: Uuid) -> laravel::Result<()> {
    db::table("links")
        .filter(col("connection_id").eq(connection))
        .delete()
        .await?;
    Ok(())
}

/// Delete what has expired. It's refused from that moment, so this only saves space.
pub async fn clean_up() -> laravel::Result<()> {
    db::table("links").filter(col("expires_at").le(now())).delete().await?;
    Ok(())
}

fn of(purpose: Purpose) -> Builder {
    db::table("links").filter(col("purpose").eq(purpose.key()))
}

fn live(purpose: Purpose) -> Builder {
    of(purpose).use_write_connection().filter(col("expires_at").gt(now()))
}

fn hash(code: &str) -> String {
    hex(&Sha256::digest(code.as_bytes()))
}
