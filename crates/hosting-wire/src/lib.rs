//! What the control plane and the program that makes sites say to each other (record 0011, Decision 7).
//!
//! The program calls, and the control plane never does. It says how its sites are ([`Report`]), and hears how they
//! should be ([`Wishes`]). A wish has an ID, a name and one of three words. **There is no place in it for an image, a
//! command, a setting or an address, and none may be added:** whoever takes over the control plane could then run
//! anything on the servers. Anything unknown in a message is refused.
//!
//! Both have the same [`Key`]. It's never sent. Each message comes with a [`Proof`] made with it.

mod proof;

use serde::{Deserialize, Serialize};
pub use uuid::Uuid;

pub use proof::{Answered, Key, Proof, WITHIN};

/// Where the program calls the control plane.
pub const ADDRESS: &str = "/hosting/wishes";

/// The header with the proof, in both directions.
pub const HEADER: &str = "hosting-proof";

/// The longest message, in bytes. Enough for thousands of sites.
pub const LONGEST: usize = 4 * 1024 * 1024;

/// How long the control plane waits with its answer when nothing has changed.
pub const HOLDS_FOR: std::time::Duration = std::time::Duration::from_secs(20);

/// How a site should be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Wish {
    Runs,
    Stopped,
    /// Backed up and then deleted. The program erases the backup by itself, and never before its time.
    Gone,
}

/// How a site is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    Runs,
    Stopped,
    /// Only its backup is there.
    Kept,
    /// There is nothing, also no backup.
    Nothing,
    /// What was wished didn't work. The program tries again.
    Failed,
    /// It would be one too many, so it isn't made.
    Full,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wished {
    pub id: Uuid,
    pub name: String,
    pub wish: Wish,
    /// Goes up with each change of the wish, so that nobody takes an old state for the answer to a new wish.
    pub round: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seen {
    pub id: Uuid,
    pub state: State,
    /// The round of the wish that this is about.
    pub round: i64,
    /// Where it can be reached on the same computer. Only with Docker, for developers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<About>,
}

/// What staff see about a site. Nothing is decided by it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct About {
    /// The end of the name of its image, such as `0.8.0`.
    pub version: Option<String>,
    /// When it was last copied for another place, in seconds since 1970.
    pub copied_at: Option<i64>,
    /// How many bytes that copy took.
    pub copy_bytes: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub sites: Vec<Seen>,
    /// The [`Wishes::mark`] that the program heard last. The answer waits until there is another.
    #[serde(default)]
    pub knows: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wishes {
    pub sites: Vec<Wished>,
}

impl Wishes {
    /// The same for the same wishes, and another for any other.
    #[must_use]
    pub fn mark(&self) -> String {
        let mut text = String::new();
        for site in &self.sites {
            use std::fmt::Write as _;
            let _ = writeln!(text, "{} {} {:?} {}", site.id, site.name, site.wish, site.round);
        }
        proof::fingerprint(text.as_bytes())
    }
}

/// Whether a name can be the first part of a web address. The control plane has more rules. The program checks this
/// again, because the name ends up in its templates.
#[must_use]
pub fn is_name(name: &str) -> bool {
    (1..=63).contains(&name.len())
        && name
            .bytes()
            .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-'))
        && !name.starts_with('-')
        && !name.ends_with('-')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wished(name: &str, wish: Wish, round: i64) -> Wished {
        Wished {
            id: Uuid::from_u128(1),
            name: name.into(),
            wish,
            round,
        }
    }

    #[test]
    fn a_wish_with_anything_else_in_it_is_refused() {
        let good = serde_json::to_string(&Wishes {
            sites: vec![wished("bakery", Wish::Runs, 1)],
        })
        .unwrap();
        assert!(serde_json::from_str::<Wishes>(&good).is_ok());
        for more in [
            r#""image":"evil","round""#,
            r#""command":["sh"],"round""#,
            r#""env":{},"round""#,
        ] {
            let bad = good.replace(r#""round""#, more);
            assert!(serde_json::from_str::<Wishes>(&bad).is_err(), "{bad}");
        }
        assert!(serde_json::from_str::<Wishes>(&good.replace("runs", "erased")).is_err());
    }

    #[test]
    fn any_change_gives_another_mark() {
        let mark = |sites: Vec<Wished>| Wishes { sites }.mark();
        let first = mark(vec![wished("bakery", Wish::Runs, 1)]);
        assert_eq!(first, mark(vec![wished("bakery", Wish::Runs, 1)]));
        for other in [
            wished("bakerz", Wish::Runs, 1),
            wished("bakery", Wish::Gone, 1),
            wished("bakery", Wish::Runs, 2),
        ] {
            assert_ne!(first, mark(vec![other]));
        }
        assert_ne!(first, mark(vec![]));
    }

    #[test]
    fn a_name_is_only_the_first_part_of_an_address() {
        for good in ["a", "bakery", "my-bakery-2", &"a".repeat(63)] {
            assert!(is_name(good), "{good}");
        }
        for bad in [
            "",
            "-a",
            "a-",
            "A",
            "a.b",
            "a/b",
            "a b",
            "a\n",
            "é",
            "{{x}}",
            "a\"",
            &"a".repeat(64),
        ] {
            assert!(!is_name(bad), "{bad}");
        }
    }
}
