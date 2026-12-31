//! New versions: hearing about them, installing them, and going back (record 0012).
//!
//! | Module | What it does |
//! |---|---|
//! | `source` | fetches the list and the programs |
//! | `site` | what the site has heard, what was chosen, and what somebody has asked for, in the database |
//! | `programs` | the versions on this computer, and how far a change of version has come, in a folder |
//! | `prepare` | puts a new version there, while the site runs |
//! | `trial` | when a new version has proved itself, and when it has failed |
//! | `pages` | asks a site for pages, to see whether it works |
//! | `owner` | who can change a program, before root runs it |
//! | `starter` | the small part that a person starts, which runs the chosen version and changes it |
//! | `link` | how a version and its starter talk |
//! | `elsewhere` | whether something outside a program ended it, which says nothing about the version |
//! | `commands` | `update` and `rollback` |
//!
//! **There is one way to another version,** whoever wants it: [`Updates::go`]. It puts the version in the folder, waits
//! until nobody would lose anything, writes the switch down, and tells the starter, which does the rest. Mostly this server
//! goes on until the new version has the visitors, and otherwise it stops for the starter ([`Gap`]).

mod commands;
#[cfg(unix)]
pub mod elsewhere;
#[cfg(unix)]
pub mod link;
#[cfg(unix)]
mod owner;
mod pages;
mod prepare;
pub mod programs;
pub mod site;
pub mod source;
#[cfg(unix)]
pub mod starter;
#[cfg(unix)]
mod trial;

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use componentor_accounts::audit::{self, Action, By};
use componentor_accounts::session::now;
use componentor_migrations::{Migrator, Release};
use componentor_releases::{Platform, Published, Trust, Withdrawn};
use laravel::config::config;
use laravel::container::{Inject, Registrar};
use laravel::db::{self, Driver};
use laravel::foundation::ServiceProvider;
use laravel::str::{Uuid, uuid7};
use laravel::time::{Timestamp, ToSpan as _};
use url::Url;

use crate::backup::in_use::{BACKING_UP, Lock, lock_file};
use crate::backup::place::{MIGRATING, beside, sqlite_file};
use crate::backup::stored;
use crate::config::copies::Copies;
use crate::config::updates::Updates as Settings;
use crate::contact;
use crate::media::Uploads;
use crate::media::worker::STARTING_PROGRAMS;
use crate::migrations::SITE;
use crate::people::setup;
use crate::start::folder::Called;

pub use prepare::Now;
use prepare::is_whole;
use programs::{ABOUT, About, Last, Programs, State, Step, Switch, Text, What, Why, can_hand_over, this};
use site::Heard;
use source::{Source, Web};

/// The name of the image, without its tag.
pub const IMAGE: &str = "ghcr.io/componentor/componentor";
/// How long nobody may have changed anything before a patch installs itself.
pub const QUIET_FOR: Duration = Duration::from_mins(15);
/// How long a patch waits for that. Then it installs itself as soon as nothing is being written.
pub const WAITS_FOR_QUIET: Duration = Duration::from_hours(24);
/// The same for one that fixes a security problem, or that replaces a version that was withdrawn.
pub const URGENT_WAITS: Duration = Duration::from_hours(1);
/// How long a patch may be missing before a person hears about it.
pub const STUCK_AFTER: Duration = Duration::from_hours(48);
/// How long a patch that couldn't be fetched waits, and an urgent one.
const AGAIN_AFTER: Duration = Duration::from_hours(6);
const URGENT_AGAIN_AFTER: Duration = Duration::from_hours(1);

/// What the program answers or does before there is an app: it says what it is, or it's the starter.
#[must_use]
pub fn answer(called: &Called) -> Option<ExitCode> {
    if called.arguments.first().is_some_and(|word| word == ABOUT) {
        let about = serde_json::to_string(&About::this()).expect("it's plain data");
        println!("{about}");
        return Some(ExitCode::SUCCESS);
    }
    #[cfg(unix)]
    {
        if called.command() == Some("serve") {
            link::take_sockets();
        }
        link::take_signals();
        starter::begin(called)
    }
    #[cfg(not(unix))]
    None
}

/// Where the server listens, for the starter that wants to know whether it works.
#[derive(Debug, Default)]
pub struct Listens(OnceLock<String>);

impl Listens {
    pub fn set(&self, host: &str, port: u16) {
        let host = if host.contains(':') && !host.starts_with('[') {
            format!("[{host}]")
        } else {
            host.to_owned()
        };
        let _ = self.0.set(format!("{host}:{port}"));
    }
}

/// Why this server can't change its own version. A person can.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unable {
    /// It was built without a key, so it can't tell what is ours.
    NoKey,
    /// Whoever runs the server does it for the site.
    Host,
    /// The image is replaced as a whole.
    Container,
    /// It has settings of its own, and they don't say which folder is the site's.
    NoFolder,
    /// The folder can't be written.
    NotWritable,
    /// Its disk has no locks, so two servers could get in each other's way.
    NoLocks,
    /// We build nothing for this kind of computer.
    NoBuild,
    /// Nobody waits to start the next version, as when it was built to work on Componentor.
    NoStarter,
    /// It runs as root, and others can write in the folder.
    OtherUser,
}

