//! What proves that a request comes from a connected tool.
//!
//! All three kinds are 256 random bits, and only their SHA-256 hashes are stored:
//!
//! - **A code** goes through the person's browser to the tool. It works once, for 5 minutes, and only together
//!   with the secret that the tool kept for itself (PKCE).
//! - **An access token** comes with every call, and lasts 15 minutes.
//! - **A refresh token** gets the next two, and works once. If it comes a second time, two have it, and nobody can
//!   tell which one is the thief. So the whole connection ends.
//!
//! Everything about one connection happens one at a time, because its row is locked first.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use componentor_accounts::audit::{self, Action};
use componentor_accounts::notes;
use componentor_accounts::people::TRIES;
use componentor_accounts::session::{hex, now};
use componentor_core::ports::Rng as _;
use laravel::db::{self, Builder, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;
use sha2::{Digest, Sha256};

use super::{Connection, connections, delete, hash, limits, use_of};
use crate::changes::SystemRandom;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Code,
    Access,
    Refresh,
}

impl Kind {
    const fn key(self) -> &'static str {
        match self {
            Self::Code => "code",
            Self::Access => "access",
            Self::Refresh => "refresh",
        }
    }

    /// In front of each token, so that programs that look for leaked secrets know it.
    const fn start(self) -> &'static str {
        match self {
            Self::Code => "componentor_code_",
            Self::Access => "componentor_access_",
            Self::Refresh => "componentor_refresh_",
        }
    }
}

/// The tokens for a tool. They are shown to nobody else.
#[derive(Clone)]
pub struct Tokens {
    pub access: String,
    pub refresh: String,
}

impl std::fmt::Debug for Tokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Tokens")
    }
}

/// The code or token isn't good for this. Which of the reasons it is stays between us and the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotGood;

#[derive(Debug, db::FromRow)]
struct Row {
    id: Uuid,
    connection_id: Uuid,
    expires_at: Timestamp,
    used_at: Option<Timestamp>,
}

/// Make a token for a connection, inside the transaction that locks it.
pub(super) async fn make(connection: Uuid, kind: Kind) -> laravel::Result<String> {
    let mut random = [0; 32];
    SystemRandom.fill_bytes(&mut random)?;
    let token = format!("{}{}", kind.start(), hex(&random));
    let lasts = match kind {
        Kind::Code => limits::CODE_FOR,
        Kind::Access => limits::ACCESS_FOR,
        // The connection itself ends sooner when nobody uses it.
        Kind::Refresh => limits::RENEW_WITHIN,
    };
    tokens()
        .insert(values! {
            id: uuid7(),
            connection_id: connection,
            kind: kind.key(),
            token_hash: hash(&token),
            created_at: now(),
            expires_at: now() + lasts,
        })
        .await?;
    Ok(token)
}

async fn row(token: &str, kind: Kind) -> laravel::Result<Option<Row>> {
    // Nothing else can be one, so the database isn't asked.
    if token.len() != kind.start().len() + 64 || !token.starts_with(kind.start()) {
        return Ok(None);
    }
    tokens()
        .use_write_connection()
        .filter(col("token_hash").eq(hash(token)) & col("kind").eq(kind.key()))
        .first()
        .await
}

/// Both rows, with the connection locked. What was read about the token before that may be old.
async fn locked(token: &str, kind: Kind) -> laravel::Result<Option<(Row, Connection)>> {
    let Some(before) = row(token, kind).await? else {
        return Ok(None);
    };
    let used = notes::waits_since(&use_of(before.connection_id));
    let one = connections().filter(col("id").eq(before.connection_id));
    let connection: Option<Connection> = one.lock_for_update().first().await?;
    let row: Option<Row> = tokens()
        .filter(col("id").eq(before.id))
        .lock_for_update()
        .first()
        .await?;
    Ok(row.zip(connection.map(|connection| connection.used_at(used))))
}

async fn use_up(row: &Row) -> laravel::Result<()> {
    tokens()
        .filter(col("id").eq(row.id))
        .update(values! { used_at: now() })
        .await?;
    Ok(())
}

/// Someone has a copy of a code or token. The connection ends with everything that was given out over it.
async fn end_after_reuse(connection: &Connection, kind: Kind) -> laravel::Result<()> {
    delete(connection.id).await?;
    tracing::warn!(
        connection = %connection.id,
        tool = connection.tool,
        kind = kind.key(),
        "a connection ended, because something that works once came twice, or from another program"
    );
    audit::record_by_app(connection.person_id, Action::ConnectionStolen).await
}

/// What a tool sends along with a code.
#[derive(Debug, Clone, Copy)]
pub struct Exchange<'a> {
    pub client_id: &'a str,
    /// It must be the same as before, if the tool sends it. OAuth 2.1 no longer asks for it.
    pub redirect_uri: Option<&'a str>,
    pub verifier: &'a str,
}

