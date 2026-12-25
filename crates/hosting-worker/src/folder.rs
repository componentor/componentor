//! The program's own folder. It has one folder for each site, with what must last longer than the site itself:
//!
//! - `site.json`: its name, whether it ever answered, and since when it's only a backup.
//! - `key`: the site's own key. Without it nobody's recovery codes work after the site has come back.
//! - `backups/site.tar`: the backup.
//!
//! A site's key is made once, together with the rest, before there's anything else of the site. After that a key that
//! isn't there is a fault that somebody must look at, and never a reason to make another.
//!
//! The file `begun` says that this is the folder, and not an empty one that came in its place, as when a disk isn't there.
//! Without it nothing is read or written, because an empty folder would mean that every backup is gone. Whoever sets up a
//! new machine makes it with `componentor-hosting begin`, and nobody else does.
//!
//! The backups can fill the disk. So the file `room` takes a little of it, and is given up when something else here can't
//! be written.

use std::fs;
use std::io::{self, ErrorKind, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{Result, Site, Trouble, Uuid, While as _, log, site_key};

/// The name of a backup in the folder [`Folder::backups`].
pub const BACKUP: &str = "site.tar";

const BEGUN: &str = "begun";

const ROOM: &str = "room";
/// Enough for the cards of some thousand sites.
const ROOM_BYTES: usize = 16 << 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    pub name: String,
    /// Set when it answered for the first time. From then on it can have something that somebody wrote.
    pub has_started: bool,
    pub kept_since: Option<i64>,
    /// Only with Docker. It stays the same, because it's part of the site's address.
    pub port: Option<u16>,
}

#[derive(Debug, Clone)]
pub struct Folder {
    path: PathBuf,
}

impl Folder {
    #[must_use]
    pub const fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// The folder itself, the same however it was written in the settings.
    #[must_use]
    pub fn path(&self) -> PathBuf {
        fs::canonicalize(&self.path).unwrap_or_else(|_| self.path.clone())
    }

    fn of(&self, id: Uuid) -> PathBuf {
        self.path.join(id.to_string())
    }

    /// Where the backup of a site is. Only this part is given to the site's own program.
    #[must_use]
    pub fn backups(&self, id: Uuid) -> PathBuf {
        self.of(id).join("backups")
    }

    #[must_use]
    pub fn backup(&self, id: Uuid) -> PathBuf {
        self.backups(id).join(BACKUP)
    }

    /// Whether somebody has said that this is the folder.
    pub fn is_begun(&self) -> Result<bool> {
        self.path.join(BEGUN).try_exists().when("the program's own folder")
    }

    /// Say that this is the folder from now on. No if it was so already.
    pub fn begin_here(&self) -> Result<bool> {
        if self.is_begun()? {
            return Ok(false);
        }
        make(&self.path)?;
        self.replace(&self.path.join(BEGUN), b"")?;
        Ok(true)
    }

    fn must_be_begun(&self) -> Result<()> {
        if self.is_begun()? {
            return Ok(());
        }
        Err(Trouble(format!(
            "NOTHING IS DONE: the folder {} isn't the one that this program knows, because the file `{BEGUN}` isn't in it. Is \
             the disk there? If the folder was lost, put it back from its copy. Only on a new machine, where there has \
             never been a site, run `componentor-hosting begin`",
            self.path.display()
        )))
    }

    /// Every site that has a folder here. A card that can't be read says why.
    pub fn all(&self) -> Result<Vec<(Uuid, Result<Card>)>> {
        let doing = "the program's own folder";
        self.must_be_begun()?;
        self.keep_room();
        let mut all = Vec::new();
        for entry in fs::read_dir(&self.path).when(doing)? {
            let entry = entry.when(doing)?;
            let Some(id) = entry.file_name().to_str().and_then(|name| name.parse().ok()) else {
                continue;
            };
            if let Some(card) = self.card(id).transpose() {
                all.push((id, card));
            }
        }
        Ok(all)
    }