impl Unable {
    pub const ALL: [Self; 9] = [
        Self::NoKey,
        Self::Host,
        Self::Container,
        Self::NoFolder,
        Self::NotWritable,
        Self::NoLocks,
        Self::NoBuild,
        Self::NoStarter,
        Self::OtherUser,
    ];

    /// The end of the name of its text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NoKey => "no-key",
            Self::Host => "host",
            Self::Container => "container",
            Self::NoFolder => "no-folder",
            Self::NotWritable => "not-writable",
            Self::NoLocks => "no-locks",
            Self::NoBuild => "no-build",
            Self::NoStarter => "no-starter",
            Self::OtherUser => "other-user",
        }
    }
}

/// How this server knows about versions and changes them. Tests bring one with a source, a key and a folder of their own.
pub struct Updates {
    pub trust: Trust,
    pub source: Arc<dyn Source>,
    pub programs: Result<Programs, Unable>,
    /// Whether the server leaves the choice to the site.
    pub is_offered: bool,
    /// Whether this program may ask by itself. One that was built to work on Componentor never does.
    pub may_ask: bool,
    /// Stops the server, for the starter to go on. Nothing when there's no starter.
    pub stop: Option<fn()>,
    /// Tells the starter that another version should run, while this one goes on. Nothing with a starter from before 0.3.0.
    pub change: Option<fn()>,
    /// Whether a new program must have a signature for the Mac there. Only tests make programs without one.
    #[doc(hidden)]
    pub needs_mac_signature: bool,
    /// Another database whose locks count. Tests share one file, and would wait for each other's.
    #[doc(hidden)]
    pub locks_of: Option<PathBuf>,
    /// Where this server answers, and under which name.
    pub answers: OnceLock<(String, String)>,
    now: Mutex<Option<(Release, Now)>>,
    /// Locks that keep others from beginning something while the server stops.
    held: Mutex<Vec<File>>,
    /// One version at a time.
    busy: tokio::sync::Mutex<()>,
    /// What came of the last try, as long as it can't be written down, such as on a full disk.
    unwritten: Mutex<Option<Last>>,
    /// When a patch that couldn't be fetched is tried again.
    again_at: Mutex<Option<Timestamp>>,
}

impl std::fmt::Debug for Updates {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Updates")
            .field("source", &self.source)
            .field("programs", &self.programs)
            .finish_non_exhaustive()
    }
}

/// What the page and the AI tools show.
#[derive(Debug, Clone)]
pub struct Status {
    pub this: Release,
    pub is_offered: bool,
    pub asks: bool,
    pub patches: bool,
    pub heard_at: Option<Timestamp>,
    /// The day that the list was signed.
    pub made: Option<String>,
    /// The newest version that this one can go to.
    pub newest: Option<Published>,
    /// The patch that installs itself, if there is one.
    pub patch: Option<Release>,
    /// The version that one can go back to.
    pub before: Option<Release>,
    pub unable: Option<Unable>,
    /// Which version is being installed, and how far that has come.
    pub now: Option<(Release, Now)>,
    pub last: Option<Last>,
    /// Why nobody should use the version that runs, if that is so.
    pub withdrawn: Option<Withdrawn>,
    /// Since when the patch waits, if that is too long.
    pub stuck: Option<Timestamp>,
    /// A version that componentor.com knows, and the signed list doesn't.
    pub behind: Option<Release>,
    /// Whether going to the newest version fixes a security problem.
    pub fixes_security: bool,
    /// Whether a person must say first that there is a copy of the database, before the newest version, and before
    /// going back.
    pub needs_copy: (bool, bool),
    /// What visitors notice, of going to the newest version, and of going back.
    pub gap: (Gap, Gap),
    /// Whether the starter is from before 0.3.0, so that the site is gone for a moment each time. It never changes itself.
    pub has_old_starter: bool,
    pub back_leaves: Leaves,
}

/// What visitors notice of a change of version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gap {
    /// Nothing.
    None,
    /// Some may wait. The database changes, and only the new version says whether that can be done under this one.
    Waits,
    /// The site is gone for a few seconds.
    Gone,
}

impl Gap {
    /// The end of the name of its text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Waits => "waits",
            Self::Gone => "gone",
        }
    }
}

/// What becomes of what only the newer version has a place for, when a site goes back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leaves {
    /// There's no such thing.
    Nothing,
    /// The older version can use the database with it.
    InTheDatabase,
    /// It's put aside for a while.
    Aside,
}

impl Leaves {
    /// The end of the name of its text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Nothing => "small",
            Self::InTheDatabase => "kept",
            Self::Aside => "text",
        }
    }
}

/// How the site gets to another version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Way {
    /// While this one runs.
    beside: bool,
    changes: bool,
    undo: bool,
    undone_by: Option<Release>,
}

/// What came of trying to change the version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gone {
    /// The switch is written down, and the server stops.
    Begun,
    /// Somebody is in the middle of something, or another server prepares it.
    NotYet,
    Failed(Why),
}

