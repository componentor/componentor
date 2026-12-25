use std::fmt;

use componentor_migrations::Release;
use serde::{Deserialize, Serialize};

/// A longer list isn't read. A release takes about one kilobyte.
pub const MOST_BYTES: usize = 1024 * 1024;
/// How much one archive may take.
const MOST_IN_A_FILE: u64 = 512 * 1024 * 1024;
const LONGEST_NOTES: usize = 20_000;
/// A list with a higher number isn't one of ours. We make a few each month.
const HIGHEST_NUMBER: u64 = 1_000_000;

/// The file `releases.json`. The list is a text inside it, so that it's signed exactly as it's written.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Envelope {
    pub list: String,
    pub signatures: Vec<Signature>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Signature {
    /// The name of the key.
    pub key: String,
    pub ed25519: String,
    pub ml_dsa_65: String,
}

/// Why a list isn't used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// It isn't a list that this program can read.
    NotAList,
    /// Not by a key that counts, or only one of the two signatures is right.
    NotSigned,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotAList => "it isn't a list of releases",
            Self::NotSigned => "it isn't signed with our key",
        })
    }
}

impl std::error::Error for Refused {}

/// All releases, the newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct List {
    /// Higher in every list than in the one before.
    pub number: u64,
    /// The name of the key that signed it.
    pub key: String,
    /// The day it was signed, such as `2027-01-15`.
    pub made: String,
    pub releases: Vec<Published>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published {
    pub version: Release,
    /// The day it came out.
    pub date: String,
    /// What's new, as plain text. It's never HTML, whatever it looks like.
    pub notes: String,
    pub notes_nb: Option<String>,
    pub is_security: bool,
    /// The oldest version that can go straight to this one.
    pub from: Release,
    /// The release that last changed the database.
    pub database: Release,
    /// Nobody should use it any more.
    pub withdrawn: Option<Withdrawn>,
    files: Vec<(Platform, Download)>,
}

/// Why a release was withdrawn, as plain text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Withdrawn {
    pub why: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why_nb: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Download {
    pub size: u64,
    /// 64 hexadecimal digits.
    pub sha256: String,
}

/// A kind of computer that we build the program for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Platform {
    Mac,
    LinuxArm64,
    #[serde(rename = "linux-x86_64")]
    LinuxX64,
}

impl Platform {
    pub const ALL: [Self; 3] = [Self::Mac, Self::LinuxArm64, Self::LinuxX64];

    /// This computer's. `None` when we build nothing for it.
    #[must_use]
    pub const fn this() -> Option<Self> {
        if cfg!(target_os = "macos") {
            Some(Self::Mac)
        } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            Some(Self::LinuxArm64)
        } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            Some(Self::LinuxX64)
        } else {
            None
        }
    }

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Mac => "mac",
            Self::LinuxArm64 => "linux-arm64",
            Self::LinuxX64 => "linux-x86_64",
        }
    }

    /// The name of the archive, as release/build.sh writes it.
    #[must_use]
    pub fn archive(self, version: Release) -> String {
        format!("componentor-{version}-{}.tar.gz", self.as_str())
    }
}

