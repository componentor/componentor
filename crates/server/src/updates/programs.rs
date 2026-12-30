//! The folder with the versions that this server keeps, and what is written down about them.
//!
//! | In `storage/programs` | What it is |
//! |---|---|
//! | `0.1.1/componentor-server` | a version, with its licenses beside it |
//! | `state.json` | which one runs, and how far an update has come |
//! | `.new-…` | a version that isn't whole yet. It's removed before the next one is made |
//! | `.own` | the program that a person started, on its way to being kept |
//! | `.keeping` | locked by whoever gives a version its name |
//! | `.lock` | locked by whoever changes `state.json` |
//! | `.serving` | shared by every starter whose site runs, and held alone by the one that changes the version |
//! | `.switching` | held by the one starter whose turn it is to change the version |
//! | `.leading` | the same, among starters that can do it while the site runs |
//! | `.started` | shared by every starter, from its first step to its last |
//! | `.preparing` | locked by the one server that downloads |
//!
//! **An older starter reads what a newer version writes, and the other way around.** So nothing in [`State`] may change
//! its name or meaning, and what is new must have a default. The same goes for `about-this-program` ([`About`]), for the
//! commands that the starter calls, and for what a version tells the starter ([`super::link`]).

use std::fs::{self, File};
use std::io::{self, ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use componentor_migrations::Release;
use componentor_releases::{PROGRAM, Trust, sha256};
use laravel::str::Uuid;
use serde::{Deserialize, Serialize};

use crate::backup::in_use::{Lock, lock_file};
use crate::backup::place::{private_file, private_folder, sync_folder};
use crate::contact::VERSION;
use crate::migrations::SITE;

/// In the site's `storage`.
pub const FOLDER: &str = "storage/programs";
const STATE: &str = "state.json";
const LOCK: &str = ".lock";
const SERVING: &str = ".serving";
const PREPARING: &str = ".preparing";
const SWITCHING: &str = ".switching";
const LEADING: &str = ".leading";
const STARTED: &str = ".started";
const NEW: &str = ".new-";
const OWN: &str = ".own";
const KEEPING: &str = ".keeping";
/// The first version that can take visitors over from another one, and leave them to the next.
const HANDS_OVER_SINCE: &str = "0.3.0";
/// How many versions are kept (record 0001, Decision 82).
pub const KEPT: usize = 3;
/// How long a version waits that something outside it stood in the way of, in seconds.
pub const PUT_OFF: i64 = 24 * 60 * 60;
/// What the program answers to [`About`], without a site.
pub const ABOUT: &str = "about-this-program";

/// The version of this program.
#[must_use]
pub fn this() -> Release {
    VERSION.parse().expect("the version of a program is a release")
}

/// What a program says about itself, for whoever wants to run it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct About {
    #[serde(with = "as_text")]
    pub version: Release,
    /// The release that last changed the database.
    #[serde(with = "as_text")]
    pub database: Release,
    /// The oldest version that can use the database as this one leaves it.
    #[serde(with = "as_text")]
    pub usable_from: Release,
    /// The oldest version that can go on answering while this one changes the database. Those before 0.3.0 don't say it.
    #[serde(default, with = "maybe_as_text", skip_serializing_if = "Option::is_none")]
    pub beside: Option<Release>,
    /// How many keys it trusts.
    pub keys: usize,
}

impl About {
    #[must_use]
    pub fn this() -> Self {
        Self {
            version: this(),
            database: SITE.last_change(),
            usable_from: SITE.usable_from(),
            beside: Some(SITE.beside()),
            keys: Trust::built_in().len(),
        }
    }
}

/// What is written down.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    /// The version of the program that a person started last. A newer one there means that somebody has installed it by
    /// hand.
    #[serde(with = "as_text")]
    pub launched: Release,
    /// The one that the site uses.
    #[serde(with = "as_text")]
    pub current: Release,
    /// Those in the folder, the one that was put there last at the end.
    #[serde(default)]
    pub versions: Vec<Kept>,
    #[serde(default)]
    pub switch: Option<Switch>,
    /// What came of the last one.
    #[serde(default)]
    pub last: Option<Last>,
    /// The last request of a person that this server has begun with, or given up.
    #[serde(default)]
    pub asked: Option<Uuid>,
    /// The version that runs hasn't proved itself yet ([`super::trial`]).
    #[serde(default)]
    pub trial: Option<Trial>,
    /// Patches that don't install themselves, because they failed here, or because somebody went back from them.
    #[serde(default)]
    pub not_by_itself: Vec<Text>,
    /// Those that could be good, and wait for a day before they install themselves again.
    #[serde(default)]
    pub later: Vec<Later>,
}