impl Updates {
    #[must_use]
    pub fn new(trust: Trust, source: Arc<dyn Source>, programs: Result<Programs, Unable>) -> Self {
        Self {
            trust,
            source,
            programs,
            is_offered: true,
            may_ask: true,
            stop: None,
            change: None,
            needs_mac_signature: cfg!(target_os = "macos"),
            locks_of: None,
            answers: OnceLock::new(),
            now: Mutex::default(),
            held: Mutex::default(),
            busy: tokio::sync::Mutex::default(),
            unwritten: Mutex::default(),
            again_at: Mutex::default(),
        }
    }

    /// The one of this program, by its settings.
    fn of_this_program() -> Self {
        let called = Called::now();
        let settings = config();
        let section = settings.section::<Settings>();
        let place = if section.by_host {
            Err(Unable::Host)
        } else if called.environment.contains_key("COMPONENTOR_IN_CONTAINER") {
            Err(Unable::Container)
        } else if called.is_for_developers {
            Err(Unable::NoStarter)
        } else {
            let folder = called.place_for_programs().ok_or(Unable::NoFolder);
            folder.map(|folder| Programs::of(&folder))
        };
        #[cfg(unix)]
        let (stop, change) = (
            link::is_linked().then_some(link::stop as fn()),
            link::is_handed_over().then_some(link::say_change as fn()),
        );
        #[cfg(not(unix))]
        let (stop, change) = (None, None);
        Self {
            is_offered: section.allowed && !section.by_host,
            may_ask: !called.is_for_developers && settings.app.env.is_production(),
            stop,
            change,
            ..Self::new(Trust::built_in().clone(), Arc::new(Web(section.from.clone())), place)
        }
    }

    /// The folder, if versions can be put there.
    fn place(&self) -> Result<&Programs, Unable> {
        if let Err(Unable::Host) = self.programs {
            return Err(Unable::Host);
        }
        if self.trust.is_empty() {
            return Err(Unable::NoKey);
        }
        let programs = self.programs.as_ref().map_err(|unable| *unable)?;
        if Platform::this().is_none() {
            return Err(Unable::NoBuild);
        }
        #[cfg(unix)]
        if let Some(others) = owner::against_root(&programs.program(this())) {
            tracing::debug!(?others, "root doesn't run programs that others can change");
            return Err(Unable::OtherUser);
        }
        match programs.preparing() {
            Ok(_) => Ok(programs),
            Err(error) if error.kind() == std::io::ErrorKind::Unsupported => Err(Unable::NoLocks),
            Err(error) => {
                tracing::debug!(%error, "versions can't be kept");
                Err(Unable::NotWritable)
            }
        }
    }

    /// Whether this server can change its version by itself.
    fn unable(&self) -> Option<Unable> {
        match self.place() {
            Ok(_) if self.stop.is_none() => Some(Unable::NoStarter),
            Ok(_) => None,
            Err(unable) => Some(unable),
        }
    }

