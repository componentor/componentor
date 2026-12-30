use std::sync::LazyLock;

use aws_lc_rs::signature::{ED25519, ML_DSA_65, UnparsedPublicKey};
use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use serde::{Deserialize, Serialize};

use crate::list::{Envelope, List, MOST_BYTES, Refused};

/// The texts of the files in release/keys.
const BUILT_IN: &[&str] = include!(concat!(env!("OUT_DIR"), "/keys.rs"));

/// Before the list in what is signed, so that a signature on anything else is never one on a list.
const BEFORE: &str = "componentor releases v1\n";

pub(crate) const ED25519_LENGTH: usize = 32;
pub(crate) const ML_DSA_65_LENGTH: usize = 1952;

pub(crate) fn signed(list: &str) -> Vec<u8> {
    [BEFORE, list].concat().into_bytes()
}

/// Before the list of a plugin's files in what is signed. So a signature on a plugin is never one on a list of releases.
const BEFORE_A_PLUGIN: &str = "componentor plugin v1\n";

pub(crate) fn signed_plugin(files: &str) -> Vec<u8> {
    [BEFORE_A_PLUGIN, files].concat().into_bytes()
}

/// What a key has signed a plugin with (record 0018, Decision 44).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginSignature {
    pub ed25519: String,
    #[serde(rename = "ml-dsa-65")]
    pub ml_dsa_65: String,
}

/// The public half of a key, which is two keys that are used together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicKey {
    pub(crate) name: String,
    pub(crate) ed25519: Vec<u8>,
    pub(crate) ml_dsa_65: Vec<u8>,
}

impl PublicKey {
    /// Reads three lines: `name`, `ed25519` and `ml-dsa-65`, each with its value after a space. `None` for anything
    /// else.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let mut value = |name: &str| lines.next()?.strip_prefix(name)?.strip_prefix(' ');
        let name = value("name")?.to_owned();
        let ed25519 = BASE64_STANDARD.decode(value("ed25519")?).ok()?;
        let ml_dsa_65 = BASE64_STANDARD.decode(value("ml-dsa-65")?).ok()?;
        let is_name = !name.is_empty()
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte));
        let is_whole = is_name && ed25519.len() == ED25519_LENGTH && ml_dsa_65.len() == ML_DSA_65_LENGTH;
        (is_whole && lines.next().is_none()).then_some(Self {
            name,
            ed25519,
            ml_dsa_65,
        })
    }

    /// What [`read`](Self::read) reads.
    #[must_use]
    pub fn to_text(&self) -> String {
        format!(
            "name {}\ned25519 {}\nml-dsa-65 {}\n",
            self.name,
            BASE64_STANDARD.encode(&self.ed25519),
            BASE64_STANDARD.encode(&self.ml_dsa_65)
        )
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// What tells one key from another. The name isn't in it, because anybody can choose any.
    #[must_use]
    pub fn fingerprint(&self) -> String {
        crate::sha256([&self.ed25519[..], &self.ml_dsa_65].concat().as_slice()).unwrap_or_default()
    }

    /// Whether this key has signed a plugin with these files.
    #[must_use]
    pub fn has_signed_plugin(&self, files: &str, signature: &PluginSignature) -> bool {
        let decoded = (
            BASE64_STANDARD.decode(&signature.ed25519),
            BASE64_STANDARD.decode(&signature.ml_dsa_65),
        );
        matches!(decoded, (Ok(first), Ok(second)) if self.has_signed(&signed_plugin(files), &first, &second))
    }

    /// Both must be right. Whoever breaks one kind of signature has nothing.
    fn has_signed(&self, message: &[u8], ed25519: &[u8], ml_dsa_65: &[u8]) -> bool {
        let first = UnparsedPublicKey::new(&ED25519, &self.ed25519).verify(message, ed25519);
        let second = UnparsedPublicKey::new(&ML_DSA_65, &self.ml_dsa_65).verify(message, ml_dsa_65);
        first.is_ok() && second.is_ok()
    }
}

/// The keys that count.
#[derive(Debug, Clone, Default)]
pub struct Trust(Vec<PublicKey>);

impl Trust {
    #[must_use]
    pub const fn new(keys: Vec<PublicKey>) -> Self {
        Self(keys)
    }