/// A version that something [outside](What::Elsewhere) it stood in the way of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Later {
    #[serde(with = "as_text")]
    pub version: Release,
    /// When, in seconds since 1970.
    pub since: i64,
}

/// A version in a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Text(#[serde(with = "as_text")] pub Release);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    #[serde(with = "as_text")]
    pub version: Release,
    /// Of the program, looked at before each start.
    pub sha256: String,
}

/// A version that was changed to, and hasn't run for long.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trial {
    /// Of the switch to it.
    pub id: Uuid,
    /// The one to go back to.
    #[serde(with = "as_text")]
    pub from: Release,
    pub by_hand: bool,
    /// Whether the database is changed back then, and whether the program copies it first.
    pub undo: bool,
    pub copies: bool,
    /// Whether the version before can take the visitors over again while this one runs.
    #[serde(default, skip_serializing_if = "is_false")]
    pub beside: bool,
    /// How long it has run, in thousandths of a second.
    #[serde(default)]
    pub ran: u64,
    /// How often it has ended by itself with an error.
    #[serde(default)]
    pub ended: u32,
}

/// From one version to another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Switch {
    pub id: Uuid,
    #[serde(with = "as_text")]
    pub from: Release,
    #[serde(with = "as_text")]
    pub to: Release,
    pub step: Step,
    /// How often it was begun.
    #[serde(default)]
    pub tries: u32,
    pub by_hand: bool,
    /// Whether the database is changed on the way.
    pub migrates: bool,
    /// Whether the database must be changed back when it fails.
    pub undo: bool,
    /// Whether changing the database has begun. Before that there is nothing to change back.
    #[serde(default)]
    pub changed: bool,
    /// A person has a copy of the database, so none is made and nobody is asked. On the way back, the one from before the
    /// switch is enough.
    #[serde(default)]
    pub copy_exists: bool,
    /// Whether the program can copy this kind of database itself.
    #[serde(default)]
    pub copies: bool,
    /// Whether the new version worked at first, and people have written since.
    #[serde(default)]
    pub after_trial: bool,
    /// The pages that the old version answered with a failure too.
    #[serde(default)]
    pub failing: Vec<String>,
    #[serde(default)]
    pub why: Option<Why>,
    /// Whether the version before goes on answering until the new one does. Never together with `undo`: the database stays
    /// as the newer one leaves it, because the older one can use it. A starter that can't do it stops the site for a moment.
    #[serde(default, skip_serializing_if = "is_false")]
    pub beside: bool,
    /// The version that must change the database back, when that is a newer one than the site uses.
    #[serde(default, with = "maybe_as_text", skip_serializing_if = "Option::is_none")]
    pub undone_by: Option<Release>,
}

#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde asks for it")]
const fn is_false(value: &bool) -> bool {
    !*value
}

impl Switch {
    /// One that nothing is known about yet but where it leads.
    #[must_use]
    pub fn between(from: Release, to: Release) -> Self {
        Self {
            id: Uuid::nil(),
            from,
            to,
            step: Step::Planned,
            tries: 0,
            by_hand: false,
            migrates: false,
            undo: false,
            changed: false,
            copy_exists: false,
            copies: false,
            after_trial: false,
            failing: Vec::new(),
            why: None,
            beside: false,
            undone_by: None,
        }
    }
}

/// The step that has begun, or is about to. A new one is written down before it begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// The site still runs, or has just stopped.
    Planned,
    Migrating,
    /// The new version runs, and nobody knows yet whether it works.
    Trying,
    /// It didn't.
    Returning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Last {
    pub id: Uuid,
    #[serde(with = "as_text")]
    pub from: Release,
    #[serde(with = "as_text")]
    pub to: Release,
    pub worked: bool,
    pub by_hand: bool,
    #[serde(default)]
    pub why: Option<Why>,
    /// Seconds since 1970.
    pub at: i64,
    /// Whether it's in the Event log.
    #[serde(default)]
    pub logged: bool,
}

impl Last {
    #[must_use]
    pub fn is_back(&self) -> bool {
        self.to < self.from
    }
}

/// Why it didn't work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Why {
    pub what: What,
    /// What a program said, for whoever looks into it. In English.
    #[serde(default)]
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    /// The files couldn't be fetched.
    Download,
    /// The disk is full.
    NoRoom,
    /// The file isn't the one that we signed.
    WrongFile,
    /// The program doesn't run here, or isn't what the list says.
    WrongProgram,
    /// The folder can't be written.
    Folder,
    /// The database couldn't be changed.
    Database,
    /// The new version ended by itself.
    Ended,
    /// It didn't answer.
    Silent,
    /// It answered with an error.
    BadAnswer,
    /// Somebody changed the program on the disk.
    Changed,
    /// It was stopped again and again.
    Interrupted,
    /// It worked at first, and then ended with an error again and again.
    Unsteady,
    /// It ended because of something outside it, such as a database that it couldn't reach. The version before could.
    Elsewhere,
    /// Somebody else can change the program, and root would run it.
    OtherUser,
    /// We have withdrawn it.
    Withdrawn,
    /// Something that this version doesn't know.
    #[serde(other)]
    Other,
}

