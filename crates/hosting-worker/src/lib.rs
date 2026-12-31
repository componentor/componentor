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
pub mod copies;
pub mod docker;
pub mod folder;
pub mod keeper;
pub mod kubernetes;
mod parts;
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
    pub about: About,
}

/// What else its card says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct About {
    /// It answered once, so there's something to copy, and it can get a newer image than it has.
    pub is_older: bool,
    /// Its new version was begun and isn't done.
    pub is_changing: bool,
    /// Something was put there to make it from.
    pub is_to_restore: bool,
    /// When it was last copied for another place, if there's anything in it. `None` when it never was.
    pub copied_at: Option<Option<i64>>,
    /// For staff.
    pub image: Option<String>,
    pub copy_bytes: Option<u64>,
}

impl About {
    fn from_card(card: &Card, newest: &str) -> Self {
        Self {
            is_older: card.has_started && card.image.as_deref().is_some_and(|image| image != newest),
            is_changing: card.change.is_some(),
            is_to_restore: false,
            copied_at: card.has_started.then_some(card.backed_up_at),
            image: card.image.clone(),
            copy_bytes: card.copy_bytes,
        }
    }

    /// What the control plane hears.
    fn told(&self) -> componentor_hosting_wire::About {
        componentor_hosting_wire::About {
            version: self.image.as_deref().map(version_of),
            copied_at: self.copied_at.flatten(),
            copy_bytes: self.copy_bytes,
        }
    }
}

impl Found {
    /// What a card says about a site, and whether its volume is there and the site runs.
    fn from_card(id: Uuid, card: Result<Card>, newest: &str, has_volume: bool, runs: bool) -> Self {
        let about = card
            .as_ref()
            .map(|card| About::from_card(card, newest))
            .unwrap_or_default();
        let card = match card {
            Ok(card) => card,
            Err(Trouble(why)) => {
                // The name was on the card.
                let site = Site {
                    id,
                    name: String::new(),
                };
                let is = Is::Unclear { runs, why };
                return Self { site, is, about };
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
        Self { site, is, about }
    }

    /// Something that is there of a site without a card.
    fn lost(id: Uuid, name: &str, runs: bool) -> Self {
        let site = Site { id, name: name.into() };
        let why = lost().0;
        Self {
            site,
            is: Is::Unclear { runs, why },
            about: About::default(),
        }
    }
}

/// What an image is called after its last colon. Where the image comes from is nobody else's business.
fn version_of(image: &str) -> String {
    let (name, digest) = image.split_once('@').unwrap_or((image, ""));
    let tag = name.rsplit('/').next().and_then(|last| last.split_once(':'));
    let version = tag.map_or(digest, |(_, tag)| tag);
    version.chars().take(64).collect()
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

    /// Whether the newest image didn't work on a site. Then no other gets it until somebody has looked.
    fn is_held(&self) -> Result<bool>;

    /// Bring the site to the newest image, with a backup from right before. No if it didn't work, and the site is as it was.
    fn upgrade(&self, site: &Site) -> impl Future<Output = Result<bool>>;

    /// Make an encrypted copy for another place. The site goes on meanwhile.
    fn copy(&self, site: &Site, now: i64) -> impl Future<Output = Result<()>>;

    /// Stop the site, and let what was put there to restore take its place. After that it's a backup.
    fn replace(&self, site: &Site, now: i64) -> impl Future<Output = Result<()>>;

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

    #[test]
    fn a_version_never_says_where_the_image_comes_from() {
        for (image, version) in [
            ("componentor:0.8.0", "0.8.0"),
            ("images.example:5000/cms/componentor:0.8.0", "0.8.0"),
            ("images.example/componentor:0.8.0@sha256:abc", "0.8.0"),
            ("images.example:5000/componentor@sha256:abc", "sha256:abc"),
            ("images.example:5000/componentor", ""),
        ] {
            assert_eq!(version_of(image), version, "{image}");
        }
    }
}