    /// Take the room that [`Folder::replace`] can give up.
    fn keep_room(&self) {
        let room = self.path.join(ROOM);
        if room.exists() {
            return;
        }
        // Not only zeros, which some disks store as nothing at all.
        let bytes: Vec<u8> = (0..ROOM_BYTES).map(|at| (at % 251) as u8).collect();
        if let Err(error) = write_all_of_it(&room, &bytes) {
            let _ = fs::remove_file(room.with_extension("half"));
            log(format_args!(
                "THE DISK IS NEARLY FULL. There's no room to spare for what is known about the sites: {error}"
            ));
        }
    }

    /// All of it or nothing, also when the power goes. When the disk is full, it takes the room that was kept for this.
    fn replace(&self, path: &Path, bytes: &[u8]) -> Result<()> {
        let mut written = write_all_of_it(path, bytes);
        if matches!(&written, Err(error) if is_full(error)) && fs::remove_file(self.path.join(ROOM)).is_ok() {
            log("THE DISK IS FULL. What is known about the sites is written into the room that was kept for that.");
            written = write_all_of_it(path, bytes);
        }
        written.when(format_args!("writing {}", path.display()))
    }

    pub fn card(&self, id: Uuid) -> Result<Option<Card>> {
        let doing = format!("reading what is known about {id}");
        match fs::read(self.of(id).join("site.json")) {
            Ok(text) => serde_json::from_slice(&text).map(Some).when(doing),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).when(doing),
        }
    }

    /// The card of a site that this program made.
    pub fn open(&self, id: Uuid) -> Result<Card> {
        self.card(id)?
            .ok_or_else(|| Trouble(format!("what was known about {id} is lost")))
    }

    /// The key and the card of a new site. Only for one that nothing is there of.
    pub fn begin(&self, site: &Site) -> Result<Card> {
        self.must_be_begun()?;
        make(&self.of(site.id))?;
        let path = self.of(site.id).join("key");
        // It can be there when this was stopped halfway.
        if !path.exists() {
            self.replace(&path, site_key()?.as_bytes())?;
        }
        let card = Card {
            name: site.name.clone(),
            has_started: false,
            kept_since: None,
            port: None,
        };
        self.save(site.id, &card)?;
        Ok(card)
    }

    pub fn save(&self, id: Uuid, card: &Card) -> Result<()> {
        let text = serde_json::to_vec(card).when("what is known about a site")?;
        self.replace(&self.of(id).join("site.json"), &text)
    }

    /// The site's key.
    pub fn key(&self, id: Uuid) -> Result<String> {
        fs::read_to_string(self.of(id).join("key")).when(format_args!("reading the key of {id}"))
    }

    /// An empty folder for a new backup.
    pub fn clear_backups(&self, id: Uuid) -> Result<PathBuf> {
        let folder = self.backups(id);
        remove(&folder)?;
        make(&folder)?;
        Ok(folder)
    }

    /// Forget everything about a site.
    pub fn forget(&self, id: Uuid) -> Result<()> {
        // The backup first. If this stops halfway, the card still says that there is something to do.
        remove(&self.backups(id))?;
        remove(&self.of(id))
    }
}

/// Only for ourselves.
fn make(folder: &Path) -> Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)
        .when(format_args!("making the folder {}", folder.display()))
}

fn remove(folder: &Path) -> Result<()> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            Err(error).when(format_args!("deleting the folder {}", folder.display()))
        }
        _ => Ok(()),
    }
}

fn write_all_of_it(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let half = path.with_extension("half");
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&half)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(&half, path)?;
    fs::File::open(path.parent().expect("it's in a folder"))?.sync_all()
}