impl What {
    pub const ALL: [Self; 16] = [
        Self::Download,
        Self::NoRoom,
        Self::WrongFile,
        Self::WrongProgram,
        Self::Folder,
        Self::Database,
        Self::Ended,
        Self::Silent,
        Self::BadAnswer,
        Self::Changed,
        Self::Interrupted,
        Self::Unsteady,
        Self::Elsewhere,
        Self::OtherUser,
        Self::Withdrawn,
        Self::Other,
    ];

    /// The end of the name of its text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Download => "download",
            Self::NoRoom => "no-room",
            Self::WrongFile => "wrong-file",
            Self::WrongProgram => "wrong-program",
            Self::Folder => "folder",
            Self::Database => "database",
            Self::Ended => "ended",
            Self::Silent => "silent",
            Self::BadAnswer => "bad-answer",
            Self::Changed => "changed",
            Self::Interrupted => "interrupted",
            Self::Unsteady => "unsteady",
            Self::Elsewhere => "elsewhere",
            Self::OtherUser => "other-user",
            Self::Withdrawn => "withdrawn",
            Self::Other => "other",
        }
    }
}

impl Why {
    pub fn new(what: What, detail: impl Into<String>) -> Self {
        Self {
            what,
            detail: detail.into(),
        }
    }

    /// A failure to write, which is mostly a full disk.
    #[must_use]
    pub fn of_disk(error: &io::Error) -> Self {
        let what = match error.kind() {
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded | ErrorKind::FileTooLarge => What::NoRoom,
            _ => What::Folder,
        };
        Self::new(what, error.to_string())
    }
}

impl State {
    /// When nothing was ever installed here.
    #[must_use]
    pub fn first() -> Self {
        Self {
            launched: this(),
            current: this(),
            versions: Vec::new(),
            switch: None,
            last: None,
            asked: None,
            trial: None,
            not_by_itself: Vec::new(),
            later: Vec::new(),
        }
    }

    /// Whether a version still waits after something outside it stood in its way. A time further ahead than that is a clock
    /// that was wrong.
    #[must_use]
    pub fn is_put_off(&self, version: Release, now: i64) -> bool {
        let mut later = self.later.iter().filter(|later| later.version == version);
        later.any(|later| later.since.abs_diff(now) < PUT_OFF.unsigned_abs())
    }

    #[must_use]
    pub fn kept(&self, version: Release) -> Option<&Kept> {
        self.versions.iter().find(|kept| kept.version == version)
    }

    /// The version to go back to: the newest of those that are older than the one that runs, and that `may` be used.
    #[must_use]
    pub fn before(&self, may: impl Fn(Release) -> bool) -> Option<Release> {
        let older = self.versions.iter().map(|kept| kept.version);
        older.filter(|version| *version < self.current && may(*version)).max()
    }

    /// Whether the site has gone from this version to another one, while this one still runs.
    #[must_use]
    pub fn is_after(&self, version: Release) -> bool {
        let both = |last: &Last| {
            let pair = [last.from, last.to];
            pair.contains(&version) && pair.contains(&self.current)
        };
        self.switch.is_none() && self.current != version && self.last.as_ref().is_some_and(both)
    }

    /// The end of a switch, whichever way it went.
    pub fn finish(&mut self, worked: bool, at: i64) {
        let Some(switch) = self.switch.take() else { return };
        self.current = if worked { switch.to } else { switch.from };
        let is_back = switch.to < switch.from;
        // Not the one that failed, and not the one that somebody just went back from.
        let avoided = match (worked, is_back) {
            (true, true) => Some(switch.from),
            (false, false) => Some(switch.to),
            _ => None,
        };
        self.later
            .retain(|later| Some(later.version) != avoided && later.version != self.current);
        let is_elsewhere = switch.why.as_ref().is_some_and(|why| why.what == What::Elsewhere);
        if let Some(version) = avoided.filter(|_| !worked && is_elsewhere) {
            self.later.push(Later { version, since: at });
        } else if let Some(avoided) = avoided.filter(|avoided| !self.not_by_itself.contains(&Text(*avoided))) {
            self.not_by_itself.push(Text(avoided));
        }
        self.trial = (worked && !is_back).then_some(Trial {
            id: switch.id,
            from: switch.from,
            by_hand: switch.by_hand,
            undo: switch.undo,
            copies: switch.copies,
            beside: switch.beside,
            ran: 0,
            ended: 0,
        });
        self.last = Some(Last {
            id: switch.id,
            from: switch.from,
            to: switch.to,
            worked,
            by_hand: switch.by_hand,
            why: switch.why.filter(|_| !worked),
            at,
            logged: false,
        });
    }
}