    fn now(&self) -> MutexGuard<'_, Option<(Release, Now)>> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn unwritten(&self) -> MutexGuard<'_, Option<Last>> {
        self.unwritten.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Write down that a version never came as far as being started. Kept until that is possible, so that nothing is
    /// tried again and again on a full disk.
    fn give_up(&self, programs: &Programs, to: Release, wish: Wish, why: Why) {
        *self.unwritten() = Some(Last {
            id: wish.id,
            from: this(),
            to,
            worked: false,
            by_hand: wish.by_hand,
            why: Some(why),
            at: now().as_second(),
            logged: false,
        });
        self.write_what_is_left(programs);
    }

    /// False when it still can't be written.
    fn write_what_is_left(&self, programs: &Programs) -> bool {
        let mut unwritten = self.unwritten();
        let Some(last) = unwritten.clone() else { return true };
        let written = programs.change(|state| {
            if last.by_hand {
                state.asked = Some(last.id);
            }
            state.last = Some(last);
        });
        match written {
            Ok(()) => *unwritten = None,
            Err(error) => tracing::debug!(%error, "what came of an update can't be written down yet"),
        }
        unwritten.is_none()
    }

    fn say(&self, version: Release, now: Now) {
        *self.now() = Some((version, now));
    }

    /// # Errors
    ///
    /// Fails when the database can't be read.
    pub async fn status(&self) -> laravel::Result<Status> {
        let row = site::read().await?;
        let list = row.as_ref().and_then(|row| row.list(&self.trust));
        let state = self
            .programs
            .as_ref()
            .ok()
            .and_then(|programs| programs.read().ok().flatten());
        let newest = list.as_ref().and_then(|list| list.newest_after(this())).cloned();
        let is_good = |version| list.as_ref().is_none_or(|list| list.withdrawn(version).is_none());
        let before = state.as_ref().and_then(|state| state.before(is_good));
        let up = newest
            .as_ref()
            .is_some_and(|newest| changes_database(this(), newest.version, newest.database));
        let back = match before {
            Some(before) => {
                let way = self.way_back(state.as_ref(), before).await?;
                // The button says why it can't be done.
                way.unwrap_or(Way {
                    beside: false,
                    changes: true,
                    undo: true,
                    undone_by: None,
                })
            }
            None => Way {
                beside: true,
                changes: false,
                undo: false,
                undone_by: None,
            },
        };
        let gap = |to: Option<Release>, waits: bool| match to {
            Some(to) if self.change.is_none() || !can_hand_over(to) => Gap::Gone,
            _ if waits => Gap::Waits,
            _ => Gap::None,
        };
        // Between the click and the moment when a server begins.
        let wanted = row.as_ref().and_then(|row| Some((row.asked?, row.wanted()?)));
        let given_up = self.unwritten().as_ref().map(|last| last.id);
        let is_open =
            |asked: Uuid| given_up != Some(asked) && state.as_ref().is_none_or(|state| state.asked != Some(asked));
        let waiting = wanted
            .filter(|(asked, version)| *version != this() && is_open(*asked))
            .map(|(_, version)| (version, Now::Waiting));
        let unable = self.unable();
        // It's written down, so the starter has it. The last moment is when this server answers once more, although the site
        // uses the other version already.
        let changing = state.as_ref().and_then(|state| match &state.switch {
            // It may wait for a version from before, which still sends something to somebody.
            Some(switch) if switch.beside && switch.step == Step::Planned => Some((switch.to, Now::Waiting)),
            Some(switch) => Some((switch.to, Now::Changing)),
            None => (self.change.is_some() && state.is_after(this())).then_some((state.current, Now::Changing)),
        });
        let running = *self.now();
        Ok(Status {
            gap: (
                gap(newest.as_ref().map(|newest| newest.version), up),
                gap(before, !back.beside),
            ),
            has_old_starter: self.stop.is_some() && self.change.is_none(),
            back_leaves: match back {
                Way { undo: true, .. } => Leaves::Aside,
                Way { changes: true, .. } => Leaves::InTheDatabase,
                _ => Leaves::Nothing,
            },
            needs_copy: (needs_copy(up).await?, needs_copy(back.undo).await?),
            this: this(),
            is_offered: self.is_offered,
            asks: row.as_ref().is_none_or(|row| row.asks),
            patches: row.as_ref().is_none_or(|row| row.patches),
            heard_at: row.as_ref().and_then(|row| row.heard_at),
            made: list.as_ref().map(|list| list.made.clone()),
            patch: list
                .as_ref()
                .and_then(|list| list.patch_after(this()))
                .map(|patch| patch.version)
                .filter(|patch| {
                    state
                        .as_ref()
                        .is_none_or(|state| !state.not_by_itself.contains(&Text(*patch)))
                }),
            withdrawn: list.as_ref().and_then(|list| list.withdrawn(this())).cloned(),
            stuck: row.as_ref().and_then(site::Row::patch_since).filter(is_stuck),
            behind: row.as_ref().and_then(site::Row::behind),
            fixes_security: list
                .as_ref()
                .zip(newest.as_ref())
                .is_some_and(|(list, newest)| list.fixes_security(this(), newest.version)),
            newest,
            before,
            now: changing.or(running).or(waiting).filter(|_| unable.is_none()),
            unable,
            last: self.unwritten().clone().or_else(|| state.and_then(|state| state.last)),
        })
    }

    /// A newer version that waits for a person. A patch that installs itself is none.
    async fn waits(&self) -> laravel::Result<Option<Release>> {
        let Some(short) = self.short().await? else {
            return Ok(None);
        };
        Ok(self.waiting(&short))
    }

    async fn short(&self) -> laravel::Result<Option<site::Short>> {
        if self.is_offered { site::short().await } else { Ok(None) }
    }

    fn waiting(&self, short: &site::Short) -> Option<Release> {
        let Some(newest) = short.newest() else {
            return short.behind();
        };
        let is_stuck = short.patch_since().as_ref().is_some_and(is_stuck);
        let by_itself = short.patches && !is_stuck && newest.is_same_minor(this()) && self.unable().is_none() && {
            let state = self
                .programs
                .as_ref()
                .ok()
                .and_then(|programs| programs.read().ok().flatten());
            state.is_none_or(|state| !state.not_by_itself.contains(&Text(newest)))
        };
        (!by_itself).then_some(newest)
    }

    /// The name of the text of the mark in the menu.
    ///
    /// # Errors
    ///
    /// Fails when the database can't be read.
    pub async fn mark(&self) -> laravel::Result<Option<&'static str>> {
        let Some(short) = self.short().await? else {
            return Ok(None);
        };
        if short.is_withdrawn() {
            return Ok(Some("update-withdrawn-mark"));
        }
        Ok(self.waiting(&short).map(|_| "update-waiting"))
    }

    /// Whether the menu has a mark.
    ///
    /// # Errors
    ///
    /// Fails when the database can't be read.
    pub async fn is_waiting(&self) -> laravel::Result<bool> {
        Ok(self.mark().await?.is_some())
    }

    /// The version to tell administrators about. A site that doesn't ask here may have heard it from componentor.com
    /// (record 0008, Decision 17).
    ///
    /// # Errors
    ///
    /// Fails when the database can't be read.
    pub async fn newer(&self) -> laravel::Result<Option<String>> {
        let newer = match self.waits().await? {
            Some(newer) => Some(newer),
            None if site::read().await?.is_some_and(|row| row.heard_at.is_some()) => None,
            None => contact::newer().await?,
        };
        Ok(newer.map(|newer| newer.to_string()))
    }

