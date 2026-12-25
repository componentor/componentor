//! That a message is from the other one, is new, and hasn't been changed: an HMAC with SHA-256 over all of it, with a key
//! of 256 bits that is never sent. It holds against quantum computers too (record 0001, Decision 51).

use std::fmt;
use std::str::FromStr;
use std::time::Duration;

use hmac::{Hmac, KeyInit as _, Mac as _};
use sha2::{Digest as _, Sha256};

/// How far apart the two clocks can be. After this, a message is refused, so whoever copied one has little time.
pub const WITHIN: Duration = Duration::from_secs(60);

/// What both have. It's 32 random bytes, written with 64 digits and letters from a to f, as `openssl rand -hex 32`
/// makes them.
#[derive(Clone, PartialEq, Eq)]
pub struct Key([u8; 32]);

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(hidden)")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotAKey;

impl fmt::Display for NotAKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the key must be 64 digits and letters from a to f, as `openssl rand -hex 32` makes them")
    }
}

impl std::error::Error for NotAKey {}

impl FromStr for Key {
    type Err = NotAKey;

    fn from_str(text: &str) -> Result<Self, NotAKey> {
        let bytes = unhex(text.trim()).ok_or(NotAKey)?;
        let key: [u8; 32] = bytes.try_into().map_err(|_| NotAKey)?;
        // Nobody's random key. It's what somebody writes to get past the check.
        if key.iter().all(|byte| *byte == key[0]) {
            return Err(NotAKey);
        }
        Ok(Self(key))
    }
}

/// The proof for a question, as its header has it: when it was made, a number that is used once, and the code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proof(String);

/// What the answer to a question must be proved with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answered(String);

impl Proof {
    /// Prove a question. `at` is the time in seconds, and `once` 16 random bytes.
    #[must_use]
    pub fn of(key: &Key, at: i64, once: [u8; 16], body: &[u8]) -> Self {
        let first = format!("{at}.{}", hex(&once));
        let code = code(key, "question", &first, body);
        Self(format!("{first}.{}", hex(&code.finalize().into_bytes())))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// What the answer to this question is proved with.
    #[must_use]
    pub fn answered(&self) -> Answered {
        Answered(self.0.clone())
    }

    /// Check what came with a question, against each key that counts now. Two do while the key is being changed. Gives
    /// what to prove the answer with, and the key.
    #[must_use]
    pub fn check<'a>(keys: &'a [Key], header: &str, now: i64, body: &[u8]) -> Option<(&'a Key, Answered)> {
        let (first, given) = header.rsplit_once('.')?;
        let (at, once) = first.split_once('.')?;
        let at: i64 = at.parse().ok()?;
        if now.abs_diff(at) > WITHIN.as_secs() || unhex(once)?.len() != 16 {
            return None;
        }
        let given = unhex(given)?;
        keys.iter()
            .find(|key| code(key, "question", first, body).verify_slice(&given).is_ok())
            .map(|key| (key, Answered(header.to_owned())))
    }
}

impl Answered {
    /// The proof of the answer. It belongs to one question, so nobody can send an old answer again.
    #[must_use]
    pub fn prove(&self, key: &Key, body: &[u8]) -> String {
        hex(&code(key, "answer", &self.0, body).finalize().into_bytes())
    }

    #[must_use]
    pub fn check(&self, key: &Key, header: &str, body: &[u8]) -> bool {
        unhex(header).is_some_and(|given| code(key, "answer", &self.0, body).verify_slice(&given).is_ok())
    }
}

/// `what` keeps a question from being sent back as an answer.
fn code(key: &Key, what: &str, about: &str, body: &[u8]) -> Hmac<Sha256> {
    let mut code = Hmac::<Sha256>::new_from_slice(&key.0).expect("any length is a key");
    for part in [b"componentor hosting 1", what.as_bytes(), about.as_bytes(), body] {
        // With the length first, no two messages give the same bytes.
        code.update(&(part.len() as u64).to_be_bytes());
        code.update(part);
    }
    code
}

pub fn fingerprint(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex(bytes: &[u8]) -> String {
    use fmt::Write as _;
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn key(last: &str) -> Key {
        format!("{}{last}", "0123456789abcdef".repeat(4).split_at(62).0)
            .parse()
            .unwrap()
    }

    #[test]
    fn a_question_is_believed_only_with_the_key_in_time_and_unchanged() {
        let (ours, other) = (key("01"), key("02"));
        let proof = Proof::of(&ours, NOW, [7; 16], b"body");
        let check = |keys: &[Key], header: &str, now, body: &[u8]| Proof::check(keys, header, now, body).is_some();
        let both = [other.clone(), ours.clone()];
        for now in [NOW, NOW - 60, NOW + 60] {
            assert!(check(&both, proof.as_str(), now, b"body"));
        }
        assert!(!check(&both, proof.as_str(), NOW + 61, b"body"));
        assert!(!check(&both, proof.as_str(), NOW - 61, b"body"));
        assert!(!check(&both, proof.as_str(), NOW, b"bodz"));
        assert!(!check(&[other], proof.as_str(), NOW, b"body"));
        assert!(!check(&[], proof.as_str(), NOW, b"body"));
        let later = proof.as_str().replacen(&NOW.to_string(), &(NOW + 1).to_string(), 1);
        assert!(!check(&both, &later, NOW, b"body"));
        for wrong in [
            "",
            ".",
            "..",
            "a.b.c",
            "1800000000..",
            &proof.as_str()[..90],
            &format!("{}00", proof.as_str()),
        ] {
            assert!(!check(&both, wrong, NOW, b"body"), "{wrong}");
        }
    }

    #[test]
    fn an_answer_belongs_to_one_question() {
        let key = key("01");
        let (one, two) = (Proof::of(&key, NOW, [1; 16], b"q"), Proof::of(&key, NOW, [2; 16], b"q"));
        let (_, answered) = Proof::check(std::slice::from_ref(&key), one.as_str(), NOW, b"q").unwrap();
        let answer = answered.prove(&key, b"a");
        assert!(one.answered().check(&key, &answer, b"a"));
        assert!(!one.answered().check(&key, &answer, b"b"));
        assert!(!two.answered().check(&key, &answer, b"a"));
        // What the question had is no answer.
        let sent_back = one.as_str().rsplit('.').next().unwrap();
        assert!(!one.answered().check(&key, sent_back, b"q"));
    }

    #[test]
    fn a_key_is_random_and_never_shown() {
        for bad in [
            "",
            "0123",
            &"0".repeat(64),
            &"ab".repeat(32),
            &"g".repeat(64),
            &"01".repeat(33),
        ] {
            assert!(bad.parse::<Key>().is_err(), "{bad}");
        }
        assert_eq!(format!("{:?}", key("01")), "Key(hidden)");
    }
}