/// Whether a version can run beside another one.
#[must_use]
pub fn can_hand_over(version: Release) -> bool {
    version >= HANDS_OVER_SINCE.parse().expect("it's a release")
}

/// As long as this is there, only its owner starts a version here.
#[derive(Debug)]
pub struct Alone {
    // Before the turn, so that nobody can come between.
    serving: File,
    _turn: File,
}

impl Alone {
    /// The site runs again, and no other starter had it for itself meanwhile.
    pub fn serves(self) -> Option<File> {
        self.serving.lock_shared().is_ok().then_some(self.serving)
    }
}

/// The folder.
#[derive(Debug, Clone)]
pub struct Programs {
    folder: PathBuf,
    /// Those that were found whole, as they were then.
    whole: Arc<Mutex<Vec<Seen>>>,
}

/// A program with the checksum that it had, and what the system says about its file. Whoever changes a file changes the
/// last of these, and only the system can write that one.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Seen {
    kept: Kept,
    file: (u64, u64, u64),
    changed: (i64, i64),
}

impl Seen {
    #[cfg(unix)]
    fn of(kept: &Kept, program: &Path) -> Option<Self> {
        use std::os::unix::fs::MetadataExt as _;

        let about = fs::metadata(program).ok()?;
        Some(Self {
            kept: kept.clone(),
            file: (about.dev(), about.ino(), about.len()),
            changed: (about.ctime(), about.ctime_nsec()),
        })
    }

    #[cfg(not(unix))]
    fn of(_: &Kept, _: &Path) -> Option<Self> {
        None
    }
}

impl Programs {
    /// In the folder of a site.
    #[must_use]
    pub fn of(site: &Path) -> Self {
        Self {
            folder: site.join(FOLDER),
            whole: Arc::default(),
        }
    }

    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Where the program of a version is.
    #[must_use]
    pub fn program(&self, version: Release) -> PathBuf {
        self.folder.join(version.to_string()).join(PROGRAM)
    }