    /// Ask for the list now. The error is for people who read the log or run a command.
    ///
    /// # Errors
    ///
    /// Fails when the database can't be written.
    pub async fn ask(&self) -> laravel::Result<Result<(), String>> {
        // Before the list, which must have it then. Whoever publishes tells componentor.com last.
        let known = contact::newer().await?;
        let heard = self.ask_for_the_list().await?;
        site::compare(known, &self.trust).await?;
        Ok(heard)
    }

    async fn ask_for_the_list(&self) -> laravel::Result<Result<(), String>> {
        let envelope = match self.source.list().await {
            Ok(envelope) => envelope,
            Err(error) => return Ok(Err(error)),
        };
        let list = match self.trust.open(&envelope) {
            Ok(list) => list,
            Err(refused) => return Ok(Err(format!("What was sent isn't used, because {refused}."))),
        };
        Ok(match site::hear(&envelope, &list, &self.trust).await? {
            Heard::Yes => Ok(()),
            Heard::Old => Err("What was sent isn't used, because it's older than what this site has heard.".into()),
            Heard::TooHigh => Err("What was sent isn't used, because its number is far too high.".into()),
        })
    }

    /// Ask every server of the site to go to another version, up or down. They begin within seconds.
    ///
    /// # Errors
    ///
    /// Fails for someone who may not change the site's settings.
    pub async fn want(&self, by: Option<By>, version: Release, copy_exists: bool) -> laravel::Result<Uuid> {
        site::want(by, version, copy_exists).await
    }

    /// Go to another version, up or down.
    ///
    /// # Errors
    ///
    /// Fails when the database can't be read. What goes wrong with the version is [`Gone::Failed`].
    pub async fn go(&self, to: Release, wish: Wish, uploads: &Uploads) -> laravel::Result<Gone> {
        let Ok(_busy) = self.busy.try_lock() else {
            return Ok(Gone::NotYet);
        };
        let programs = match self.place() {
            Ok(programs) => programs,
            Err(unable) => return Ok(Gone::Failed(Why::new(What::Folder, unable.as_str()))),
        };
        let gone = self.try_to_go(programs, to, wish, uploads).await?;
        match &gone {
            Gone::Begun => *self.now() = None,
            // Whoever asked sees that it waits. Nobody waits for a patch that installs itself.
            Gone::NotYet if wish.by_hand => self.say(to, Now::Waiting),
            Gone::NotYet => *self.now() = None,
            Gone::Failed(why) => {
                *self.now() = None;
                tracing::warn!(
                    "Componentor {to} couldn't be installed: {} {}",
                    why.what.as_str(),
                    why.detail
                );
            }
        }
        Ok(gone)
    }

    async fn try_to_go(
        &self,
        programs: &Programs,
        to: Release,
        wish: Wish,
        uploads: &Uploads,
    ) -> laravel::Result<Gone> {
        let list = site::read().await?.and_then(|row| row.list(&self.trust));
        if let Some(withdrawn) = list.as_ref().and_then(|list| list.withdrawn(to)) {
            return Ok(Gone::Failed(Why::new(What::Withdrawn, &withdrawn.why)));
        }
        let way = if to > this() {
            let release = list.and_then(|list| list.find(to).cloned());
            let Some(release) = release.filter(|release| release.from <= this()) else {
                return Ok(Gone::Failed(Why::new(
                    What::Other,
                    "it isn't in the signed list for this version",
                )));
            };
            match self.put(programs, &release).await {
                Ok(true) => {}
                Ok(false) => return Ok(Gone::NotYet),
                Err(why) => {
                    programs.tidy();
                    return Ok(Gone::Failed(why));
                }
            }
            let changes = changes_database(this(), to, release.database);
            match self.way_up(programs, to, changes).await {
                Ok(way) => way,
                Err(why) => return Ok(Gone::Failed(why)),
            }
        } else {
            let state = match prepare::read(programs) {
                Ok(state) => state,
                Err(why) => return Ok(Gone::Failed(why)),
            };
            if !is_whole(programs, &state, to).await.unwrap_or_default() {
                return Ok(Gone::Failed(Why::new(What::Changed, "it isn't here any more")));
            }
            match self.way_back(Some(&state), to).await? {
                Ok(way) => way,
                Err(why) => return Ok(Gone::Failed(why)),
            }
        };
        let changes = if to > this() { way.changes } else { way.undo };
        if !wish.copy_exists && needs_copy(changes).await? {
            return Ok(Gone::Failed(Why::new(
                What::Database,
                "a person must say first that there is a copy of the database",
            )));
        }
        // This one too, because the site comes back to it when the other one doesn't work.
        let started = prepare::start_once(programs, [to, this()]);
        #[cfg(unix)]
        tokio::select! {
            () = started => {}
            () = link::stopping() => return Ok(Gone::NotYet),
        }
        #[cfg(not(unix))]
        started.await;
        if wish.waits && !is_quiet().await? {
            return Ok(Gone::NotYet);
        }
        self.say(to, Now::Waiting);
        let failing = match self.answers.get() {
            Some((address, host)) => pages::failing(address, host).await,
            None => Vec::new(),
        };
        // While this version goes on, they only matter to a change of the database. That takes the same locks itself, but it
        // would give up after a while instead of coming back later.
        let mut held = None;
        if !way.beside || changes {
            let _still = STARTING_PROGRAMS.read().await;
            held = hold_others(self.locks_of.as_deref())?;
            if held.is_none() {
                return Ok(Gone::NotYet);
            }
        }
        if way.beside {
            held = None;
        } else if !uploads.close() {
            return Ok(Gone::NotYet);
        }
        let switch = Switch {
            id: wish.id,
            from: this(),
            to,
            step: Step::Planned,
            tries: 0,
            by_hand: wish.by_hand,
            // Going back leaves a database that the older one can use.
            migrates: changes,
            undo: way.undo,
            changed: false,
            copy_exists: wish.copy_exists,
            copies: is_sqlite()?,
            after_trial: false,
            failing,
            why: None,
            beside: way.beside,
            undone_by: way.undone_by,
        };
        let written = programs.change(|state| {
            // Another server with this folder may have been first, or have changed it already.
            let is_first = state.switch.is_none() && !state.is_after(this());
            if is_first {
                state.current = this();
                state.switch = Some(switch);
                if wish.by_hand {
                    state.asked = Some(wish.id);
                }
            }
            is_first
        });
        let is_first = match written {
            Ok(is_first) => is_first,
            Err(error) => {
                uploads.open();
                return Ok(Gone::Failed(Why::of_disk(&error)));
            }
        };
        if way.beside {
            if !is_first {
                return Ok(Gone::NotYet);
            }
            if let Some(change) = self.change {
                change();
            }
        } else if is_first {
            self.held
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .extend(held.into_iter().flatten());
            if let Some(stop) = self.stop {
                stop();
            }
        } else {
            uploads.open();
            return Ok(Gone::NotYet);
        }
        Ok(Gone::Begun)
    }

