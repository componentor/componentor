//! The site's `APP_KEY` in a backup: only a fingerprint of it, to know it again (record 0010, decision 6).

use componentor_accounts::keyed;

const WHAT: &str = "backup";
const VALUE: &str = "the key of this site";

/// The fingerprint of today's key.
pub fn today() -> laravel::Result<String> {
    keyed::hash(WHAT, VALUE)
}

/// Whether this site has the key with that fingerprint, as today's or in `APP_PREVIOUS_KEYS`.
pub fn is_known(fingerprint: &str) -> laravel::Result<bool> {
    Ok(keyed::hashes(WHAT, VALUE)?.iter().any(|known| known == fingerprint))
}
