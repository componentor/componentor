//! Going on from the account page to one's own site, signed in (record 0011, Decision 2).
//!
//! 1. The site makes a secret, keeps it, and sends the browser here with its hash, the challenge.
//! 2. Here we look at who is signed in, and send the browser back to that site with a code.
//! 3. The site asks us, server to server, who came with the code. It must know the secret.
//!
//! So a code is worth nothing to anybody who sees it: it works once, for [`LASTS`], for one site, and only for the
//! server that asked. We keep its hash. Nothing that lasts is ever given out.

use std::time::Duration;

use laravel::db::{self, Builder, col, values};
use laravel::str::{Uuid, random, uuid7};
use serde::{Deserialize, Serialize};

use super::{HostedSite, Phase, from_all};
use crate::audit::{self, Action, By};
use crate::people::{self, Person};
use crate::session::{self, now};
use crate::{bans, site_names};

pub const LASTS: Duration = Duration::from_secs(60);

/// Of 62 letters and digits. More than 256 random bits.
const CODE_LENGTH: usize = 43;

/// What a site sends to hear who came with a code.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exchange {
    site: Uuid,
    code: String,
    secret: String,
}

/// Who came, and what the site is set up with if this is the first time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Visitor {
    /// The ID of the person, which never changes.
    person: Uuid,
    name: String,
    email: String,
    title: String,
    language: String,
    /// When they proved who they are, in seconds, if that was a short time ago.
    proved_at: Option<i64>,
}

/// The site, if this person can sign in to it from here: they made it, it isn't stopped or deleted, and they can still
/// change its name. To everyone else it's like one that doesn't exist.
pub async fn site_for(person: Uuid, site: Uuid) -> laravel::Result<Option<HostedSite>> {
    let site: Option<HostedSite> = from_all()
        .filter(col("id").eq(site) & col("made_by").eq(person))
        .first()
        .await?;
    let Some(site) = site.filter(|site| matches!(site.phase(), Phase::Runs | Phase::Starting | Phase::Failed)) else {
        return Ok(None);
    };
    let name = site_names::find(person, site.site_name_id).await?;
    let is_theirs = name.is_some_and(|name| name.may_change() && name.released_at.is_none());
    Ok((is_theirs && !bans::is_blocked(person).await?).then_some(site))
}

/// Whether this can be a challenge: a SHA-256 hash, as our own sites write it.
#[must_use]
pub fn is_challenge(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// A code for somebody whom [`site_for`] has let through.
pub async fn new_code(by: By, site: &HostedSite, challenge: &str, proved_at: Option<i64>) -> laravel::Result<String> {
    let code = random(CODE_LENGTH);
    codes()
        .insert(values! {
            id: uuid7(), code_hash: session::hash(&code), site_id: site.id, person_id: by.person, challenge: challenge,
            proved_at: proved_at, expires_at: now() + LASTS,
        })
        .await?;
    audit::record(by, Action::SiteOpened, Some(site.id), None).await?;
    Ok(code)
}

/// What came of a code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exchanged {
    For(Visitor),
    /// It was a code, and can't be used any more. A site that sent somebody away uses it up like this too.
    UsedUp,
    /// Nobody has such a code.
    Unknown,
}

/// Who came with a code. Whatever is wrong, the site hears the same: nobody.
pub async fn exchange(asked: &Exchange) -> laravel::Result<Exchanged> {
    #[derive(db::FromRow)]
    struct Row {
        id: Uuid,
        site_id: Uuid,
        person_id: Uuid,
        challenge: String,
        proved_at: Option<i64>,
    }
    let row: Option<Row> = codes()
        .use_write_connection()
        .select(["id", "site_id", "person_id", "challenge", "proved_at"])
        .filter(col("code_hash").eq(session::hash(&asked.code)) & col("expires_at").gt(now()))
        .first()
        .await?;
    let Some(row) = row else {
        return Ok(Exchanged::Unknown);
    };
    // Whoever deletes it has used it, also when the rest is wrong.
    if codes().filter(col("id").eq(row.id)).delete().await? != 1 {
        return Ok(Exchanged::Unknown);
    }
    if row.site_id != asked.site || row.challenge != session::hash(&asked.secret) {
        return Ok(Exchanged::UsedUp);
    }
    // A lot can happen in a minute.
    let (Some(site), Some(person)) = (
        site_for(row.person_id, row.site_id).await?,
        people::find(row.person_id).await?,
    ) else {
        return Ok(Exchanged::UsedUp);
    };
    let Person { id, name, email, .. } = person;
    Ok(Exchanged::For(Visitor {
        person: id,
        name,
        email,
        title: site.title,
        language: site.language,
        proved_at: row.proved_at,
    }))
}

/// Delete the codes whose minute is over. Nobody can use them any more, so this only saves space.
pub async fn clean_up() -> laravel::Result<()> {
    codes().filter(col("expires_at").le(now())).delete().await?;
    Ok(())
}

pub(super) fn of_sites(sites: &[Uuid]) -> Builder {
    codes().filter(col("site_id").is_in(sites.to_vec()))
}

pub(super) fn of_person(person: Uuid) -> Builder {
    codes().filter(col("person_id").eq(person))
}

fn codes() -> Builder {
    db::table("site_sign_ins")
}