    /// Put a version in the folder, and this one too, to come back to. False when another server is at it.
    async fn put(&self, programs: &Programs, release: &Published) -> Result<bool, Why> {
        let mine = {
            let _still = STARTING_PROGRAMS.read().await;
            programs.preparing().map_err(|error| Why::of_disk(&error))?
        };
        let Some(mine) = mine else { return Ok(false) };
        prepare::has_room(programs, release).await?;
        let (say, version) = (|now| self.say(release.version, now), release.version);
        let own = programs.clone();
        let mine = tokio::task::spawn_blocking(move || own.keep_this().map(|()| mine))
            .await
            .map_err(|error| Why::new(What::Other, error.to_string()))?
            .map_err(|error| Why::of_disk(&error))?;
        let preparing = prepare::prepare(programs, release, self, &say, mine);
        #[cfg(unix)]
        let prepared = tokio::select! {
            prepared = preparing => prepared,
            // What has come so far is fetched again the next time.
            () = link::stopping() => return Ok(false),
        };
        #[cfg(not(unix))]
        let prepared = preparing.await;
        prepared?;
        tracing::debug!("Componentor {version} is ready");
        Ok(true)
    }

    /// Only the newer version knows what the older one can use.
    async fn way_up(&self, programs: &Programs, to: Release, changes: bool) -> Result<Way, Why> {
        let can = self.change.is_some() && can_hand_over(to);
        let mut way = Way {
            beside: can && !changes,
            changes,
            undo: false,
            undone_by: None,
        };
        if changes {
            let about = prepare::about(&programs.program(to)).await?;
            way.beside = can && about.beside.is_some_and(|oldest| this() >= oldest);
            let is_sqlite = is_sqlite().map_err(|error| Why::new(What::Database, error.to_string()))?;
            // Otherwise the older one uses the database as the newer one leaves it.
            way.undo = !way.beside && (is_sqlite || this() < about.usable_from);
        }
        Ok(way)
    }

    /// The database may be of a newer version than this one, after going back from that. Then that one takes it back.
    async fn way_back(&self, state: Option<&State>, to: Release) -> laravel::Result<Result<Way, Why>> {
        let database = Migrator::new(db::default_connection()?, &SITE).release().await?;
        let (mut about, mut undone_by) = (About::this(), None);
        if let Some(database) = database.filter(|database| *database > this())
            && let Ok(programs) = &self.programs
        {
            let kept = state.and_then(|state| state.versions.iter().map(|kept| kept.version).max());
            let Some(newest) = kept.filter(|kept| *kept >= database) else {
                let detail =
                    format!("only version {database} can change the database back, and it isn't here any more");
                return Ok(Err(Why::new(What::Changed, detail)));
            };
            match prepare::about(&programs.program(newest)).await {
                Ok(said) => (about, undone_by) = (said, Some(newest)),
                Err(why) => return Ok(Err(why)),
            }
        }
        let changes = changes_database(about.version, to, about.database);
        let is_usable = to >= about.usable_from;
        let beside = self.change.is_some() && can_hand_over(to) && (!changes || is_usable);
        let undo = changes && !beside && (is_sqlite()? || !is_usable);
        Ok(Ok(Way {
            beside,
            changes,
            undo,
            undone_by: undone_by.filter(|_| undo),
        }))
    }
}

