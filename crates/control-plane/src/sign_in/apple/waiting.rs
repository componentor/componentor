//! What Apple sent, until the browser is back at a page of ours (Decision 39).
//!
//! A row is made when somebody leaves for Apple. It holds the hash of a random `state` that only that browser's session
//! and Apple know. Apple's answer is written into it once, encrypted, and read once. The address that writes it can do
//! nothing else, so a forged answer needs a `state` that nobody can guess.

use laravel::crypt;
use laravel::db::{self, Builder, col, values};
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use componentor_accounts::IN_TIME;

use crate::session::{hash, now};

/// How long the form can be that Apple sends, in bytes. It has a code, a `state`, a name and an address.
pub const LONGEST_REPLY: usize = 16 * 1024;

/// Those fields of the form that count. Apple's ID token can be among the others, and isn't looked at.
#[derive(Default, Serialize, Deserialize)]
pub(super) struct Reply {
    pub code: Option<String>,
    /// JSON with the name, the first time that somebody signs in.
    pub user: Option<String>,
    pub error: Option<String>,
}

/// Somebody leaves for Apple with this `state`.
pub(super) async fn expect(state: &str) -> laravel::Result<()> {
    table()
        .insert(values! { state_hash: hash(state), expires_at: now() + IN_TIME })
        .await?;
    Ok(())
}

/// Keep the form that Apple sent through the browser. If it isn't one that we wait for, nothing happens.
pub async fn keep(form: &[u8]) -> laravel::Result<()> {
    let mut state = String::new();
    let mut reply = Reply::default();
    for (name, value) in url::form_urlencoded::parse(form) {
        match &*name {
            "state" => state = value.into_owned(),
            "code" => reply.code = Some(value.into_owned()),
            "user" => reply.user = Some(value.into_owned()),
            "error" => reply.error = Some(value.into_owned()),
            _ => {}
        }
    }
    // The first answer counts. Nobody can put another in its place.
    expected(&state)
        .filter(col("reply").is_null())
        .update(values! { reply: crypt::encrypt(&reply)? })
        .await?;
    Ok(())
}

/// The answer to this `state`, once. Of two requests at the same moment, only the one that deletes the row gets it.
pub(super) async fn take(state: &str) -> laravel::Result<Option<Reply>> {
    let sealed: Option<Option<String>> = expected(state).use_write_connection().value("reply").await?;
    let is_mine = expected(state).delete().await? == 1;
    match sealed.flatten() {
        Some(sealed) if is_mine => Ok(Some(crypt::decrypt(&sealed)?)),
        _ => Ok(None),
    }
}

/// Safe to run from several copies of the app at once.
pub async fn clean_up() -> laravel::Result<()> {
    table().filter(col("expires_at").le(now())).delete().await?;
    Ok(())
}

fn expected(state: &str) -> Builder {
    let now: Timestamp = now();
    table().filter(col("state_hash").eq(hash(state)) & col("expires_at").gt(now))
}

fn table() -> Builder {
    db::table("pending_sign_ins")
}