    /// Nothing when nothing was ever installed.
    ///
    /// # Errors
    ///
    /// Fails when it can't be read.
    pub fn read(&self) -> io::Result<Option<State>> {
        match fs::read(self.folder.join(STATE)) {
            Ok(text) => Ok(Some(serde_json::from_slice(&text)?)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Change what is written down. After a power cut, there's either the old or the new.
    ///
    /// # Errors
    ///
    /// Fails when it can't be written. Then nothing is changed.
    pub fn change<T>(&self, change: impl FnOnce(&mut State) -> T) -> io::Result<T> {
        private_folder(&self.folder)?;
        let lock = lock_file(&self.folder.join(LOCK))?;
        lock.lock()?;
        let before = self.read()?;
        let mut state = before.clone().unwrap_or_else(State::first);
        let done = change(&mut state);
        if before.as_ref() != Some(&state) {
            let new = self.folder.join(format!("{NEW}{STATE}"));
            let mut file = private_file(&new)?;
            file.set_len(0)?;
            file.write_all(&serde_json::to_vec_pretty(&state)?)?;
            file.sync_all()?;
            fs::rename(&new, self.folder.join(STATE))?;
            sync_folder(&self.folder)?;
        }
        Ok(done)
    }

    /// Whether the program of a version is there as it was put there. Reads all of it: whoever is about to run it asks this.
    #[must_use]
    pub fn is_whole(&self, state: &State, version: Release) -> bool {
        let Some(kept) = state.kept(version) else { return false };
        let found = File::open(self.program(version)).and_then(sha256);
        found.is_ok_and(|found| found == kept.sha256)
    }

    /// The same, for whoever asks again and again. All of it is only read when its file has changed since the last time.
    #[must_use]
    pub fn is_still_whole(&self, state: &State, version: Release) -> bool {
        let Some(kept) = state.kept(version) else { return false };
        let seen = Seen::of(kept, &self.program(version));
        let whole = || self.whole.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(seen) = &seen
            && whole().contains(seen)
        {
            return true;
        }
        let is_whole = self.is_whole(state, version);
        let mut whole = whole();
        whole.retain(|other| other.kept.version != version);
        whole.extend(seen.filter(|_| is_whole));
        is_whole
    }

    /// Say that a site is running, until the file is dropped. Waits while somebody changes the version. Nothing when
    /// this disk has no locks.
    ///
    /// # Errors
    ///
    /// Fails when there's no such folder and none can be made.
    pub fn serving(&self) -> io::Result<Option<File>> {
        private_folder(&self.folder)?;
        let file = lock_file(&self.folder.join(SERVING))?;
        Ok(file.lock_shared().is_ok().then_some(file))
    }

    /// Wait until it's this starter's turn to do the switch that is written down, no site here runs, and none can start.
    /// Nothing when another starter has done it meanwhile: its site runs already, and may do so for months.
    ///
    /// # Errors
    ///
    /// Fails when the disk has no locks.
    pub fn alone(&self) -> io::Result<Option<Alone>> {
        let turn = lock_file(&self.folder.join(SWITCHING))?;
        turn.lock()?;
        if self.read()?.is_none_or(|state| state.switch.is_none()) {
            return Ok(None);
        }
        let serving = lock_file(&self.folder.join(SERVING))?;
        serving.lock()?;
        Ok(Some(Alone { serving, _turn: turn }))
    }

    /// The same for finding out whether the version that has just ended is to blame. Nothing when another site here runs or
    /// the version changes: then nobody looks, and the lock stays as it was.
    ///
    /// It's done with the lock that this starter has already, because a version that is leaving may still use the database.
    /// Whoever wants that lock alone takes the turn first. So while this one has the turn, nobody can come between.
    ///
    /// # Errors
    ///
    /// Fails when the folder can't be written.
    pub fn alone_already(&self, serving: &mut Option<File>) -> io::Result<Option<Alone>> {
        let turn = lock_file(&self.folder.join(SWITCHING))?;
        if Lock::of(turn.try_lock()) != Lock::Taken {
            return Ok(None);
        }
        let Some(file) = serving.take() else { return Ok(None) };
        if Lock::of(file.try_lock()) == Lock::Taken {
            return Ok(Some(Alone {
                _turn: turn,
                serving: file,
            }));
        }
        *serving = file.lock_shared().is_ok().then_some(file);
        Ok(None)
    }

    /// Wait until no other starter changes the version while the site runs, or follows such a change.
    ///
    /// # Errors
    ///
    /// Fails when the disk has no locks.
    pub fn leading(&self) -> io::Result<File> {
        let file = lock_file(&self.folder.join(LEADING))?;
        file.lock()?;
        Ok(file)
    }

    /// The turn to change the version, while sites here run. Nothing when an older starter has it. That one waits until
    /// every site has stopped.
    ///
    /// # Errors
    ///
    /// Fails when the folder can't be written.
    pub fn turn(&self) -> io::Result<Option<File>> {
        let turn = lock_file(&self.folder.join(SWITCHING))?;
        Ok((Lock::of(turn.try_lock()) == Lock::Taken).then_some(turn))
    }

    /// Whether anything can be written at all.
    ///
    /// # Errors
    ///
    /// Fails when it can't, such as on a full disk.
    pub fn try_to_write(&self) -> io::Result<()> {
        private_folder(&self.folder)?;
        let file = self.folder.join(format!("{NEW}try-{}", std::process::id()));
        // More than what a full disk still has a place for beside a file's name.
        let written = private_file(&file).and_then(|mut new| {
            new.write_all(&[1; 64 * 1024])?;
            new.sync_all()
        });
        let _ = fs::remove_file(&file);
        written
    }

    /// Say that a starter is here, also while it changes the version, until the file is dropped.
    ///
    /// # Errors
    ///
    /// Fails when there's no such folder and none can be made, or its disk has no locks.
    pub fn started(&self) -> io::Result<File> {
        private_folder(&self.folder)?;
        let file = lock_file(&self.folder.join(STARTED))?;
        file.lock_shared()?;
        Ok(file)
    }

    /// Whether a starter is here. Nothing when nobody can know.
    #[must_use]
    pub fn is_started(&self) -> Option<bool> {
        let file = match File::open(self.folder.join(STARTED)) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Some(false),
            Err(_) => return None,
        };
        match Lock::of(file.try_lock()) {
            Lock::Taken => Some(false),
            Lock::Refused => Some(true),
            Lock::Impossible => None,
        }
    }

    /// Be the only one who puts a version there, until the file is dropped. Nothing when somebody else does.
    ///
    /// # Errors
    ///
    /// Fails when the folder can't be written, or its disk has no locks.
    pub fn preparing(&self) -> io::Result<Option<File>> {
        private_folder(&self.folder)?;
        let file = lock_file(&self.folder.join(PREPARING))?;
        match Lock::of(file.try_lock()) {
            Lock::Taken => Ok(Some(file)),
            Lock::Refused => Ok(None),
            Lock::Impossible => Err(io::Error::new(
                ErrorKind::Unsupported,
                "the disk of this folder can't lock files",
            )),
        }
    }

    /// A new folder to put a version together in, and nothing of what an earlier try left. Only for whoever is
    /// [preparing](Self::preparing).
    ///
    /// # Errors
    ///
    /// Fails when it can't be made.
    pub fn new_folder(&self) -> io::Result<PathBuf> {
        self.throw_away_new()?;
        let folder = self.folder.join(format!("{NEW}version"));
        private_folder(&folder)?;
        Ok(folder)
    }

    /// Delete what was put together and didn't become a version. It could fill the disk.
    fn throw_away_new(&self) -> io::Result<()> {
        for entry in fs::read_dir(&self.folder)? {
            let entry = entry?;
            if entry.file_name().to_string_lossy().starts_with(NEW) && entry.file_type()?.is_dir() {
                fs::remove_dir_all(entry.path())?;
            }
        }
        Ok(())
    }

    /// The same after a try that failed, unless another server has begun one.
    pub fn tidy(&self) {
        let tidied = self
            .preparing()
            .and_then(|mine| mine.map_or(Ok(()), |_mine| self.throw_away_new()));
        if let Err(error) = tidied {
            tracing::warn!(%error, "what is left of a version couldn't be deleted");
        }
    }

    /// Give a version that is whole its name, and write it down.
    ///
    /// # Errors
    ///
    /// Fails when that can't be done.
    pub fn keep(&self, version: Release, folder: &Path) -> io::Result<()> {
        let _keeping = self.keeping()?;
        self.name(version, folder)
    }

    /// Be the only one who gives a version its name. It takes a moment, so whoever comes second waits.
    fn keeping(&self) -> io::Result<File> {
        private_folder(&self.folder)?;
        let file = lock_file(&self.folder.join(KEEPING))?;
        file.lock()?;
        Ok(file)
    }

    fn name(&self, version: Release, folder: &Path) -> io::Result<()> {
        let sha256 = File::open(folder.join(PROGRAM)).and_then(sha256)?;
        sync_folder(folder)?;
        let to = self.folder.join(version.to_string());
        // Nothing uses one that isn't written down, or isn't whole.
        self.change(|state| state.versions.retain(|kept| kept.version != version))?;
        if to.symlink_metadata().is_ok() {
            fs::remove_dir_all(&to)?;
        }
        fs::rename(folder, &to)?;
        sync_folder(&self.folder)?;
        self.change(|state| state.versions.push(Kept { version, sha256 }))
    }

    /// Keep the program that runs, so that one can come back to it. A person may delete what they downloaded.
    ///
    /// # Errors
    ///
    /// Fails when it can't be copied.
    pub fn keep_this(&self) -> io::Result<()> {
        let _keeping = self.keeping()?;
        let state = self.read()?.unwrap_or_else(State::first);
        if self.is_still_whole(&state, this()) {
            return Ok(());
        }
        // Not one that whoever is preparing another version would delete.
        let folder = self.folder.join(OWN);
        if folder.symlink_metadata().is_ok() {
            fs::remove_dir_all(&folder)?;
        }
        private_folder(&folder)?;
        let copied = self.copy_this(&folder);
        if copied.is_err() {
            // The site needs the disk.
            let _ = fs::remove_dir_all(&folder);
        }
        copied
    }

    fn copy_this(&self, folder: &Path) -> io::Result<()> {
        // Read and written, and not copied by the system: a Mac would take along the mark that it came from the internet.
        let mut from = File::open(own_program()?)?;
        let mut to = private_file(&folder.join(PROGRAM))?;
        io::copy(&mut from, &mut to)?;
        #[cfg(unix)]
        to.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
        to.sync_all()?;
        self.name(this(), folder)
    }

    /// Delete the oldest versions when there are more than are kept. Never the one that runs, nor one that a switch
    /// needs.
    ///
    /// # Errors
    ///
    /// Fails when they can't be deleted.
    pub fn make_room(&self) -> io::Result<()> {
        let gone = self.change(|state| {
            let mut gone = Vec::new();
            while state.versions.len() > KEPT {
                let needed = [
                    Some(state.current),
                    state.switch.as_ref().map(|switch| switch.from),
                    state.switch.as_ref().map(|switch| switch.to),
                    state.trial.as_ref().map(|trial| trial.from),
                ];
                let oldest = state
                    .versions
                    .iter()
                    .map(|kept| kept.version)
                    .filter(|version| !needed.contains(&Some(*version)))
                    .min();
                let Some(oldest) = oldest else { break };
                state.versions.retain(|kept| kept.version != oldest);
                gone.push(oldest);
            }
            gone
        })?;
        for version in gone {
            fs::remove_dir_all(self.folder.join(version.to_string()))?;
        }
        Ok(())
    }
}

/// The file of the program that runs. On Linux it's there also after another one has taken its place on the disk.
///
/// # Errors
///
/// Fails when the system doesn't say.
pub fn own_program() -> io::Result<PathBuf> {
    if cfg!(target_os = "linux") {
        return Ok(PathBuf::from("/proc/self/exe"));
    }
    std::env::current_exe()
}

/// A version as `1.4.2`.
pub mod as_text {
    use componentor_migrations::Release;
    use serde::de::{Deserialize as _, Deserializer, Error as _};
    use serde::ser::Serializer;

    #[allow(clippy::trivially_copy_pass_by_ref, reason = "serde asks for it")]
    pub fn serialize<S: Serializer>(release: &Release, to: S) -> Result<S::Ok, S::Error> {
        to.collect_str(release)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Release, D::Error> {
        let text = String::deserialize(from)?;
        text.parse()
            .map_err(|_| D::Error::custom(format!("`{text}` isn't a version")))
    }
}

/// The same for one that may be missing.
mod maybe_as_text {
    use componentor_migrations::Release;
    use serde::de::{Deserialize as _, Deserializer, Error as _};
    use serde::ser::Serializer;

    #[allow(clippy::ref_option, reason = "serde asks for it")]
    pub fn serialize<S: Serializer>(release: &Option<Release>, to: S) -> Result<S::Ok, S::Error> {
        match release {
            Some(release) => to.collect_str(release),
            None => to.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Release>, D::Error> {
        let text = Option::<String>::deserialize(from)?;
        text.map(|text| {
            text.parse()
                .map_err(|_| D::Error::custom(format!("`{text}` isn't a version")))
        })
        .transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(text: &str) -> Release {
        text.parse().unwrap()
    }

    fn put(programs: &Programs, text: &str) {
        let folder = programs.new_folder().unwrap();
        fs::write(folder.join(PROGRAM), text).unwrap();
        programs.keep(version(text), &folder).unwrap();
    }

    fn switch(from: &str, to: &str) -> Switch {
        Switch::between(version(from), version(to))
    }

    #[test]
    fn a_version_is_kept_and_a_changed_one_is_noticed() {
        let site = tempfile::tempdir().unwrap();
        let programs = Programs::of(site.path());
        assert_eq!(programs.read().unwrap(), None);
        let _alone = programs.preparing().unwrap().unwrap();
        assert!(programs.preparing().unwrap().is_none());
        put(&programs, "0.1.1");
        let state = programs.read().unwrap().unwrap();
        assert!(programs.is_whole(&state, version("0.1.1")));
        assert!(!programs.is_whole(&state, version("0.1.2")));
        assert!(programs.is_still_whole(&state, version("0.1.1")));
        // As long, and with the time that it had.
        let program = programs.program(version("0.1.1"));
        let time = fs::metadata(&program).unwrap().modified().unwrap();
        fs::write(&program, "1.1.0").unwrap();
        File::options()
            .write(true)
            .open(&program)
            .unwrap()
            .set_modified(time)
            .unwrap();
        assert!(!programs.is_still_whole(&state, version("0.1.1")));
        assert!(!programs.is_whole(&state, version("0.1.1")));
        // Putting it there again helps.
        put(&programs, "0.1.1");
        let state = programs.read().unwrap().unwrap();
        assert!(programs.is_whole(&state, version("0.1.1")));
        assert_eq!(state.versions.len(), 1);
    }

    /// A Mac ends a program when somebody writes over its file, also one that starts a plugin just then (record 0018).
    #[test]
    fn a_version_that_comes_again_is_another_file_and_not_written_over() {
        use std::io::Read as _;
        let site = tempfile::tempdir().unwrap();
        let programs = Programs::of(site.path());
        let _alone = programs.preparing().unwrap().unwrap();
        let put = |text: &str| {
            let folder = programs.new_folder().unwrap();
            fs::write(folder.join(PROGRAM), text).unwrap();
            programs.keep(version("0.1.1"), &folder).unwrap();
        };
        put("the first");
        let program = programs.program(version("0.1.1"));
        let mut first = File::open(&program).unwrap();
        put("the second");
        let mut runs = String::new();
        first.read_to_string(&mut runs).unwrap();
        assert_eq!(runs, "the first");
        assert_eq!(fs::read_to_string(&program).unwrap(), "the second");
    }

    #[test]
    fn three_versions_stay_and_never_without_the_one_that_runs() {
        let site = tempfile::tempdir().unwrap();
        let programs = Programs::of(site.path());
        private_folder(programs.folder()).unwrap();
        for text in ["0.1.1", "0.1.2", "0.1.3", "0.1.4", "0.1.5"] {
            put(&programs, text);
        }
        programs.change(|state| state.current = version("0.1.1")).unwrap();
        programs.make_room().unwrap();
        let state = programs.read().unwrap().unwrap();
        let left: Vec<_> = state.versions.iter().map(|kept| kept.version.to_string()).collect();
        assert_eq!(left, ["0.1.1", "0.1.4", "0.1.5"]);
        assert!(!programs.program(version("0.1.2")).exists());
        assert!(programs.program(version("0.1.1")).exists());
    }

    #[test]
    fn what_failed_and_what_somebody_left_does_not_come_back_by_itself() {
        let mut state = State::first();
        state.switch = Some(switch("0.1.0", "0.1.1"));
        state.finish(false, 1);
        assert_eq!(state.current, version("0.1.0"));
        assert_eq!(state.not_by_itself, [Text(version("0.1.1"))]);
        state.switch = Some(switch("0.1.0", "0.1.2"));
        state.finish(true, 2);
        assert_eq!(state.current, version("0.1.2"));
        assert_eq!(state.not_by_itself.len(), 1);
        state.switch = Some(switch("0.1.2", "0.1.0"));
        state.finish(true, 3);
        assert_eq!(state.not_by_itself, [Text(version("0.1.1")), Text(version("0.1.2"))]);
        assert!(state.last.unwrap().is_back());
        // Nobody is on trial who has worked before.
        assert_eq!(state.trial, None);
        // Nothing to finish.
        state.last = None;
        state.finish(true, 4);
        assert_eq!(state.last, None);
    }

    /// What an older or a newer program wrote is read too.
    #[test]
    fn what_is_written_down_can_be_read_by_other_versions() {
        let old = r#"{ "launched": "0.1.0", "current": "0.1.0", "something": "new" }"#;
        let state: State = serde_json::from_str(old).unwrap();
        assert_eq!(state.versions, []);
        let why: Why = serde_json::from_str(r#"{ "what": "eaten_by_a_dog" }"#).unwrap();
        assert_eq!(why.what, What::Other);
        // If this fails, a starter that somebody downloaded long ago can't read it any more.
        let mut state = State::first();
        state.launched = version("0.1.0");
        state.current = version("0.1.0");
        state.switch = Some(switch("0.1.0", "0.1.1"));
        assert_eq!(
            serde_json::to_value(state).unwrap()["switch"],
            serde_json::json!({
                "id": "00000000-0000-0000-0000-000000000000", "from": "0.1.0", "to": "0.1.1", "step": "planned",
                "tries": 0, "by_hand": false, "migrates": false, "undo": false, "changed": false, "copy_exists": false,
                "copies": false, "after_trial": false, "failing": [], "why": null,
            })
        );
    }

    /// Whoever started before others changed the version follows them, and nobody else.
    #[test]
    fn a_version_knows_that_the_site_has_gone_on() {
        let mut state = State::first();
        assert!(!state.is_after(version("0.1.0")), "nobody has changed it");
        for (worked, current) in [(true, "0.1.1"), (false, "0.1.0")] {
            state.switch = Some(switch("0.1.0", "0.1.1"));
            assert!(!state.is_after(version("0.1.0")), "it isn't done");
            state.finish(worked, 1);
            for text in ["0.1.0", "0.1.1", "0.2.0"] {
                assert_eq!(
                    state.is_after(version(text)),
                    text != current && text != "0.2.0",
                    "{text}"
                );
            }
        }
    }

    fn a_switch() -> Switch {
        Switch::between(this(), version("90.0.0"))
    }

    fn finish(programs: &Programs) -> bool {
        programs.change(|state| state.finish(true, 0)).unwrap();
        true
    }

    #[test]
    fn who_changes_the_version_waits_for_every_site_to_stop() {
        let site = tempfile::tempdir().unwrap();
        let programs = Programs::of(site.path());
        assert_eq!(programs.is_started(), Some(false));
        let started = programs.started().unwrap();
        assert_eq!(programs.is_started(), Some(true));
        drop(started);
        let first = programs.serving().unwrap().unwrap();
        let second = programs.serving().unwrap().unwrap();
        let wait = || {
            let programs = programs.clone();
            std::thread::spawn(move || programs.alone().unwrap().is_some_and(|_alone| finish(&programs)))
        };
        assert!(programs.alone().unwrap().is_none(), "there's nothing to do");
        programs.change(|state| state.switch = Some(a_switch())).unwrap();
        let (one, two) = (wait(), wait());
        drop(first);
        assert!(!one.is_finished() && !two.is_finished());
        drop(second);
        // One does it. The other one hears that it's done, also while the first one's site runs.
        assert!(one.join().unwrap() ^ two.join().unwrap());
    }
}
