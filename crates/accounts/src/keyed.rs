//! Hashes that nobody can make or guess without the app's key, for values that would be easy to find by
//! trying them all.

use laravel::config::config;
use laravel::crypt::Encrypter;

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use crate::session::hex;

/// The hash to store. `what` keeps hashes for different uses apart.
pub fn hash(what: &str, value: &str) -> laravel::Result<String> {
    let encrypter = Encrypter::from_config(&config().app)?;
    Ok(with(encrypter.key(), what, value))
}

/// Every hash that may have been stored for this value: with today's key, and with those in
/// `APP_PREVIOUS_KEYS`.
pub fn hashes(what: &str, value: &str) -> laravel::Result<Vec<String>> {
    let encrypter = Encrypter::from_config(&config().app)?;
    Ok(encrypter.keys().map(|key| with(key, what, value)).collect())
}

fn with(key: &[u8], what: &str, value: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC accepts keys of any length");
    mac.update(format!("{what}\n{value}").as_bytes());
    hex(&mac.finalize().into_bytes())
}