/// How a list is written.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Written {
    pub number: u64,
    pub made: String,
    pub releases: Vec<WrittenRelease>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct WrittenRelease {
    pub version: String,
    pub date: String,
    pub notes: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes_nb: Option<String>,
    #[serde(default)]
    pub security: bool,
    pub from: String,
    pub database: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub withdrawn: Option<Withdrawn>,
    pub files: Vec<WrittenFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct WrittenFile {
    pub platform: String,
    #[serde(flatten)]
    pub file: Download,
}

impl List {
    /// A list with a mistake in it isn't used at all, because then we signed something that we didn't mean.
    pub(crate) fn read(text: &str, key: &str) -> Result<Self, Refused> {
        let written: Written = serde_json::from_str(text).map_err(|_| Refused::NotAList)?;
        let mut releases = written
            .releases
            .into_iter()
            .map(Published::read)
            .collect::<Option<Vec<_>>>()
            .ok_or(Refused::NotAList)?;
        releases.sort_by_key(|release| std::cmp::Reverse(release.version));
        let is_once_each = releases.windows(2).all(|two| two[0].version != two[1].version);
        if !(1..=HIGHEST_NUMBER).contains(&written.number) || !is_a_day(&written.made) || !is_once_each {
            return Err(Refused::NotAList);
        }
        Ok(Self {
            number: written.number,
            key: key.to_owned(),
            made: written.made,
            releases,
        })
    }

    /// A release, also one that was withdrawn.
    #[must_use]
    pub fn find(&self, version: Release) -> Option<&Published> {
        self.releases.iter().find(|release| release.version == version)
    }

    /// Why nobody should use a version any more, if that is so.
    #[must_use]
    pub fn withdrawn(&self, version: Release) -> Option<&Withdrawn> {
        self.find(version)?.withdrawn.as_ref()
    }

    /// The newest one that somebody should use.
    #[must_use]
    pub fn newest(&self) -> Option<&Published> {
        self.releases.iter().find(|release| release.withdrawn.is_none())
    }

    /// Whether anything on the way from `this` to `to` fixes a security problem. Whoever goes there gets all of it.
    #[must_use]
    pub fn fixes_security(&self, this: Release, to: Release) -> bool {
        let on_the_way = |release: &&Published| release.version > this && release.version <= to;
        self.releases
            .iter()
            .filter(on_the_way)
            .any(|release| release.is_security)
    }

    /// The newest that `this` can go straight to, if there is a newer one.
    #[must_use]
    pub fn newest_after(&self, this: Release) -> Option<&Published> {
        self.releases.iter().find(|release| release.can_follow(this))
    }

    /// The newest patch of `this`: the same two numbers first, and it doesn't change the database. Only these install
    /// themselves.
    #[must_use]
    pub fn patch_after(&self, this: Release) -> Option<&Published> {
        self.releases
            .iter()
            .find(|release| release.can_follow(this) && release.is_patch_of(this))
    }
}

impl Published {
    fn read(written: WrittenRelease) -> Option<Self> {
        let files = written
            .files
            .into_iter()
            // A kind of computer that this program doesn't know of is no mistake.
            .filter_map(|file| {
                let platform = Platform::ALL.into_iter().find(|one| one.as_str() == file.platform)?;
                Some((platform, file.file))
            })
            .collect::<Vec<_>>();
        let read = Self {
            version: written.version.parse().ok()?,
            date: written.date,
            notes: written.notes,
            notes_nb: written.notes_nb,
            is_security: written.security,
            from: written.from.parse().ok()?,
            database: written.database.parse().ok()?,
            withdrawn: written.withdrawn,
            files,
        };
        let is_checksum = |text: &str| {
            text.len() == 64
                && text
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        };
        let is_right = is_a_day(&read.date)
            && read.notes.len() <= LONGEST_NOTES
            && read.notes_nb.as_ref().is_none_or(|notes| notes.len() <= LONGEST_NOTES)
            && read.withdrawn.as_ref().is_none_or(|withdrawn| {
                withdrawn.why.len() <= LONGEST_NOTES
                    && withdrawn.why_nb.as_ref().is_none_or(|why| why.len() <= LONGEST_NOTES)
            })
            && read.database <= read.version
            && read
                .files
                .iter()
                .all(|(_, file)| is_checksum(&file.sha256) && (1..=MOST_IN_A_FILE).contains(&file.size));
        is_right.then_some(read)
    }

    #[must_use]
    pub fn file(&self, platform: Platform) -> Option<&Download> {
        self.files
            .iter()
            .find(|(one, _)| *one == platform)
            .map(|(_, file)| file)
    }

    fn can_follow(&self, this: Release) -> bool {
        self.version > this && self.from <= this && self.withdrawn.is_none()
    }

    /// Whether going from `this` to it is only a patch, and changes nothing in the database.
    #[must_use]
    pub fn is_patch_of(&self, this: Release) -> bool {
        self.version.is_same_minor(this) && self.database <= this
    }
}

/// Like `2027-01-15`. Whether there is such a day doesn't matter: it's only shown.
fn is_a_day(text: &str) -> bool {
    text.len() == 10
        && text.bytes().enumerate().all(|(at, byte)| match at {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(version: &str, from: &str, database: &str) -> serde_json::Value {
        serde_json::json!({
            "version": version, "date": "2027-01-15", "notes": "New.", "from": from, "database": database,
            "files": [
                { "platform": "mac", "size": 5, "sha256": "a".repeat(64) },
                { "platform": "toaster", "size": 5, "sha256": "a".repeat(64) },
            ],
        })
    }

    fn list(releases: &[serde_json::Value]) -> Result<List, Refused> {
        List::read(
            &serde_json::json!({ "number": 3, "made": "2027-01-15", "releases": releases }).to_string(),
            "1",
        )
    }

    fn version(text: &str) -> Release {
        text.parse().unwrap()
    }

    #[test]
    fn a_patch_is_told_apart_from_the_rest() {
        let list = list(&[
            release("0.1.1", "0.1.0", "0.1.0"),
            release("0.1.3", "0.1.0", "0.1.0"),
            release("0.2.0", "0.1.0", "0.2.0"),
            release("0.2.1", "0.1.0", "0.2.0"),
            release("1.0.0", "0.2.0", "1.0.0"),
        ])
        .unwrap();
        let to = |found: Option<&Published>| found.map(|release| release.version.to_string());
        for (this, patch, newest) in [
            ("0.1.0", Some("0.1.3"), Some("0.2.1")),
            ("0.1.3", None, Some("0.2.1")),
            // Not down again, also when the list has nothing newer.
            ("0.1.4", None, Some("0.2.1")),
            ("0.2.0", Some("0.2.1"), Some("1.0.0")),
            ("1.0.0", None, None),
            ("1.0.1", None, None),
            ("0.0.9", None, None),
        ] {
            assert_eq!(to(list.patch_after(version(this))).as_deref(), patch, "{this}");
            assert_eq!(to(list.newest_after(version(this))).as_deref(), newest, "{this}");
        }
    }

    #[test]
    fn a_patch_that_changes_the_database_does_not_count_as_one() {
        let list = list(&[release("0.1.1", "0.1.0", "0.1.1")]).unwrap();
        assert!(list.patch_after(version("0.1.0")).is_none());
        assert!(list.newest_after(version("0.1.0")).is_some());
    }

    #[test]
    fn a_withdrawn_release_is_nobodys_next_one() {
        let mut bad = release("0.1.3", "0.1.0", "0.1.0");
        bad["withdrawn"] = serde_json::json!({ "why": "It loses pictures." });
        let mut fix = release("0.1.1", "0.1.0", "0.1.0");
        fix["security"] = true.into();
        let list = list(&[fix, release("0.1.2", "0.1.0", "0.1.0"), bad]).unwrap();
        for this in ["0.1.0", "0.1.1"] {
            assert_eq!(list.patch_after(version(this)).unwrap().version, version("0.1.2"));
        }
        assert!(list.newest_after(version("0.1.2")).is_none());
        assert_eq!(list.newest().unwrap().version, version("0.1.2"));
        assert_eq!(list.withdrawn(version("0.1.3")).unwrap().why, "It loses pictures.");
        assert!(list.withdrawn(version("0.1.2")).is_none());
        // Whoever goes past a fix gets it too.
        assert!(list.fixes_security(version("0.1.0"), version("0.1.2")));
        assert!(!list.fixes_security(version("0.1.1"), version("0.1.2")));
    }

    #[test]
    fn only_kinds_of_computers_that_are_known_are_kept() {
        let list = list(&[release("0.1.1", "0.1.0", "0.1.0")]).unwrap();
        assert!(list.releases[0].file(Platform::Mac).is_some());
        assert!(list.releases[0].file(Platform::LinuxArm64).is_none());
    }

    #[test]
    fn a_list_with_a_mistake_is_not_used() {
        let good = || release("0.1.1", "0.1.0", "0.1.0");
        assert!(list(&[good()]).is_ok());
        assert!(list(&[good(), good()]).is_err());
        for (what, wrong) in [
            ("version", serde_json::json!("0.1")),
            ("date", serde_json::json!("soon")),
            ("notes", serde_json::json!("a".repeat(LONGEST_NOTES + 1))),
            ("from", serde_json::json!("")),
            ("database", serde_json::json!("0.1.2")),
            (
                "files",
                serde_json::json!([{ "platform": "mac", "size": 5, "sha256": "A".repeat(64) }]),
            ),
            (
                "files",
                serde_json::json!([{ "platform": "mac", "size": 0, "sha256": "a".repeat(64) }]),
            ),
            (
                "files",
                serde_json::json!([{ "platform": "mac", "size": u64::MAX, "sha256": "a".repeat(64) }]),
            ),
        ] {
            let mut release = good();
            release[what] = wrong;
            assert_eq!(list(&[release]), Err(Refused::NotAList), "{what}");
        }
        for wrong in [
            "",
            "[]",
            r#"{"number":0,"made":"2027-01-15","releases":[]}"#,
            r#"{"number":1000001,"made":"2027-01-15","releases":[]}"#,
        ] {
            assert_eq!(List::read(wrong, "1"), Err(Refused::NotAList));
        }
    }
}
