//! Keys and signatures. Only `release/sign-release.sh` and tests have this.

use std::fmt;

use aws_lc_rs::rand;
use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair as _, ML_DSA_65_SIGNING, PqdsaKeyPair};
use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;

use componentor_migrations::Release;

use crate::keys::{PluginSignature, PublicKey, Trust, signed, signed_plugin};
use crate::list::{
    Download, Envelope, List, Platform, Refused, Signature, Withdrawn, Written, WrittenFile, WrittenRelease,
};

const SEED: usize = 32;

/// Both halves of a key.
pub struct SecretKey {
    name: String,
    /// The seed of the Ed25519 key, and then that of the ML-DSA-65 key.
    seeds: [u8; 2 * SEED],
}

impl fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SecretKey")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl SecretKey {
    /// A new one.
    ///
    /// # Panics
    ///
    /// Panics when the computer has no random numbers.
    #[must_use]
    pub fn make(name: &str) -> Self {
        let mut seeds = [0; 2 * SEED];
        rand::fill(&mut seeds).expect("the computer has random numbers");
        Self {
            name: name.to_owned(),
            seeds,
        }
    }

    /// Reads what [`to_secret_text`](Self::to_secret_text) wrote.
    #[must_use]
    pub fn read(name: &str, text: &str) -> Option<Self> {
        let seeds = BASE64_STANDARD.decode(text.trim()).ok()?.try_into().ok()?;
        Some(Self {
            name: name.to_owned(),
            seeds,
        })
    }

    #[must_use]
    pub fn to_secret_text(&self) -> String {
        BASE64_STANDARD.encode(self.seeds)
    }

    fn pairs(&self) -> (Ed25519KeyPair, PqdsaKeyPair) {
        let (first, second) = self.seeds.split_at(SEED);
        (
            Ed25519KeyPair::from_seed_unchecked(first).expect("the seed is 32 bytes"),
            PqdsaKeyPair::from_seed(&ML_DSA_65_SIGNING, second).expect("the seed is 32 bytes"),
        )
    }

    #[must_use]
    pub fn public(&self) -> PublicKey {
        let (ed25519, ml_dsa_65) = self.pairs();
        PublicKey {
            name: self.name.clone(),
            ed25519: ed25519.public_key().as_ref().to_vec(),
            ml_dsa_65: ml_dsa_65.public_key().as_ref().to_vec(),
        }
    }

    /// Both signatures of a message, as text.
    fn sign_both(&self, message: &[u8]) -> (String, String) {
        let (ed25519, ml_dsa_65) = self.pairs();
        let mut second = vec![0; ML_DSA_65_SIGNING.signature_len()];
        let length = ml_dsa_65.sign(message, &mut second).expect("a message can be signed");
        second.truncate(length);
        (
            BASE64_STANDARD.encode(ed25519.sign(message)),
            BASE64_STANDARD.encode(second),
        )
    }

    /// Sign the list of a plugin's files.
    ///
    /// # Panics
    ///
    /// Panics when AWS-LC can't sign, which has no reason to happen.
    #[must_use]
    pub fn sign_plugin(&self, files: &str) -> PluginSignature {
        let (ed25519, ml_dsa_65) = self.sign_both(&signed_plugin(files));
        PluginSignature { ed25519, ml_dsa_65 }
    }

    /// The file `releases.json` for a list.
    ///
    /// # Panics
    ///
    /// Panics when AWS-LC can't sign, which has no reason to happen.
    #[must_use]
    pub fn sign(&self, list: &str) -> String {
        let (ed25519, ml_dsa_65) = self.sign_both(&signed(list));
        let envelope = Envelope {
            list: list.to_owned(),
            signatures: vec![Signature {
                key: self.name.clone(),
                ed25519,
                ml_dsa_65,
            }],
        };
        let mut text = serde_json::to_string_pretty(&envelope).expect("it's plain data");
        text.push('\n');
        text
    }
}

