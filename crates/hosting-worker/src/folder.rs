//! The program's own folder. It has one folder for each site, with what must last longer than the site itself:
//!
//! - `site.json`: its name, whether it ever answered, and since when it's only a backup.
//! - `key`: the site's own key. Without it nobody's recovery codes work after the site has come back.
//! - `backups/site.tar`: the backup. Only while it's needed: when the site is deleted, or gets a new version.
//! - `restore`: a card, a key and a backup that take the place of all that, once the program gets to it.
//!
//! In `copies` are the encrypted copies that are brought to another place ([`crate::copies`]). `refused` says which image
//! didn't work on a site, and then no other site gets it.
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

use crate::copies::Copies;
use crate::{Result, Site, Trouble, Uuid, While as _, log, site_key};

/// The name of a backup in the folder [`Folder::backups`].
pub const BACKUP: &str = "site.tar";

const BEGUN: &str = "begun";

/// Has the image that didn't work.
const REFUSED: &str = "refused";

const RESTORE: &str = "restore";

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
    /// What it runs with. A new version comes with a [`Change`].
    #[serde(default)]
    pub image: Option<String>,
    /// Set while it gets a new version. Then the backup is a good one from before that.
    #[serde(default)]
    pub change: Option<Change>,
    /// When it was last copied to the folder that leaves this computer.
    #[serde(default)]
    pub backed_up_at: Option<i64>,
    /// How many bytes that copy took.
    #[serde(default)]
    pub copy_bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    /// The image from before.
    pub before: String,
    /// The new one didn't work, so it goes back. What the volume has can be anything from here on.
    pub is_back: bool,
}

#[derive(Debug, Clone)]
pub struct Folder {
    path: PathBuf,
    copies: Option<Copies>,
}

impl Folder {
    #[must_use]
    pub const fn new(path: PathBuf) -> Self {
        Self { path, copies: None }
    }

    /// The same, for a program that makes copies for another place.
    #[must_use]
    pub fn with_copies(self, copies: Copies) -> Self {
        Self {
            copies: Some(copies),
            ..self
        }
    }