/// Give tokens for a code. Whatever is wrong with the rest, the code is used up.
pub async fn exchange(code: &str, with: Exchange<'_>) -> laravel::Result<Result<Tokens, NotGood>> {
    db::transaction_with_attempts(TRIES, async |_| {
        let Some((row, connection)) = locked(code, Kind::Code).await? else {
            return Ok(Err(NotGood));
        };
        if row.used_at.is_some() {
            end_after_reuse(&connection, Kind::Code).await?;
            return Ok(Err(NotGood));
        }
        let its_own = connection.client_id == client(with.client_id).await?;
        let same_address = with
            .redirect_uri
            .is_none_or(|address| address == connection.redirect_uri);
        let proof = URL_SAFE_NO_PAD.encode(Sha256::digest(with.verifier.as_bytes()));
        if row.expires_at <= now()
            || !its_own
            || !same_address
            || !is_verifier(with.verifier)
            || proof != connection.code_challenge
        {
            // Nobody is connected yet, so nothing is left.
            delete(connection.id).await?;
            return Ok(Err(NotGood));
        }
        use_up(&row).await?;
        connections()
            .filter(col("id").eq(connection.id))
            .update(values! { connected_at: now(), last_used_at: now() })
            .await?;
        both(connection.id).await.map(Ok)
    })
    .await
}

/// Give new tokens for a refresh token, once.
pub async fn refresh(token: &str, client_id: &str) -> laravel::Result<Result<Tokens, NotGood>> {
    db::transaction_with_attempts(TRIES, async |_| {
        let Some((row, connection)) = locked(token, Kind::Refresh).await? else {
            return Ok(Err(NotGood));
        };
        if row.used_at.is_some() || connection.client_id != client(client_id).await? {
            end_after_reuse(&connection, Kind::Refresh).await?;
            return Ok(Err(NotGood));
        }
        if row.expires_at <= now() || !connection.is_live() {
            return Ok(Err(NotGood));
        }
        use_up(&row).await?;
        both(connection.id).await.map(Ok)
    })
    .await
}

async fn both(connection: Uuid) -> laravel::Result<Tokens> {
    Ok(Tokens {
        access: make(connection, Kind::Access).await?,
        refresh: make(connection, Kind::Refresh).await?,
    })
}

/// The row of a program. Nobody has the ID that stands for an unknown one.
async fn client(client_id: &str) -> laravel::Result<Uuid> {
    let id = db::table("connected_clients")
        .filter(col("client_hash").eq(hash(client_id)))
        .value("id")
        .await?;
    Ok(id.unwrap_or_else(Uuid::nil))
}

/// End the connection that a token belongs to, because its tool says goodbye (RFC 7009).
pub async fn revoke(token: &str) -> laravel::Result<Option<Uuid>> {
    db::transaction_with_attempts(TRIES, async |_| {
        for kind in [Kind::Refresh, Kind::Access] {
            if let Some((_, connection)) = locked(token, kind).await? {
                delete(connection.id).await?;
                audit::record_by_app(connection.person_id, Action::ConnectionEnded).await?;
                return Ok(Some(connection.id));
            }
        }
        Ok(None)
    })
    .await
}

/// The connection that an access token is for, if both still work.
pub(super) async fn connection_of(token: &str) -> laravel::Result<Option<Connection>> {
    let Some(row) = row(token, Kind::Access).await? else {
        return Ok(None);
    };
    if row.expires_at <= now() {
        return Ok(None);
    }
    let used = notes::waits_since(&use_of(row.connection_id));
    let one = connections()
        .use_write_connection()
        .filter(col("id").eq(row.connection_id));
    let connection: Option<Connection> = one.first().await?;
    let connection = connection.map(|connection| connection.used_at(used));
    Ok(connection.filter(Connection::is_live))
}

pub(super) async fn delete_of(connection: Uuid) -> laravel::Result<()> {
    tokens().filter(col("connection_id").eq(connection)).delete().await?;
    Ok(())
}

/// Delete what has expired. Used codes and refresh tokens stay as long as another copy of them could come.
pub(super) async fn clean_up() -> laravel::Result<()> {
    tokens()
        .filter(col("expires_at").le(now()) & col("kind").ne(Kind::Code.key()))
        .delete()
        .await?;
    tokens()
        .filter(col("created_at").le(now() - limits::RENEW_WITHIN))
        .delete()
        .await?;
    Ok(())
}

fn tokens() -> Builder {
    db::table("connection_tokens")
}

/// Whether a tool's secret is one that nobody guesses (RFC 7636, section 4.1).
fn is_verifier(verifier: &str) -> bool {
    (43..=128).contains(&verifier.len())
        && verifier
            .bytes()
            .all(|one| one.is_ascii_alphanumeric() || b"-._~".contains(&one))
}

/// Whether this can be the hash of such a secret.
pub(super) fn is_challenge(challenge: &str) -> bool {
    challenge.len() == 43 && URL_SAFE_NO_PAD.decode(challenge).is_ok_and(|hash| hash.len() == 32)
}

#[cfg(test)]
mod tests {
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use sha2::{Digest, Sha256};

    use super::{is_challenge, is_verifier};

    /// The example in RFC 7636, appendix B.
    #[test]
    fn the_proof_is_the_one_in_the_standard() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let challenge = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
        assert!(is_verifier(verifier) && is_challenge(challenge));
        assert_eq!(URL_SAFE_NO_PAD.encode(Sha256::digest(verifier)), challenge);
    }

    #[test]
    fn a_short_secret_is_none() {
        assert!(!is_verifier(&"a".repeat(42)) && !is_verifier(&"a".repeat(129)) && !is_verifier(&"å".repeat(43)));
        assert!(!is_challenge("") && !is_challenge(&"=".repeat(43)) && !is_challenge(&"a".repeat(44)));
    }
}
