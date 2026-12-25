//! The program that makes sites (record 0011, Decision 7).
//!
//! The control plane faces the internet, so it only keeps a list of how the sites should be. This program asks for the
//! list, compares it with what is there, and does what is missing. Nobody can call it: it listens to nothing.
//!
//! **It doesn't trust the list.** A wish is an ID, a name and one of three words, and everything else comes from this
//! program's own settings and templates. [`keeper`] has the limits that hold whatever the list says: how many sites
//! there can be, how many are deleted in an hour, and how long a backup is kept.
//!
//! Where the sites are is up to a [`Driver`]: [`docker`] for developers and tests, [`kubernetes`] for real servers.

pub mod asks;
pub mod docker;
pub mod folder;
pub mod keeper;
pub mod kubernetes;
pub mod settings;

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

pub use componentor_hosting_wire::{State, Uuid, Wish, Wished, Wishes};

use crate::folder::Card;

/// What went wrong, for the log. It never holds a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trouble(pub String);

impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Trouble {}

pub type Result<T> = std::result::Result<T, Trouble>;

/// Says what was being done when it went wrong.
pub trait While<T> {
    fn when(self, doing: impl fmt::Display) -> Result<T>;
}

impl<T, E: fmt::Display> While<T> for std::result::Result<T, E> {
    fn when(self, doing: impl fmt::Display) -> Result<T> {
        self.map_err(|error| Trouble(format!("{doing}: {error}")))
    }
}

/// A site to make or change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    pub id: Uuid,
    pub name: String,
}

/// A site that is there, or its backup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub site: Site,
    pub is: Is,
}

impl Found {
    /// What a card says about a site, and whether its volume is there and the site runs.
    fn from_card(id: Uuid, card: Result<Card>, has_volume: bool, runs: bool) -> Self {
        let card = match card {
            Ok(card) => card,
            Err(Trouble(why)) => {
                // The name was on the card.
                let site = Site {
                    id,
                    name: String::new(),
                };
                let is = Is::Unclear { runs, why };
                return Self { site, is };
            }
        };
        let is = match card.kept_since {
            Some(since) => Is::Kept(since),
            // As when the folder is older than what happened since. Starting it would make an empty site.
            None if card.has_started && !has_volume => Is::Unclear {
                runs,
                why: "its card says that it's there, but it has no volume. Is the program's own folder an old copy?"
                    .into(),
            },
            // Until it has answered once, it's only halfway made, whatever runs.
            None if runs && card.has_started => Is::Running(card.port),
            None => Is::Stopped,
        };
        let site = Site { id, name: card.name };
        Self { site, is }
    }

    /// Something that is there of a site without a card.
    fn lost(id: Uuid, name: &str, runs: bool) -> Self {
        let site = Site { id, name: name.into() };
        let why = lost().0;
        Self {
            site,
            is: Is::Unclear { runs, why },
        }
    }
}

fn lost() -> Trouble {
    Trouble(
        "there is something of this site, but no card and no key of it. Put back the program's own folder from its copy"
            .into(),
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Is {
    /// It answers. The port is for Docker.
    Running(Option<u16>),
    /// It's there but doesn't run, or was made only halfway.
    Stopped,
    /// Only its backup is there, since this moment in seconds.
    Kept(i64),
    /// Something of it is there, but what this program knew about it is lost or can't be read. It isn't touched, except
    /// that it can be stopped. Then somebody must look: a new key would make its recovery codes worthless.
    Unclear { runs: bool, why: String },
}

/// Whether anything is left of a site that was deleted.
pub type HasBackup = bool;

/// Where the sites are. Everything here can be done again after it was stopped halfway. Different sites are worked on at
/// the same time.
pub trait Driver: 'static {
    /// Every site there is, and every backup of one: what the program's own folder says, together with what is really
    /// there. One that can't be read is [`Is::Unclear`], and holds none of the others up.
    fn found(&self) -> impl Future<Output = Result<Vec<Found>>>;

    /// Make what is missing of the site, start it, and wait until it answers. It fails if there's something of the site
    /// that this program knows nothing about.
    fn run(&self, site: &Site) -> impl Future<Output = Result<()>>;

    /// Stop the site. Everything it has stays.
    fn stop(&self, site: &Site) -> impl Future<Output = Result<()>>;

    /// Stop the site, back it up, and delete it only once the backup is known to be good. One that never answered has
    /// nothing to back up, and then there's no backup.
    fn keep(&self, site: &Site, now: i64) -> impl Future<Output = Result<HasBackup>>;

    /// Make the site from its backup. It doesn't run yet.
    fn bring_back(&self, site: &Site) -> impl Future<Output = Result<()>>;

    /// Erase the backup, and everything else that is left of the site.
    fn erase(&self, site: &Site) -> impl Future<Output = Result<()>>;
}

/// The time in seconds.
#[must_use]
pub fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
}

/// One line in the log. With names of sites, which are public, and never with anybody's name.
pub fn log(text: impl fmt::Display) {
    eprintln!("{text}");
}

/// A site's own key, in the form that its settings want.
pub fn site_key() -> Result<String> {
    let mut key = [0; 32];
    getrandom::fill(&mut key).when("a new key")?;
    Ok(format!("base64:{}", base64(&key)))
}

#[must_use]
pub fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for three in bytes.chunks(3) {
        let all = three.iter().fold(0_u32, |all, byte| all << 8 | u32::from(*byte)) << (8 * (3 - three.len()));
        for place in 0..4 {
            if place <= three.len() {
                text.push(char::from(LETTERS[(all >> (18 - 6 * place) & 63) as usize]));
            } else {
                text.push('=');
            }
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_is_as_everybody_writes_it() {
        for (bytes, text) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
        ] {
            assert_eq!(base64(bytes.as_bytes()), text);
        }
        assert_eq!(base64(&[0xff, 0xef, 0xbe]), "/+++");
        assert_ne!(site_key().unwrap(), site_key().unwrap());
    }
}