/// Who wants another version, and what they said about it.
#[derive(Debug, Clone, Copy)]
pub struct Wish {
    pub id: Uuid,
    pub by_hand: bool,
    /// Whether it waits until nobody has changed anything for a while.
    pub waits: bool,
    pub copy_exists: bool,
}

/// Whether a patch has waited so long that a person should know.
fn is_stuck(since: &Timestamp) -> bool {
    *since + STUCK_AFTER <= now()
}

/// Whether the database differs between two versions, when `last` is the release that last changed it for the newer one.
fn changes_database(from: Release, to: Release, last: Release) -> bool {
    last > from.min(to)
}

fn is_sqlite() -> laravel::Result<bool> {
    Ok(db::default_connection()?.driver() == Driver::Sqlite)
}

/// Whether a person must say first that there is a copy (record 0010, Decision 15).
async fn needs_copy(changes: bool) -> laravel::Result<bool> {
    let settings = config();
    if !changes || is_sqlite()? || !settings.app.env.is_production() || settings.section::<Copies>().exist {
        return Ok(false);
    }
    stored::has_content(&db::default_connection()?).await
}

/// Whether nobody has changed anything for a while.
async fn is_quiet() -> laravel::Result<bool> {
    let last = site::last_change().await?;
    Ok(last.is_none_or(|last| last + QUIET_FOR <= now()))
}

/// Keep backups and changes of the database from beginning. Nothing when one is under way. With another database than
/// SQLite, those are other programs' work, or nobody can know.
fn hold_others(another: Option<&Path>) -> laravel::Result<Option<Vec<File>>> {
    let database = match another {
        Some(another) => Some(another.to_owned()),
        None => sqlite_file(&db::default_connection()?),
    };
    let Some(database) = database else {
        return Ok(Some(Vec::new()));
    };
    let mut held = Vec::new();
    for name in [BACKING_UP, MIGRATING] {
        let file = lock_file(&beside(&database, name))?;
        if Lock::of(file.try_lock()) == Lock::Refused {
            return Ok(None);
        }
        held.push(file);
    }
    Ok(Some(held))
}

/// Do what somebody asked for, and write down what came of it.
pub async fn follow(updates: Inject<Updates>, uploads: Inject<Uploads>) -> laravel::Result<()> {
    let Ok(programs) = &updates.programs else {
        return Ok(());
    };
    if !updates.write_what_is_left(programs) {
        return Ok(());
    }
    let state = programs.read()?.unwrap_or_else(State::first);
    if let Some(last) = state.last.as_ref().filter(|last| !last.logged) {
        write_down(programs, last).await?;
    }
    let Some(stop) = updates.stop else { return Ok(()) };
    #[cfg(unix)]
    if link::is_leaving() {
        return Ok(());
    }
    let is_beside = state.switch.as_ref().is_some_and(|switch| switch.beside);
    if let Some(change) = updates.change.filter(|_| is_beside || state.is_after(this())) {
        if !is_beside {
            // The other version needs the database too. While this one can't reach it, there's no use in trying.
            site::read().await?;
        }
        change();
        return Ok(());
    }
    if let Some(switch) = &state.switch {
        // Another server with this folder waits for this one. The version that is being tried goes on.
        #[cfg(unix)]
        if link::left() == Some(switch.id) {
            // The starter couldn't write that it came to nothing.
            let why = Why::new(What::NoRoom, "");
            let at = now().as_second();
            let written = programs.change(|state| {
                if let Some(switch) = state.switch.as_mut() {
                    switch.why.get_or_insert(why);
                }
                state.finish(false, at);
            });
            if let Err(error) = written {
                tracing::debug!(%error, "what came of an update can't be written down yet");
            }
            return Ok(());
        }
        if matches!(switch.step, Step::Planned | Step::Returning) {
            stop();
        }
        return Ok(());
    }
    let Some(row) = site::read().await? else { return Ok(()) };
    let (Some(id), Some(version)) = (row.asked, row.wanted()) else {
        return Ok(());
    };
    if state.asked == Some(id) {
        return Ok(());
    }
    if version == this() {
        programs.change(|state| state.asked = Some(id))?;
        return Ok(());
    }
    let wish = Wish {
        id,
        by_hand: true,
        waits: false,
        copy_exists: row.copy_exists,
    };
    if let Gone::Failed(why) = updates.go(version, wish, &uploads).await? {
        updates.give_up(programs, version, wish, why);
    }
    Ok(())
}

/// Put what came of the last switch in the Event log.
async fn write_down(programs: &Programs, last: &Last) -> laravel::Result<()> {
    let action = match (last.worked, last.is_back()) {
        (true, false) => Action::Updated,
        (true, true) => Action::WentBack,
        (false, false) => Action::UpdateFailed,
        (false, true) => Action::GoingBackFailed,
    };
    // First that it's written, so that two servers with one folder don't both do it.
    let id = last.id;
    let is_ours = programs.change(|state| match &mut state.last {
        Some(last) if last.id == id && !last.logged => {
            last.logged = true;
            true
        }
        _ => false,
    })?;
    if is_ours {
        audit::record_by_app_with(Uuid::nil(), action, &last.to.to_string()).await?;
    }
    Ok(())
}

