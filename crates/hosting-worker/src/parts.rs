//! What takes several steps and is the same on a cluster and with Docker: a new version, and a copy for another place.
//!
//! Each can be stopped at any moment and done again. The card says how far it came.

use std::time::Duration;

use crate::folder::{Card, Change, Folder};
use crate::{Result, Site, log};

/// How long a site may take to answer with a new version. The image must come first, and the database may have to change.
const FOR_A_NEW_VERSION: Duration = Duration::from_secs(300);

/// The steps, each for one site.
pub(crate) trait Parts {
    fn folder(&self) -> &Folder;

    /// The image that every site should run.
    fn newest(&self) -> &str;

    /// Stop the site, and wait until nothing writes to it any more.
    async fn halt(&self, site: &Site) -> Result<()>;

    /// Back it up with the image on its card, into the program's own folder, and try that backup out. It can run meanwhile.
    async fn back_up(&self, site: &Site, card: &Card) -> Result<()>;

    /// Delete the site, and make it from its backup with the image on its card. It doesn't run yet.
    async fn put_back(&self, site: &Site, card: &Card) -> Result<()>;

    /// Run it with the image on its card, and wait until it answers.
    async fn start(&self, site: &Site, card: &Card, in_time: Duration) -> Result<()>;
}

/// Bring a site to the newest version. No if it runs with the one from before, because the new one didn't work.
pub(crate) async fn upgrade(with: &impl Parts, site: &Site) -> Result<bool> {
    let folder = with.folder();
    let mut card = folder.open(site.id)?;
    let newest = with.newest();
    let mut change = match card.change.clone() {
        Some(change) => change,
        None => {
            // Nothing is written after the backup, so going back loses nothing.
            with.halt(site).await?;
            folder.clear_backups(site.id)?;
            if let Err(trouble) = with.back_up(site, &card).await {
                // Something is wrong with this site, and nothing says that anything is wrong with the image.
                log(format_args!(
                    "{} ({}): no backup, so no new version. {trouble}",
                    site.name, site.id
                ));
                folder.refuse_for(site.id, newest)?;
                folder.clear_backups(site.id)?;
                with.start(site, &card, FOR_A_NEW_VERSION).await?;
                return Ok(false);
            }
            let before = card.image.replace(newest.to_owned());
            let change = Change {
                before: before.unwrap_or_else(|| newest.to_owned()),
                is_back: false,
            };
            card.change = Some(change.clone());
            folder.save(site.id, &card)?;
            change
        }
    };
    if !change.is_back {
        let Err(trouble) = with.start(site, &card, FOR_A_NEW_VERSION).await else {
            card.change = None;
            folder.save(site.id, &card)?;
            folder.clear_backups(site.id)?;
            return Ok(true);
        };
        let image = card.image.as_deref().unwrap_or(newest);
        log(format_args!(
            "{} ({}): doesn't work with {image}. {trouble}",
            site.name, site.id
        ));
        // Before anything else, so that no other site gets it.
        folder.refuse(image)?;
        change.is_back = true;
        card.change = Some(change.clone());
        folder.save(site.id, &card)?;
    }
    card.image = Some(change.before);
    card.change = None;
    with.put_back(site, &card).await?;
    folder.save(site.id, &card)?;
    with.start(site, &card, FOR_A_NEW_VERSION).await?;
    folder.clear_backups(site.id)?;
    Ok(false)
}

