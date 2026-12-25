//! The logins of a blocked person who deleted the account. For 12 months they open no new one (record 0003,
//! Decision 52).
//!
//! We keep only a keyed hash of each, which doesn't show whose it was. Whoever has the key can still test a login
//! that they know, so it's personal data (the privacy policy says that we keep it). A new `APP_KEY` needs the old one in
//! `APP_PREVIOUS_KEYS` for as long, or these are forgotten.

use componentor_accounts::{keyed_hash, keyed_hashes};
use laravel::db::{self, Builder, col, values};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use super::KEPT_FOR;
use crate::session::now;
use crate::sign_in::Identity;

const WHAT: &str = "blocked login";

/// A provider's key has no line break, so no two logins give the same text.
fn text(provider: &str, user_id: &str) -> String {
    format!("{provider}\n{user_id}")
}

/// Block every login that this person has now.
pub(super) async fn remember(person: Uuid) -> laravel::Result<()> {
    #[derive(db::FromRow)]
    struct Login {
        provider: String,
        provider_user_id: String,
    }
    let logins: Vec<Login> = db::table("identities")
        .use_write_connection()
        .select(["provider", "provider_user_id"])
        .filter(col("person_id").eq(person))
        .get()
        .await?;
    for login in logins {
        let hash = keyed_hash(WHAT, &text(&login.provider, &login.provider_user_id))?;
        // One from before may wait for the clean-up.
        table().filter(col("login_hash").eq(&hash)).delete().await?;
        table()
            .insert(values! { login_hash: hash, expires_at: now() + KEPT_FOR })
            .await?;
    }
    Ok(())
}

/// Until when this login is blocked, if it is.
pub async fn until(identity: &Identity) -> laravel::Result<Option<Timestamp>> {
    this(identity)?
        .use_write_connection()
        .order_by(col("expires_at").desc())
        .value("expires_at")
        .await
}

/// The same behind a lock, for a transaction that has just taken the login. The unique index on logins made it
/// wait for whoever had it, so a deletion at the same moment is seen here.
pub(crate) async fn blocks(identity: &Identity) -> laravel::Result<bool> {
    let until: Option<Timestamp> = this(identity)?.lock_for_update().value("expires_at").await?;
    Ok(until.is_some())
}

fn this(identity: &Identity) -> laravel::Result<Builder> {
    let hashes = keyed_hashes(WHAT, &text(&identity.provider, &identity.user_id))?;
    Ok(table().filter(col("login_hash").is_in(hashes) & col("expires_at").gt(now())))
}

pub(super) async fn clean_up() -> laravel::Result<()> {
    table().filter(col("expires_at").le(now())).delete().await?;
    Ok(())
}

fn table() -> Builder {
    db::table("blocked_logins")
}