/// A list that isn't signed yet.
#[derive(Debug, Default)]
pub struct Draft {
    /// Of the list before.
    number: u64,
    releases: Vec<WrittenRelease>,
}

/// Why a release can't be in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mistake(String);

impl fmt::Display for Mistake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Mistake {}

impl Draft {
    /// Go on from the list that is out now.
    ///
    /// # Errors
    ///
    /// Fails when that isn't signed with a key that counts.
    pub fn after(envelope: &str, trust: &Trust) -> Result<Self, Refused> {
        let number = trust.open(envelope)?.number;
        let envelope: Envelope = serde_json::from_str(envelope).map_err(|_| Refused::NotAList)?;
        let written: Written = serde_json::from_str(&envelope.list).map_err(|_| Refused::NotAList)?;
        Ok(Self {
            number,
            releases: written.releases,
        })
    }

    pub fn remove(&mut self, version: Release) {
        let version = version.to_string();
        self.releases.retain(|release| release.version != version);
    }

    /// Say that nobody should use a release any more, and why. It stays in the list, so that a site that runs it hears so.
    ///
    /// # Errors
    ///
    /// Fails when the list doesn't have it, or when nobody could read why.
    pub fn withdraw(&mut self, version: Release, date: &str, why: &str, why_nb: Option<&str>) -> Result<(), Mistake> {
        let text = version.to_string();
        let release = self.releases.iter_mut().find(|release| release.version == text);
        let release = release.ok_or_else(|| Mistake(format!("{version} isn't in the list")))?;
        if why.is_empty() {
            return Err(Mistake("say why".into()));
        }
        release.withdrawn = Some(Withdrawn {
            why: why.to_owned(),
            why_nb: why_nb.map(str::to_owned),
        });
        match List::read(&self.to_list(date), "") {
            Ok(_) => Ok(()),
            Err(_) => Err(Mistake("the reason is too long".into())),
        }
    }

    /// Add a release. The notes are in English, and in Norwegian if there are any. `from` is the oldest version that can
    /// go straight to it, and `database` the release that last changed the database.
    ///
    /// # Errors
    ///
    /// Fails when the version is there already, when it's a patch that changes the database, and when something in it
    /// couldn't be read again.
    pub fn add(
        &mut self,
        version: Release,
        date: &str,
        (notes, notes_nb): (&str, Option<&str>),
        is_security: bool,
        (from, database): (Release, Release),
        files: &[(Platform, u64, String)],
    ) -> Result<(), Mistake> {
        if self
            .releases
            .iter()
            .any(|release| release.version == version.to_string())
        {
            return Err(Mistake(format!("{version} is in the list already")));
        }
        if !database.may_change_the_database() {
            return Err(Mistake(format!(
                "{database} changes the database, and a patch may not (record 0012, Decision 9)"
            )));
        }
        let release = WrittenRelease {
            version: version.to_string(),
            date: date.to_owned(),
            notes: notes.to_owned(),
            notes_nb: notes_nb.map(str::to_owned),
            security: is_security,
            from: from.to_string(),
            database: database.to_string(),
            withdrawn: None,
            files: files
                .iter()
                .map(|(platform, size, sha256)| WrittenFile {
                    platform: platform.as_str().to_owned(),
                    file: Download {
                        size: *size,
                        sha256: sha256.clone(),
                    },
                })
                .collect(),
        };
        self.releases.push(release);
        if List::read(&self.to_list(date), "").is_err() {
            self.releases.pop();
            return Err(Mistake(format!("something about {version} isn't as it should be")));
        }
        Ok(())
    }

    fn to_list(&self, made: &str) -> String {
        let list = Written {
            number: self.number + 1,
            made: made.to_owned(),
            releases: self.releases.clone(),
        };
        serde_json::to_string(&list).expect("it's plain data")
    }

    /// The file `releases.json`, with the next number.
    #[must_use]
    pub fn sign(&self, key: &SecretKey, made: &str) -> String {
        key.sign(&self.to_list(made))
    }
}