    /// Those that this program was built with.
    ///
    /// # Panics
    ///
    /// Panics when a file in release/keys isn't a key. A test finds that first.
    #[must_use]
    pub fn built_in() -> &'static Self {
        static KEYS: LazyLock<Trust> = LazyLock::new(|| {
            Trust(
                BUILT_IN
                    .iter()
                    .map(|text| PublicKey::read(text).expect("the files in release/keys are keys"))
                    .collect(),
            )
        });
        &KEYS
    }

    /// The names of the keys, the one for now first and the ones for later after it.
    #[must_use]
    pub fn names(&self) -> Vec<&str> {
        let mut names: Vec<_> = self.0.iter().map(|key| key.name.as_str()).collect();
        names.sort_by_key(|name| (name.parse::<u32>().unwrap_or(u32::MAX), *name));
        names
    }

    /// The keys that are in a program that somebody built. Nothing runs it: this looks for them in the file, so it
    /// also works for another kind of computer.
    #[must_use]
    pub fn found_in(program: &[u8]) -> Vec<PublicKey> {
        const START: &[u8] = b"name ";
        /// Longer than the text of any key.
        const LONGEST: usize = 4096;
        let mut found = Vec::new();
        for (at, _) in program
            .windows(START.len())
            .enumerate()
            .filter(|(_, part)| *part == START)
        {
            let part = &program[at..program.len().min(at + LONGEST)];
            // Three lines, whatever comes after them.
            let Some((end, _)) = part.iter().enumerate().filter(|(_, byte)| **byte == b'\n').nth(2) else {
                continue;
            };
            let key = std::str::from_utf8(&part[..=end]).ok().and_then(PublicKey::read);
            if let Some(key) = key.filter(|key| !found.contains(key)) {
                found.push(key);
            }
        }
        found
    }

    /// Whether this is one of them, whatever it's called.
    #[must_use]
    pub fn has(&self, key: &PublicKey) -> bool {
        self.0
            .iter()
            .any(|one| (&one.ed25519, &one.ml_dsa_65) == (&key.ed25519, &key.ml_dsa_65))
    }

    /// Whether these are exactly the keys here.
    #[must_use]
    pub fn is_exactly(&self, keys: &[PublicKey]) -> bool {
        self.0.len() == keys.len() && self.0.iter().all(|key| keys.contains(key))
    }

    /// Without a key, nothing can be trusted.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[must_use]
    pub const fn len(&self) -> usize {
        self.0.len()
    }

    /// Read a signed list. Nothing in it is looked at before the signatures are right.
    ///
    /// # Errors
    ///
    /// Fails when none of the keys has signed it, or when it isn't a list.
    pub fn open(&self, envelope: &str) -> Result<List, Refused> {
        if envelope.len() > MOST_BYTES {
            return Err(Refused::NotAList);
        }
        let envelope: Envelope = serde_json::from_str(envelope).map_err(|_| Refused::NotAList)?;
        let message = signed(&envelope.list);
        let signed_by = envelope.signatures.iter().find(|signature| {
            let decoded = (
                BASE64_STANDARD.decode(&signature.ed25519),
                BASE64_STANDARD.decode(&signature.ml_dsa_65),
            );
            let (Ok(ed25519), Ok(ml_dsa_65)) = decoded else {
                return false;
            };
            self.0
                .iter()
                .any(|key| key.name == signature.key && key.has_signed(&message, &ed25519, &ml_dsa_65))
        });
        let signed_by = signed_by.ok_or(Refused::NotSigned)?;
        List::read(&envelope.list, &signed_by.key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_in_the_repository_are_keys_with_names_of_their_own() {
        let mut names: Vec<_> = Trust::built_in().0.iter().map(|key| &key.name).collect();
        let all = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), all);
    }

    #[test]
    fn half_a_key_is_none() {
        let key = PublicKey {
            name: "1".into(),
            ed25519: vec![1; ED25519_LENGTH],
            ml_dsa_65: vec![2; ML_DSA_65_LENGTH],
        };
        let text = key.to_text();
        assert_eq!(PublicKey::read(&text), Some(key));
        let without_the_last = text.lines().take(2).collect::<Vec<_>>().join("\n");
        for wrong in [
            "",
            &without_the_last,
            &format!("{text}more"),
            &text.replace("name 1", "name "),
        ] {
            assert_eq!(PublicKey::read(wrong), None);
        }
    }
}