fn is_full(error: &io::Error) -> bool {
    matches!(error.kind(), ErrorKind::StorageFull | ErrorKind::QuotaExceeded)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;

    fn site(number: u128) -> Site {
        Site {
            id: Uuid::from_u128(number),
            name: "bakery".into(),
        }
    }

    #[test]
    fn a_site_is_remembered_with_its_key_until_it_is_forgotten() {
        let home = tempfile::tempdir().unwrap();
        let folder = Folder::new(home.path().to_owned());
        assert!(folder.begin_here().unwrap());
        let site = site(5);
        assert_eq!(folder.all().unwrap(), []);
        folder.open(site.id).unwrap_err();
        let mut card = folder.begin(&site).unwrap();
        let key = folder.key(site.id).unwrap();
        card.kept_since = Some(7);
        folder.save(site.id, &card).unwrap();
        assert_eq!(folder.open(site.id).unwrap(), card);
        let mode = fs::metadata(home.path().join(site.id.to_string()).join("key"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        // Begun once more, as after a stop halfway.
        folder.begin(&site).unwrap();
        assert_eq!(folder.key(site.id).unwrap(), key);
        folder.save(site.id, &card).unwrap();

        fs::write(folder.clear_backups(site.id).unwrap().join(BACKUP), "x").unwrap();
        // Other folders are nobody's site.
        fs::create_dir(home.path().join("lost+found")).unwrap();
        assert_eq!(folder.all().unwrap(), [(site.id, Ok(card))]);
        folder.forget(site.id).unwrap();
        folder.forget(site.id).unwrap();
        assert_eq!(folder.all().unwrap(), []);
        assert!(!folder.backup(site.id).exists());
    }

    #[test]
    fn a_lost_key_is_never_made_again() {
        let home = tempfile::tempdir().unwrap();
        let folder = Folder::new(home.path().to_owned());
        assert!(folder.begin_here().unwrap());
        folder.begin(&site(5)).unwrap();
        fs::remove_file(home.path().join(site(5).id.to_string()).join("key")).unwrap();
        folder.key(site(5).id).unwrap_err();
        assert!(folder.open(site(5).id).is_ok());
        folder.key(site(5).id).unwrap_err();
    }

    #[test]
    fn one_card_that_cannot_be_read_hides_none_of_the_others() {
        let home = tempfile::tempdir().unwrap();
        let folder = Folder::new(home.path().to_owned());
        assert!(folder.begin_here().unwrap());
        folder.begin(&site(1)).unwrap();
        folder.begin(&site(2)).unwrap();
        fs::write(home.path().join(site(1).id.to_string()).join("site.json"), "{").unwrap();
        let mut all = folder.all().unwrap();
        all.sort_by_key(|(id, _)| *id);
        assert!(all[0].1.is_err() && all[1].1.is_ok());
    }

    #[test]
    fn some_room_is_taken_again_after_it_was_given_up() {
        let home = tempfile::tempdir().unwrap();
        let folder = Folder::new(home.path().to_owned());
        assert!(folder.begin_here().unwrap());
        let room = home.path().join(ROOM);
        for _ in 0..2 {
            folder.all().unwrap();
            assert_eq!(fs::metadata(&room).unwrap().len(), ROOM_BYTES as u64);
            fs::remove_file(&room).unwrap();
        }
        assert!(is_full(&io::Error::from_raw_os_error(28)));
    }

    #[test]
    fn an_empty_folder_is_not_taken_for_the_right_one() {
        let home = tempfile::tempdir().unwrap();
        let folder = Folder::new(home.path().to_owned());
        assert!(folder.all().unwrap_err().0.contains("componentor-hosting begin"));
        folder.begin(&site(5)).unwrap_err();
        assert_eq!(fs::read_dir(home.path()).unwrap().count(), 0);
        assert!(folder.begin_here().unwrap());
        assert!(!folder.begin_here().unwrap());
        folder.begin(&site(5)).unwrap();
        assert_eq!(folder.all().unwrap().len(), 1);
    }
}
