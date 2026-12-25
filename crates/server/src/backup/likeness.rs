//! What a site or a backup of it has, and what of it another one lacks (record 0010, decision 19).
//!
//! After its disk was lost, a site starts again as an empty one. Whatever then runs by itself, such as a backup each
//! night, must not take it for the site that was there. And a site that lost only a part must not take the place of a
//! backup that still has it. What becomes of the earlier one is up to [`earlier`](super::earlier).
//!
//! What is in the database of each is read in [`content`](super::content).

use std::collections::{HashMap, HashSet};
use std::fmt;

use componentor_core::Kind;
use componentor_core::files::{FileKey, FilePath};
use laravel::db::Connection;

use super::archive::Archive;
use super::content::{Content, Differences};
use super::stored::{self, Known, Pictures, Verdict};

/// What people would miss of a site, as far as it's needed to tell what another one lacks.
#[derive(Debug, Default)]
pub struct Likeness {
    /// The number of the site, when it's known.
    pub site: Option<String>,
    pub content: Option<Content>,
    pub pictures: HashSet<FileKey>,
    /// The files of pictures in a backup. Nothing for a site, whose files are in its storage.
    pub files: Option<HashMap<FilePath, stored::Content>>,
}

/// What makes it more than ordinary editing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lack {
    AnotherSite,
    Database,
    Entries,
    Pictures,
    SamePictures,
}

impl Likeness {
    /// Of a site, or of one that was replaced.
    pub async fn of(content: Content, db: &Connection) -> laravel::Result<Self> {
        Ok(Self {
            site: None,
            content: Some(content),
            pictures: Pictures::of(db).await?.files.into_keys().collect(),
            files: None,
        })
    }

    /// Of a backup that was read.
    pub fn of_archive(archive: &Archive, content: Option<Content>) -> Self {
        let pictures = archive.pictures.iter();
        Self {
            site: archive.about.site.clone(),
            content,
            pictures: pictures.clone().map(|picture| picture.key.clone()).collect(),
            files: Some(
                pictures
                    .map(|picture| (picture.path.clone(), picture.entry.content()))
                    .collect(),
            ),
        }
    }

    /// What `earlier` has that this one lacks altogether. The number says it most clearly, so it comes first.
    pub fn lacks_altogether(&self, earlier: &Self) -> Option<Lack> {
        if let (Some(this), Some(that)) = (&self.site, &earlier.site)
            && this != that
        {
            return Some(Lack::AnotherSite);
        }
        let mut is_this_site = false;
        match (&self.content, &earlier.content) {
            (Some(this), Some(that)) => {
                is_this_site = this.shares(that, Kind::User);
                if that.has_any(Kind::User) && !is_this_site {
                    return Some(Lack::AnotherSite);
                }
                if that.has_any(Kind::Post) && !this.has_any(Kind::Post) {
                    return Some(Lack::Entries);
                }
            }
            (None, Some(_)) => return Some(Lack::Database),
            (_, None) => {}
        }
        if earlier.pictures.is_empty() || !self.pictures.is_disjoint(&earlier.pictures) {
            return None;
        }
        // Without people to compare, a site that was emptied and used again looks like this. Its number doesn't tell,
        // because that is in a file of its own and can outlive the database.
        if self.pictures.is_empty() {
            Some(Lack::Pictures)
        } else {
            (!is_this_site).then_some(Lack::SamePictures)
        }
    }

    /// Everything that `earlier` has and this one doesn't, or has only in another version. `known` is what this one's database says about its pictures.
    pub fn lacks(&self, earlier: &Self, known: &Pictures) -> Missing {
        let mut missing = Missing::default();
        if let (Some(this), Some(that)) = (&self.content, &earlier.content) {
            missing.content = this.lacks(that);
        }
        missing.files = match (&self.files, &earlier.files) {
            (Some(this), Some(that)) => good_files(this, that, known),
            // Both are in one storage, so the files are the same as long as the site knows them.
            (_, None) => earlier.pictures.difference(&self.pictures).count(),
            (None, Some(that)) => that.len(),
        };
        missing
    }
}

/// How many good files `that` has and `this` doesn't have.
fn good_files(
    this: &HashMap<FilePath, stored::Content>,
    that: &HashMap<FilePath, stored::Content>,
    known: &Pictures,
) -> usize {
    let known: HashMap<&FilePath, &Known> = known
        .files
        .values()
        .flatten()
        .map(|known| (&known.path, known))
        .collect();
    let judge = |path: &FilePath, content| known.get(path).map_or(Verdict::Unknown, |known| known.judge(content));
    let lacks = |(path, that): &(&FilePath, &stored::Content)| match this.get(path) {
        Some(here) if here == *that => false,
        // A file never changes, so one of them is damaged. Without a checksum nobody knows which.
        Some(here) if judge(path, *here) == Verdict::Good => false,
        // Also when the site doesn't know the picture any more.
        _ => judge(path, **that) != Verdict::Damaged,
    };
    that.iter().filter(lacks).count()
}

