//! Apple's public keys, and whether it signed something.
//!
//! Its documentation says that there are several, that they change, and that the right one has the `kid` of the
//! signature. Each copy of the app keeps them for an hour. A `kid` that isn't among them can be new, so they are fetched
//! again, but never more than once a minute: anyone can send a `kid` that they made up.

use std::time::Duration;

use aws_lc_rs::signature::{
    ECDSA_P256_SHA256_FIXED, RSA_PKCS1_2048_8192_SHA256, RsaPublicKeyComponents, UnparsedPublicKey,
};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::time::Timestamp;
use laravel::{resolve, task};
use serde::Deserialize;
use serde_json::Value;
use tokio::sync::Mutex;

use super::Addresses;
use super::client::{HTTP, claims_of};
use crate::session::now;

const KEPT_FOR: Duration = Duration::from_hours(1);
const AT_MOST_EVERY: Duration = Duration::from_mins(1);
const PATIENCE: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Key {
    kid: String,
    kty: String,
    alg: Option<String>,
    n: String,
    e: String,
    crv: String,
    x: String,
    y: String,
}

#[derive(Debug, Default)]
struct Known {
    keys: Vec<Key>,
    /// When Apple last gave them.
    since: Option<Timestamp>,
    /// When we last asked.
    asked_at: Option<Timestamp>,
}

/// One for each copy of the app.
#[derive(Debug, Default)]
pub struct Keys(Mutex<Known>);

/// Whether Apple signed something.
#[derive(Debug, PartialEq)]
pub(super) enum Signed {
    /// It did, and this is what it says.
    Yes(Value),
    No,
    /// Its keys can't be had right now.
    CannotTell,
}

/// Look at a signed text of three parts.
pub(super) async fn signed_by_apple(token: &str) -> laravel::Result<Signed> {
    #[derive(Deserialize)]
    struct Header {
        alg: String,
        kid: String,
    }
    let header = token
        .split('.')
        .next()
        .and_then(|part| URL_SAFE_NO_PAD.decode(part).ok())
        .and_then(|json| serde_json::from_slice::<Header>(&json).ok());
    let (Some(header), Some(claims)) = (header, claims_of(token)) else {
        return Ok(Signed::No);
    };
    // Before anything is fetched. `none`, and a signature with a shared key, aren't among them.
    if !["RS256", "ES256"].contains(&&*header.alg) {
        return Ok(Signed::No);
    }
    let Some(key) = find(&header.kid).await? else {
        return Ok(Signed::CannotTell);
    };
    let Some(key) = key else { return Ok(Signed::No) };
    Ok(if key.signed(&header.alg, token) {
        Signed::Yes(claims)
    } else {
        Signed::No
    })
}

/// The key with this name. The outer `None` means that we couldn't ask.
async fn find(kid: &str) -> laravel::Result<Option<Option<Key>>> {
    let keys = resolve::<Keys>().await?;
    // Whoever comes while they are fetched waits for them, and doesn't ask again.
    let mut known = keys.0.lock().await;
    let is_young = known.since.is_some_and(|since| now() < since + KEPT_FOR);
    let with_name = |known: &Known| known.keys.iter().find(|key| key.kid == kid).cloned();
    if is_young && let Some(key) = with_name(&known) {
        return Ok(Some(Some(key)));
    }
    if known.asked_at.is_some_and(|at| now() < at + AT_MOST_EVERY) {
        return Ok(is_young.then_some(None));
    }
    known.asked_at = Some(now());
    let Some(fresh) = fetch().await? else {
        return Ok(None);
    };
    known.keys = fresh;
    known.since = Some(now());
    Ok(Some(with_name(&known)))
}

async fn fetch() -> laravel::Result<Option<Vec<Key>>> {
    #[derive(Deserialize)]
    struct Set {
        keys: Vec<Value>,
    }
    let address = resolve::<Addresses>().await?.keys.clone();
    let answer = task::timeout(PATIENCE, HTTP.get(address).accept_json().send()).await;
    let set = match answer {
        Ok(Ok(answer)) if answer.successful() => answer.json::<Set>().ok(),
        _ => None,
    };
    let Some(set) = set else {
        tracing::warn!("Apple's public keys can't be fetched");
        return Ok(None);
    };
    // One of a new kind doesn't spoil the others.
    let keys = set.keys.into_iter().filter_map(|key| serde_json::from_value(key).ok());
    Ok(Some(keys.collect()))
}

impl Key {
    /// The kind of key decides how it signs. So nobody can choose a weaker way in the header.
    fn signed(&self, alg: &str, token: &str) -> bool {
        self.try_signed(alg, token).is_some()
    }

    fn try_signed(&self, alg: &str, token: &str) -> Option<()> {
        if self.alg.as_ref().is_some_and(|own| own != alg) {
            return None;
        }
        let (text, signature) = token.rsplit_once('.')?;
        let signature = URL_SAFE_NO_PAD.decode(signature).ok()?;
        let number = |text: &str| URL_SAFE_NO_PAD.decode(text).ok();
        match (&*self.kty, alg) {
            ("RSA", "RS256") => {
                let (n, e) = (number(&self.n)?, number(&self.e)?);
                let key = RsaPublicKeyComponents {
                    n: without_zeros(&n),
                    e: without_zeros(&e),
                };
                key.verify(&RSA_PKCS1_2048_8192_SHA256, text.as_bytes(), &signature)
                    .ok()
            }
            ("EC", "ES256") if self.crv == "P-256" => {
                let (x, y) = (number(&self.x)?, number(&self.y)?);
                if x.len() != 32 || y.len() != 32 {
                    return None;
                }
                let point = [&[4], &*x, &*y].concat();
                UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, point)
                    .verify(text.as_bytes(), &signature)
                    .ok()
            }
            _ => None,
        }
    }
}

fn without_zeros(number: &[u8]) -> &[u8] {
    let zeros = number.iter().take_while(|byte| **byte == 0).count();
    &number[zeros..]
}
