//! Signatures of others, such as below a report from a supplier. The site checks them, so that no plugin has to bring the
//! means for it.

use serde_json::json;

use crate::{Error, ask};

/// Whether `signature` was made for `text` with the key that belongs to `public_key`: ECDSA with P-256 and SHA-256. The key
/// (as `SubjectPublicKeyInfo`) and the signature (as DER) are in Base64.
///
/// # Errors
///
/// When there is no site to ask.
pub fn is_signed(public_key: &str, text: &str, signature: &str) -> Result<bool, Error> {
    ask(&json!({ "ask": "signed", "public_key": public_key, "text": text, "signature": signature }))
}