/// Make a copy for another place. The site goes on meanwhile. Of a deleted one, the backup is there already.
pub(crate) async fn copy(with: &impl Parts, site: &Site, now: i64) -> Result<()> {
    let folder = with.folder();
    let mut card = folder.open(site.id)?;
    let bytes = if card.kept_since.is_some() {
        folder.copy(site.id, now).await?
    } else {
        folder.clear_backups(site.id)?;
        let made = match with.back_up(site, &card).await {
            Ok(()) => folder.copy(site.id, now).await,
            Err(trouble) => Err(trouble),
        };
        folder.clear_backups(site.id)?;
        made?
    };
    card.backed_up_at = Some(now);
    card.copy_bytes = Some(bytes);
    folder.save(site.id, &card)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;
    use crate::folder::BACKUP;
    use crate::{Trouble, Uuid};

    /// A pretend site whose volume is a word. It breaks where a test wants it to.
    struct Pretend {
        folder: Folder,
        volume: RefCell<String>,
        runs: RefCell<Option<String>>,
        /// Stop before this step, as when the program ends there. Counts down.
        ends_in: Cell<Option<u32>>,
        /// The new image doesn't answer.
        is_bad: bool,
        cannot_back_up: bool,
    }

    impl Pretend {
        fn step(&self) -> Result<()> {
            match self.ends_in.get() {
                Some(0) => Err(Trouble("the program ended here".into())),
                left => {
                    self.ends_in.set(left.map(|left| left - 1));
                    Ok(())
                }
            }
        }
    }

    impl Parts for Pretend {
        fn folder(&self) -> &Folder {
            &self.folder
        }
        fn newest(&self) -> &'static str {
            "two"
        }
        async fn halt(&self, _: &Site) -> Result<()> {
            self.step()?;
            self.runs.replace(None);
            Ok(())
        }
        async fn back_up(&self, site: &Site, card: &Card) -> Result<()> {
            self.step()?;
            if self.cannot_back_up {
                return Err(Trouble("broken".into()));
            }
            assert_eq!(card.image.as_deref(), Some("one"));
            std::fs::write(self.folder.backup(site.id), &*self.volume.borrow()).unwrap();
            Ok(())
        }
        async fn put_back(&self, site: &Site, card: &Card) -> Result<()> {
            self.volume.replace("half".into());
            self.step()?;
            assert_eq!(card.image.as_deref(), Some("one"));
            self.volume
                .replace(std::fs::read_to_string(self.folder.backup(site.id)).unwrap());
            Ok(())
        }
        async fn start(&self, _: &Site, card: &Card, _: Duration) -> Result<()> {
            self.step()?;
            let image = card.image.clone().unwrap();
            // The program never begins with half a volume.
            assert_ne!(*self.volume.borrow(), "half");
            if image == "two" {
                self.volume.replace("changed by two".into());
                if self.is_bad {
                    return Err(Trouble("it doesn't answer".into()));
                }
            }
            self.runs.replace(Some(image));
            Ok(())
        }
    }

    fn pretend(home: &std::path::Path, is_bad: bool) -> (Pretend, Site) {
        let folder = Folder::new(home.to_owned());
        folder.begin_here().unwrap();
        let site = Site {
            id: Uuid::from_u128(1),
            name: "a".into(),
        };
        let mut card = folder.begin(&site).unwrap();
        card.image = Some("one".into());
        card.has_started = true;
        folder.save(site.id, &card).unwrap();
        let pretend = Pretend {
            folder,
            volume: RefCell::new("bread".into()),
            runs: RefCell::new(Some("one".into())),
            ends_in: Cell::new(None),
            is_bad,
            cannot_back_up: false,
        };
        (pretend, site)
    }

    /// Wherever the program is stopped, the site ends up with all it had, and with a version that works.
    #[tokio::test]
    async fn a_new_version_can_be_stopped_anywhere_and_loses_nothing() {
        for is_bad in [false, true] {
            for ends_in in 0..8 {
                let home = tempfile::tempdir().unwrap();
                let (pretend, site) = pretend(home.path(), is_bad);
                pretend.ends_in.set(Some(ends_in));
                let first = upgrade(&pretend, &site).await;
                pretend.ends_in.set(None);
                let refused = || pretend.folder.is_refused("two").unwrap();
                // It goes on as the keeper does: only with what was begun, or when the image isn't refused.
                let card = pretend.folder.open(site.id).unwrap();
                if card.change.is_some() || (first.is_err() && !refused()) {
                    let _ = upgrade(&pretend, &site).await.unwrap();
                } else if first.is_err() {
                    pretend.start(&site, &card, Duration::ZERO).await.unwrap();
                }
                let card = pretend.folder.open(site.id).unwrap();
                let (image, volume) = if refused() {
                    ("one", "bread")
                } else {
                    ("two", "changed by two")
                };
                assert_eq!(pretend.runs.borrow().as_deref(), Some(image), "{is_bad} {ends_in}");
                assert_eq!((card.image.as_deref(), card.change), (Some(image), None));
                assert_eq!(*pretend.volume.borrow(), volume);
                assert!(!is_bad || refused());
                if !refused() || first.is_ok() {
                    assert!(!pretend.folder.backup(site.id).exists());
                }
            }
        }
    }

    #[tokio::test]
    async fn without_a_good_backup_there_is_no_new_version() {
        let home = tempfile::tempdir().unwrap();
        let (mut pretend, site) = pretend(home.path(), false);
        pretend.cannot_back_up = true;
        assert_eq!(upgrade(&pretend, &site).await, Ok(false));
        assert_eq!(pretend.runs.borrow().as_deref(), Some("one"));
        assert_eq!(*pretend.volume.borrow(), "bread");
        // The other sites still get it.
        assert!(pretend.folder.is_refused_for(site.id, "two").unwrap() && !pretend.folder.is_refused("two").unwrap());
        assert!(pretend.folder.go_on().unwrap() && !pretend.folder.go_on().unwrap());
        assert!(!pretend.folder.is_refused_for(site.id, "two").unwrap());
        // Nor a copy, and then it isn't written down as one.
        copy(&pretend, &site, 5).await.unwrap_err();
        assert_eq!(pretend.folder.open(site.id).unwrap().backed_up_at, None);
        assert!(!pretend.folder.backups(site.id).join(BACKUP).exists());
    }

    #[tokio::test]
    async fn a_copy_leaves_no_backup_behind_unless_that_is_all_there_is() {
        let home = tempfile::tempdir().unwrap();
        let (mut pretend, site) = pretend(home.path(), false);
        let key = "a".repeat(64).parse().unwrap();
        let folder = Folder::new(home.path().to_owned());
        let at = folder.copies();
        pretend.folder = folder.with_copies(crate::copies::Copies::new(at.clone(), key));
        copy(&pretend, &site, 5).await.unwrap();
        let mut card = pretend.folder.open(site.id).unwrap();
        assert_eq!(card.backed_up_at, Some(5));
        assert!(!pretend.folder.backup(site.id).exists());
        card.kept_since = Some(6);
        pretend.folder.save(site.id, &card).unwrap();
        std::fs::write(pretend.folder.backup(site.id), "bread").unwrap();
        copy(&pretend, &site, 7).await.unwrap();
        assert!(pretend.folder.backup(site.id).exists());
        assert_eq!(std::fs::read_dir(&at).unwrap().count(), 2);
        // Whoever is gone for good leaves nothing here.
        pretend.folder.forget(site.id).unwrap();
        assert_eq!(std::fs::read_dir(&at).unwrap().count(), 0);
    }
}