    /// Where the copies are that leave this computer.
    #[must_use]
    pub fn copies(&self) -> PathBuf {
        self.path.join("copies")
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

    /// Delete what a program that was stopped left halfway. Only for the start, before anything is copied.
    pub fn sweep(&self) -> Result<()> {
        crate::copies::sweep(&self.copies())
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
            image: None,
            change: None,
            backed_up_at: None,
            copy_bytes: None,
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

    /// Encrypt the backup that is there now, for another place.
    /// Says how large it is.
    pub async fn copy(&self, id: Uuid, now: i64) -> Result<u64> {
        let Some(copies) = self.copies.clone() else {
            return Err(Trouble("there's no key for copies".into()));
        };
        let own = self.clone();
        // It's a lot of bytes, and nothing else would go on meanwhile.
        let made = tokio::task::spawn_blocking(move || copies.make(&own, id, now)).await;
        let path = made.when("making a copy")??;
        Ok(fs::metadata(path).when("looking at a copy")?.len())
    }

    /// Whether there's anything of this site here.
    pub fn has(&self, id: Uuid) -> Result<bool> {
        self.must_be_begun()?;
        self.of(id).try_exists().when("the program's own folder")
    }

    /// Put a site here that comes from somewhere else. `backup` writes its backup. If there's one with this ID, the new one
    /// waits beside it until [`Folder::take_restored`]. All of it is there or nothing.
    pub(crate) fn put_there(
        &self,
        id: Uuid,
        card: &Card,
        key: &str,
        backup: impl FnOnce(&mut fs::File) -> Result<()>,
    ) -> Result<()> {
        let half = self.path.join(format!("{id}.half"));
        remove(&half)?;
        let made = (|| {
            make(&half.join("backups"))?;
            let doing = format!("writing the copy of {id}");
            let mut file = private_file(&half.join("backups").join(BACKUP)).when(&doing)?;
            backup(&mut file)?;
            file.sync_all().when(&doing)?;
            self.replace(&half.join("key"), key.as_bytes())?;
            let card = serde_json::to_vec(card).when(&doing)?;
            self.replace(&half.join("site.json"), &card)?;
            let to = if self.has(id)? {
                remove(&self.of(id).join(RESTORE))?;
                self.of(id).join(RESTORE)
            } else {
                self.of(id)
            };
            fs::rename(&half, &to).when(&doing)?;
            sync(to.parent().expect("it's in a folder")).when(&doing)
        })();
        if made.is_err() {
            let _ = remove(&half);
        }
        made
    }

    pub fn is_to_restore(&self, id: Uuid) -> Result<bool> {
        let folder = self.of(id).join(RESTORE);
        folder
            .try_exists()
            .when(format_args!("looking for what {id} is made from"))
    }

    /// Let what [`Folder::put_there`] put beside a site take its place. After that, the backup is the site. The site must have
    /// been stopped. This can be done again after it was stopped halfway.
    pub fn take_restored(&self, id: Uuid, now: i64) -> Result<()> {
        let (doing, from) = (format!("taking the copy of {id}"), self.of(id).join(RESTORE));
        let text = fs::read(from.join("site.json")).when(&doing)?;
        let mut card: Card = serde_json::from_slice(&text).when(&doing)?;
        card.kept_since = Some(now);
        // It's a thing of this computer.
        card.port = self.card(id).ok().flatten().and_then(|card| card.port);
        let backups = self.clear_backups(id)?;
        fs::hard_link(from.join("backups").join(BACKUP), backups.join(BACKUP)).when(&doing)?;
        sync(&backups).when(&doing)?;
        let key = fs::read(from.join("key")).when(&doing)?;
        self.replace(&self.of(id).join("key"), &key)?;
        self.save(id, &card)?;
        remove(&from)
    }

    /// No other site gets this image, until somebody has looked at it.
    pub fn refuse(&self, image: &str) -> Result<()> {
        self.replace(&self.path.join(REFUSED), image.as_bytes())
    }

    /// This one site doesn't get this image, until somebody has looked at the site. The others do.
    pub fn refuse_for(&self, id: Uuid, image: &str) -> Result<()> {
        self.replace(&self.of(id).join(REFUSED), image.as_bytes())
    }

    /// Whether this image didn't work on a site.
    pub fn is_refused(&self, image: &str) -> Result<bool> {
        is_in(&self.path.join(REFUSED), image)
    }

    pub fn is_refused_for(&self, id: Uuid, image: &str) -> Result<bool> {
        is_in(&self.of(id).join(REFUSED), image)
    }

    /// Try again what was refused, also for single sites. No if there's nothing.
    pub fn go_on(&self) -> Result<bool> {
        let of_sites = self.all()?.into_iter().map(|(id, _)| self.of(id));
        let mut was_refused = false;
        for folder in of_sites.chain([self.path.clone()]) {
            match fs::remove_file(folder.join(REFUSED)) {
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                gone => {
                    gone.when("forgetting which image was refused")?;
                    was_refused = true;
                }
            }
        }
        Ok(was_refused)
    }

    /// Forget everything about a site.
    pub fn forget(&self, id: Uuid) -> Result<()> {
        if let Some(copies) = &self.copies {
            copies.forget(id)?;
        }
        // The backup first. If this stops halfway, the card still says that there is something to do.
        remove(&self.backups(id))?;
        remove(&self.of(id))
    }
}

fn is_in(file: &Path, image: &str) -> Result<bool> {
    match fs::read(file) {
        Ok(refused) => Ok(refused == image.as_bytes()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error).when("looking which image was refused"),
    }
}

/// Only for ourselves.
pub(crate) fn make(folder: &Path) -> Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)
        .when(format_args!("making the folder {}", folder.display()))
}

pub(crate) fn remove(folder: &Path) -> Result<()> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            Err(error).when(format_args!("deleting the folder {}", folder.display()))
        }
        _ => Ok(()),
    }
}

fn write_all_of_it(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let half = path.with_extension("half");
    let mut file = private_file(&half)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(&half, path)?;
    sync(path.parent().expect("it's in a folder"))
}

/// What a folder has must be there after the power goes, too.
fn sync(folder: &Path) -> io::Result<()> {
    fs::File::open(folder)?.sync_all()
}

/// A new and empty file, only for ourselves.
pub(crate) fn private_file(path: &Path) -> io::Result<fs::File> {
    fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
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
