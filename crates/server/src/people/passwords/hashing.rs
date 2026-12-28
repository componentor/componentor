//! What is stored of a password: its Argon2id hash, as a PHC string that names its own costs.

use std::sync::LazyLock;

use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher as _, PasswordVerifier as _};
use argon2::{Algorithm, Argon2, Params, Version};
use componentor_accounts::rate_limits::TooMany;

use super::Typed;
use crate::limits;

/// More than OWASP asks for (19 MiB, twice). Less memory than most servers have to spare, because a few of these can run
/// at once. When these rise, each hash is made again at the next sign-in.
const MEMORY_KIB: u32 = 32 * 1024;
const TIMES: u32 = 2;
const LANES: u32 = 1;

/// The hash of someone's password. It can't be written into a log, or sent anywhere, by accident.
#[derive(Clone)]
pub struct Hash(String);

impl std::fmt::Debug for Hash {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Hash([redacted])")
    }
}

impl Hash {
    pub(super) const fn stored(text: String) -> Self {
        Self(text)
    }

    pub(super) fn as_str(&self) -> &str {
        &self.0
    }

    /// The hash of nobody's password, for people without one and for addresses that nobody has. Comparing with it takes
    /// as long as with a real one, and nothing is ever right.
    pub(super) fn of_nobody() -> Self {
        static NOBODYS: LazyLock<String> = LazyLock::new(|| {
            // Any 16 bytes of salt, and 32 bytes that no password is known to give.
            let (salt, made) = ("A".repeat(22), "A".repeat(43));
            format!("$argon2id$v=19$m={MEMORY_KIB},t={TIMES},p={LANES}${salt}${made}")
        });
        Self(NOBODYS.clone())
    }

    /// Whether it was made with other costs than we use now.
    pub(super) fn is_outdated(&self) -> bool {
        PasswordHash::new(&self.0).is_ok_and(|hash| {
            Params::try_from(&hash)
                .is_ok_and(|params| (params.m_cost(), params.t_cost(), params.p_cost()) != (MEMORY_KIB, TIMES, LANES))
                || hash.algorithm != Algorithm::Argon2id.ident()
        })
    }
}

fn hasher() -> laravel::Result<Argon2<'static>> {
    let params = Params::new(MEMORY_KIB, TIMES, LANES, None)?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

/// Hash a password. Too many at once are refused, and not a try.
pub async fn make(typed: &Typed) -> laravel::Result<Result<Hash, TooMany>> {
    let text = typed.0.clone();
    let made = in_turn(move || -> laravel::Result<Hash> {
        let hash: PasswordHash = hasher()?.hash_password(text.as_bytes())?;
        Ok(Hash(hash.to_string()))
    });
    match made.await? {
        Ok(hash) => Ok(Ok(hash?)),
        Err(too_many) => Ok(Err(too_many)),
    }
}

/// Whether this password gives this hash.
pub(super) async fn matches(typed: &Typed, hash: &Hash) -> laravel::Result<Result<bool, TooMany>> {
    let (text, hash) = (typed.0.clone(), hash.clone());
    let compared = in_turn(move || -> laravel::Result<bool> {
        let hash = PasswordHash::new(&hash.0).map_err(|_| laravel::Error::msg("a stored password can't be read"))?;
        // The costs are those in the hash.
        Ok(hasher()?.verify_password(text.as_bytes(), &hash).is_ok())
    });
    match compared.await? {
        Ok(right) => Ok(Ok(right?)),
        Err(too_many) => Ok(Err(too_many)),
    }
}

/// Run this beside the threads that answer everyone, when it's its turn. The turn lasts until the work is done, also when
/// whoever asked has left.
async fn in_turn<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> laravel::Result<Result<T, TooMany>> {
    let turn = match limits::to_hash().await {
        Ok(turn) => turn,
        Err(too_many) => return Ok(Err(too_many)),
    };
    let done = tokio::task::spawn_blocking(move || {
        let done = work();
        drop(turn);
        done
    });
    Ok(Ok(done.await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(text: &str) -> Typed {
        Typed::new(text)
    }

    #[tokio::test]
    async fn only_the_same_password_matches() {
        let hash = make(&typed("a few quiet words")).await.unwrap().unwrap();
        assert!(hash.as_str().starts_with("$argon2id$v=19$m=32768,t=2,p=1$"));
        assert!(!hash.is_outdated());
        assert_eq!(format!("{hash:?}"), "Hash([redacted])");
        assert!(matches(&typed("a few quiet words"), &hash).await.unwrap().unwrap());
        assert!(!matches(&typed("a few quiet word"), &hash).await.unwrap().unwrap());
        // Two people with the same one can't be told by it.
        let again = make(&typed("a few quiet words")).await.unwrap().unwrap();
        assert_ne!(hash.as_str(), again.as_str());
    }

    #[tokio::test]
    async fn nobodys_hash_costs_as_much_and_is_never_right() {
        let nobodys = Hash::of_nobody();
        assert!(!nobodys.is_outdated());
        assert!(!matches(&typed("a few quiet words"), &nobodys).await.unwrap().unwrap());
        assert!(!matches(&typed(""), &nobodys).await.unwrap().unwrap());
    }

    #[test]
    fn a_hash_with_other_costs_is_outdated() {
        let old = Hash::of_nobody().0.replace("m=32768", "m=19456");
        assert!(Hash(old).is_outdated());
    }
}