/// How much is missing, and of what.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Missing {
    pub content: Differences,
    /// Good files of pictures.
    pub files: usize,
}

impl Missing {
    pub fn is_nothing(&self) -> bool {
        *self == Self::default()
    }

    /// After "has", such as `2 entries and 1 file of a picture that the site doesn't have, and another version of 1
    /// setting`.
    pub fn beside(&self, newer: &str) -> String {
        let files = (self.files, ("good file of a picture", "good files of pictures"));
        let gone = list(self.content.gone().chain([files]));
        let other = list(self.content.other());
        let mut parts = Vec::new();
        if !gone.is_empty() {
            parts.push(format!("{gone} that {newer} doesn't have"));
        }
        if !other.is_empty() {
            parts.push(format!("a newer or another version of {other}"));
        }
        // Whatever was changed is in the history too, so that says nothing more.
        if parts.is_empty() {
            let history = list([(self.content.history, ("change", "changes"))].into_iter());
            parts.push(format!("{history} in its history that {newer} doesn't have"));
        }
        parts.join(", and ")
    }
}

/// Such as `2 entries, 1 person and 1 picture`. Nothing of what there is none of.
fn list(all: impl Iterator<Item = (usize, (&'static str, &'static str))>) -> String {
    let all: Vec<_> = all
        .filter(|(number, _)| *number > 0)
        .map(|(number, (one, several))| format!("{number} {}", if number == 1 { one } else { several }))
        .collect();
    match all.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, before)) => format!("{} and {last}", before.join(", ")),
        None => String::new(),
    }
}

/// After "it", which is the earlier one.
impl fmt::Display for Lack {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::AnotherSite => "is from another site, or from this one before everything in it was lost",
            Self::Database => "has the whole site, and the new one has only pictures",
            Self::Entries => "has posts and pages, and the site has none now",
            Self::Pictures => "has pictures, and the site has none now",
            Self::SamePictures => "has pictures, and the site has only others now, as if it had lost everything",
        })
    }
}

#[cfg(test)]
mod tests {
    use componentor_core::Kind;

    use super::{Content, Lack, Likeness, Missing, Pictures};

    /// A site with this number that has these people and entries.
    fn site(number: Option<&str>, people: &[u128], entries: &[u128]) -> Likeness {
        let mut content = Content::default();
        for (kind, ids) in [(Kind::User, people), (Kind::Post, entries)] {
            for id in ids {
                content.add(kind, *id, 1, &["same"]);
            }
        }
        Likeness {
            site: number.map(Into::into),
            content: Some(content),
            ..Likeness::default()
        }
    }

    #[test]
    fn a_site_is_known_by_its_number_and_by_its_people() {
        let earlier = site(Some("a"), &[1, 2], &[1, 2, 3]);
        for (newer, lack) in [
            (site(Some("a"), &[1, 2], &[1, 2, 3]), None),
            (site(None, &[2, 9], &[1]), None),
            (site(Some("b"), &[1, 2], &[1, 2, 3]), Some(Lack::AnotherSite)),
            // A number outlives the database.
            (site(Some("a"), &[8, 9], &[1, 2, 3]), Some(Lack::AnotherSite)),
            (site(Some("a"), &[], &[1, 2, 3]), Some(Lack::AnotherSite)),
            (site(Some("a"), &[1, 2], &[]), Some(Lack::Entries)),
        ] {
            assert_eq!(newer.lacks_altogether(&earlier), lack, "{newer:?}");
        }
    }

    #[test]
    fn everything_that_is_missing_is_counted_and_nothing_else() {
        let earlier = site(None, &[1, 2, 3], &[1, 2, 3]);
        let lacks = |newer: &Likeness| newer.lacks(&earlier, &Pictures::default());
        assert!(lacks(&site(None, &[1, 2, 3, 4], &[1, 2, 3, 4])).is_nothing());
        let says = |newer: &Likeness| lacks(newer).beside("the site");
        assert_eq!(
            says(&site(None, &[1], &[1, 2, 3])),
            "2 people that the site doesn't have"
        );
        let mut newer = site(None, &[1, 2, 4], &[1, 9, 8, 7]);
        assert_eq!(says(&newer), "1 person and 2 entries that the site doesn't have");
        newer.content.as_mut().unwrap().add(Kind::Post, 1, 1, &["other"]);
        assert_eq!(
            says(&newer),
            "1 person and 2 entries that the site doesn't have, and a newer or another version of 1 entry"
        );
    }

    #[test]
    fn every_kind_has_a_name() {
        for kind in Kind::ALL {
            let mut earlier = site(None, &[1], &[]);
            earlier.content.as_mut().unwrap().add(kind, 2, 1, &[]);
            let missing: Missing = site(None, &[1], &[]).lacks(&earlier, &Pictures::default());
            let says = missing.beside("the site");
            assert!(
                says.starts_with("1 ") && !says.contains("in its history"),
                "{kind}: {says}"
            );
        }
    }
}