/// Ask when it's time.
pub async fn ask_if_due(updates: Inject<Updates>) -> laravel::Result<()> {
    if !updates.may_ask || !updates.is_offered || updates.trust.is_empty() || !setup::is_done().await? {
        return Ok(());
    }
    if site::take_turn().await?
        && let Err(error) = updates.ask().await?
    {
        tracing::info!("Couldn't hear about new versions: {error}");
    }
    Ok(())
}

/// Install a patch at a quiet time.
pub async fn install_patch(updates: Inject<Updates>, uploads: Inject<Uploads>) -> laravel::Result<()> {
    if !updates.is_offered || updates.unable().is_some() {
        return Ok(());
    }
    let Ok(programs) = &updates.programs else {
        return Ok(());
    };
    let Some(row) = site::read().await?.filter(|row| row.asks && row.patches) else {
        return Ok(());
    };
    let state = programs.read()?.unwrap_or_else(State::first);
    #[cfg(unix)]
    if link::is_leaving() || state.is_after(this()) {
        return Ok(());
    }
    let list = row.list(&updates.trust);
    let Some(patch) = list.as_ref().and_then(|list| list.patch_after(this())) else {
        return Ok(());
    };
    let since = site::there_is_a_patch(&row).await?;
    let is_urgent = list
        .as_ref()
        .is_some_and(|list| list.withdrawn(this()).is_some() || list.fixes_security(this(), patch.version));
    let (waits_for_quiet, again_after) = if is_urgent {
        (URGENT_WAITS, URGENT_AGAIN_AFTER)
    } else {
        (WAITS_FOR_QUIET, AGAIN_AFTER)
    };
    let is_later = || {
        if updates.unwritten().is_some() {
            return true;
        }
        let again_at = *updates.again_at.lock().unwrap_or_else(PoisonError::into_inner);
        // Further ahead than that is a clock that was wrong.
        again_at.is_some_and(|again_at| again_at > now() && again_at <= now() + again_after)
    };
    let is_put_off = state.is_put_off(patch.version, now().as_second());
    if state.switch.is_some() || state.not_by_itself.contains(&Text(patch.version)) || is_put_off || is_later() {
        return Ok(());
    }
    let wish = Wish {
        id: uuid7(),
        by_hand: false,
        waits: now() < since + waits_for_quiet,
        copy_exists: false,
    };
    if let Gone::Failed(why) = updates.go(patch.version, wish, &uploads).await? {
        *updates.again_at.lock().unwrap_or_else(PoisonError::into_inner) = Some(now() + again_after);
        // The same trouble again is no news.
        let is_known = state.last.as_ref().is_some_and(|last| {
            !last.worked && last.to == patch.version && last.why.as_ref().map(|why| why.what) == Some(why.what)
        });
        if !is_known {
            updates.give_up(programs, patch.version, wish, why);
        }
    }
    Ok(())
}

#[cfg(unix)]
async fn say_listening(listens: Inject<Listens>, updates: Inject<Updates>) {
    if let Some(address) = listens.0.get() {
        if !link::is_handed_over() {
            link::say_listening(address, &name());
        }
        let _ = updates.answers.set((address.clone(), name()));
    }
}

/// The name that visitors know this site by, with its port if it has one.
#[cfg(unix)]
#[must_use]
pub fn name() -> String {
    let url = Url::parse(&config().app.url).ok();
    let name = url.and_then(|url| {
        let host = url.host_str()?.to_owned();
        Some(url.port().map_or_else(|| host.clone(), |port| format!("{host}:{port}")))
    });
    name.unwrap_or_else(|| "localhost".to_owned())
}

#[derive(Debug)]
pub struct UpdatesServiceProvider;

impl ServiceProvider for UpdatesServiceProvider {
    fn register(&self, app: &mut Registrar) {
        app.instance(Listens::default());
        app.singleton(async |_| Ok(Updates::of_this_program()));
        app.commands().add::<commands::Update>().add::<commands::Rollback>();
        let ticks = app.ticks();
        // Ticks begin when the server listens.
        #[cfg(unix)]
        ticks
            .every(24.hours(), say_listening)
            .name("updates:say-listening")
            .immediately()
            .when(|host| host.is_server());
        ticks
            .every(3.seconds(), follow)
            .name("updates:follow")
            .immediately()
            .when(|host| host.is_server());
        ticks
            .every(1.minute(), ask_if_due)
            .name("updates:ask")
            .when(|host| host.is_server());
        ticks
            .every(1.minute(), install_patch)
            .name("updates:install-patch")
            .when(|host| host.is_server());
    }
}

#[cfg(test)]
mod tests {
    use super::changes_database;

    #[test]
    fn only_what_lies_between_two_versions_changes_the_database() {
        let changes = |from: &str, to: &str, last: &str| {
            changes_database(from.parse().unwrap(), to.parse().unwrap(), last.parse().unwrap())
        };
        assert!(!changes("0.1.0", "0.1.5", "0.1.0"));
        assert!(changes("0.1.5", "0.2.0", "0.2.0"));
        assert!(!changes("0.1.5", "0.2.0", "0.1.0"));
        assert!(changes("0.2.1", "0.1.5", "0.2.0"));
        assert!(!changes("0.2.1", "0.2.0", "0.2.0"));
    }
}
