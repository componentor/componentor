//! The small part that a person starts, which runs the version that the site uses (record 0012, Decision 10).
//!
//! It isn't updated with the rest, so it does as little as it can. It never opens the database and never asks anybody on
//! the internet. It reads `state.json`, starts a program, waits for it, and starts another one.
//!
//! **Nearly every switch happens while the site runs.** The version says that another one is written down. The starter
//! changes the database if that is needed, starts the new one beside the old one, and asks it for pages where no visitor
//! comes. When it answers, it takes the visitors over, on the same socket. The old one finishes what it has begun. When it
//! doesn't, it's ended, and nobody has noticed ([`Starter::change`]). All the while the starter watches the version that
//! serves, and starts it again if it ends.
//!
//! **The others need the site to stop,** because the two versions can't use the same database, or one of them is from
//! before 0.3.0 ([`Starter::switch`]):
//!
//! ```text
//!            start ──► a switch is written down? ──no──► run the current version ──► it ends
//!                            │ yes                              ▲                        │
//!                            ▼                                  │      a switch is written down? ──no──► end too
//!            wait until every site here has stopped             │                        │ yes
//!                            ▼                                  │                        ▼
//!            Migrating ──► Trying ──► it answers: done ─────────┤                 (as on the left)
//!                 └───────────┴─────► Returning: the old one ───┘
//! ```
//!
//! Each arrow is written down before it's followed, so whoever starts next goes on from there. A new version that works is
//! on trial for a while yet ([`super::trial`]), and is started again when it ends with an error. When it ends because of
//! something outside it, the starter looks whether the version before could work now, and goes back only then.
//!
//! **Only `serve` chooses a version.** Every other command is handed to the one that the site uses, and changes nothing
//! about that. **Before each run of a kept program,** it's read and compared with its checksum, and root looks at who else
//! can change it ([`super::owner`]).

use std::convert::Infallible;
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, BorrowedFd, OwnedFd};
use std::os::unix::net::UnixStream as StdStream;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{ExitCode, Stdio};
use std::sync::Arc;
use std::time::Duration;

use componentor_migrations::Release;
use futures_util::future::select_all;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use nix::sys::signal::killpg;
use nix::unistd::Pid;
use rustix::io::{FdFlags, fcntl_setfd};
use rustix::net::{AddressFamily, SocketType, socket};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::process::{Child, ChildStderr, Command};
use tokio::signal::unix::{Signal, SignalKind, signal};
use tokio::sync::oneshot;
use tokio::time::{Instant, sleep_until, timeout, timeout_at};

use super::link::{
    CHANGE, HANDED, LEAVE, LEFT, LINKED, LISTENING, NOT_ITS_FAULT, OPEN, SOCKETS, STOP, end_with_this, shielded,
    started,
};
use super::owner;
use super::pages;
use super::programs::{Programs, State, Step, Switch, Trial, What, Why, can_hand_over, own_program, this};
use super::trial::Counting;
use crate::start::folder::Called;

/// How often an interrupted switch is begun before it's given up.
const TRIES: u32 = 3;
/// How long a new version has until it listens. Its database is ready by then.
const TO_LISTEN: Duration = Duration::from_mins(2);
/// How long a version that doesn't work has to stop. The framework gives what is in progress 30 seconds.
const TO_STOP: Duration = Duration::from_secs(40);
/// How long a version that another one has taken the visitors from has for what it's still doing. A visitor on a slow line
/// gets 100 MB in that time with 28 KB a second. It ends for good then, because nobody should have to wait for more before
/// the next change, and an old version may have a mistake that the new one fixes.
const TO_LEAVE: Duration = Duration::from_hours(1);
/// How many such versions a person's next change may add another one to. Each needs memory.
const MOST_LEAVING: usize = 1;
/// How long a site that ends again and again while its version changes stays away before it's started once more. Not at all
/// the first time, then this, and twice as long each time, up to the longest.
const FIRST_PAUSE: Duration = Duration::from_secs(1);
const LONGEST_PAUSE: Duration = Duration::from_mins(1);
/// After running for this long, the next time is the first again.
const STEADY: Duration = Duration::from_mins(1);
/// How long a server that couldn't follow the others waits before it tries again, at first and at most.
const FIRST_WAIT: Duration = Duration::from_secs(5);
const LONGEST_WAIT: Duration = Duration::from_mins(5);
/// How much of what a program says is kept when it fails.
const LINES: usize = 12;

/// Do what this program was started for, if it's the starter's to do. Nothing when it should go on as usual.
#[must_use]
pub fn begin(called: &Called) -> Option<ExitCode> {
    if std::env::var_os(LINKED).is_some() || std::env::var_os(HANDED).is_some() {
        return None;
    }
    let programs = Programs::of(&called.place_for_programs()?);
    // Whoever asks for the version means the one that the site uses.
    let asks = matches!(called.arguments.first().map(String::as_str), Some("--version" | "-V"));
    if asks || called.command()? != "serve" {
        return hand_over(&programs, asks);
    }
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
    let code = match runtime {
        Ok(runtime) => runtime.block_on(async {
            match Starter::new(programs) {
                Ok(mut starter) => starter.run().await,
                Err(error) => {
                    eprintln!("Couldn't start: {error}");
                    1
                }
            }
        }),
        Err(error) => {
            eprintln!("Couldn't start: {error}");
            1
        }
    };
    Some(ExitCode::from(code))
}

/// Become the version that the site uses, for every command but `serve`. It changes nothing about which one that is.
fn hand_over(programs: &Programs, only_asks: bool) -> Option<ExitCode> {
    let state = state(programs)?;
    if state.current == this() || (only_asks && is_new_here(programs, &state)) {
        return None;
    }
    let program = match kept(programs, &state, state.current) {
        Ok(program) => program,
        Err(why) if only_asks || why.what != What::OtherUser => {
            eprintln!("{} This is version {} instead.", why.detail, this());
            return None;
        }
        Err(why) => {
            eprintln!("{}", why.detail);
            return Some(ExitCode::FAILURE);
        }
    };
    let error = std::process::Command::new(&program)
        .args(std::env::args_os().skip(1))
        .env(HANDED, started())
        .exec();
    eprintln!("Couldn't run `{}`: {error}", program.display());
    Some(ExitCode::FAILURE)
}

fn state(programs: &Programs) -> Option<State> {
    match programs.read() {
        Ok(state) => state,
        Err(error) => {
            eprintln!(
                "`{}` can't be read, so this is version {}: {error}",
                programs.folder().display(),
                this()
            );
            None
        }
    }
}

/// Whether somebody has downloaded this program and never started the site with it. One in the folder is there because
/// of an update, and whoever starts it by hand hasn't chosen it.
fn is_new_here(programs: &Programs, state: &State) -> bool {
    state.launched != this() && !started().starts_with(programs.folder())
}

/// The program of a version in the folder, if it's safe to run now: it's the one that was put there, and nobody else than
/// the user who runs it can change it. The error says it for a person.
fn kept(programs: &Programs, state: &State, version: Release) -> Result<PathBuf, Why> {
    let program = programs.program(version);
    if let Some(others) = owner::against_root(&program) {
        return Err(Why::new(What::OtherUser, others.say(&started())));
    }
    if programs.is_whole(state, version) {
        return Ok(program);
    }
    let detail = format!(
        "The site uses version {version}, but `{}` is missing or was changed. Download {version} if the site needs it.",
        program.display()
    );
    Err(Why::new(What::Changed, detail))
}

/// The program of a version, looked at just now.
fn program_of(programs: &Programs, version: Release) -> Result<PathBuf, Why> {
    if version == this() {
        return own_program().map_err(|error| Why::of_disk(&error));
    }
    let state = programs.read().ok().flatten().unwrap_or_else(State::first);
    kept(programs, &state, version)
}

/// The newest program that is kept here, if it's newer than this one and knows the changes of this release.
#[must_use]
pub fn newer_for(database: Release) -> Option<PathBuf> {
    let programs = Programs::of(&Called::now().place_for_programs()?);
    let state = programs.read().ok()??;
    let newest = state.versions.iter().map(|kept| kept.version).max()?;
    if database <= this() || newest < database {
        return None;
    }
    kept(&programs, &state, newest).ok()
}

/// The program that runs the site from now on. Somebody who downloaded a newer one and starts the site with it has chosen
/// that. It's copied into the folder first, so that the site has it whatever becomes of the download.
fn chosen(programs: &Programs) -> io::Result<(PathBuf, Release)> {
    let own = || own_program().map(|program| (program, this()));
    let Some(state) = state(programs) else {
        return own();
    };
    let mut current = state.current;
    if is_new_here(programs, &state) {
        let is_newer = this() > current && state.switch.is_none();
        let written = match owner::against_root(&programs.program(this())) {
            Some(others) => Err(io::Error::other(others.say(&started()))),
            None if is_newer => programs.keep_this(),
            None => Ok(()),
        };
        let written = written.and_then(|()| {
            programs.change(|state| {
                state.launched = this();
                if is_newer {
                    state.current = this();
                    // A person chose it.
                    state.trial = None;
                }
            })
        });
        if let Err(error) = written {
            // It's tried again at the next start.
            eprintln!(
                "Version {} can't be kept in `{}`: {error}",
                this(),
                programs.folder().display()
            );
        } else if is_newer && let Err(error) = programs.make_room() {
            // Whoever always downloads the new version never comes to where an update does this.
            eprintln!("An old version couldn't be deleted: {error}");
        }
        if is_newer {
            current = this();
        }
    }
    if current == this() {
        return own();
    }
    match kept(programs, &state, current) {
        Ok(program) => Ok((program, current)),
        Err(why) if why.what == What::OtherUser => Err(io::Error::other(why.detail)),
        Err(why) => {
            eprintln!("{} This is version {} instead.", why.detail, this());
            own()
        }
    }
}

struct Starter {
    programs: Programs,
    stop: Stop,
    /// Where visitors come. Every version that can gets the same ones, so whoever comes while none answers waits.
    sockets: Option<Arc<Sockets>>,
    /// Versions that another one has taken the visitors from. They finish what they have begun.
    leaving: Vec<Running>,
    /// Held while the site runs. Nobody who needs all sites to stop changes the version meanwhile.
    serving: Option<File>,
    /// A switch that came to nothing and couldn't be written down as that, such as on a full disk.
    undone: Option<Uuid>,
    /// Why it came to nothing, until that can be written down.
    undone_because: Option<Why>,
    /// A switch that this starter does after the site has stopped, although it was meant to go on.
    alone_for: Option<Uuid>,
    /// A switch during which the site ended, and was started again so that it can still go on meanwhile.
    begun_again_for: Option<Uuid>,
    /// The switch of another starter that this one couldn't follow, and when it tries again.
    not_followed: Option<NotFollowed>,
    restarts: Restarts,
}

struct NotFollowed {
    switch: Uuid,
    /// How long it waited the last time.
    waited: Duration,
    since: Instant,
}

/// One for IPv4, and one for IPv6 if this computer has it. A version gives one of them its address.
struct Sockets(Vec<OwnedFd>);

impl Sockets {
    fn open() -> io::Result<Self> {
        let open = |family| {
            let socket = socket(family, SocketType::STREAM, None)?;
            fcntl_setfd(&socket, FdFlags::CLOEXEC)?;
            Ok::<_, io::Error>(socket)
        };
        let first = open(AddressFamily::INET)?;
        Ok(Self([first].into_iter().chain(open(AddressFamily::INET6)).collect()))
    }

    /// Give them to a program that is about to start.
    fn give(&self, command: &mut Command) {
        let numbers: Vec<_> = self.0.iter().map(AsRawFd::as_raw_fd).collect();
        let said: Vec<_> = numbers.iter().map(ToString::to_string).collect();
        command.env(SOCKETS, said.join(" "));
        let keep = move || {
            for number in &numbers {
                // SAFETY: the starter holds it for as long as this takes.
                fcntl_setfd(unsafe { BorrowedFd::borrow_raw(*number) }, FdFlags::empty())?;
            }
            Ok(())
        };
        // SAFETY: only a call that is allowed between the start of a program and its own code.
        unsafe {
            command.pre_exec(keep);
        }
    }
}

/// Ctrl+C, and what systemd and launchd send.
struct Stop {
    interrupt: Signal,
    terminate: Signal,
    /// It was asked before.
    asked: bool,
}

impl Stop {
    async fn wait(&mut self) {
        if !self.asked {
            tokio::select! {
                _ = self.interrupt.recv() => {}
                _ = self.terminate.recv() => {}
            }
            self.asked = true;
        }
    }
}

/// A version that runs, with the site or for one command.
struct Running {
    version: Release,
    child: Child,
    from: Lines,
    to: OwnedWriteHalf,
    /// It can be asked for pages.
    listens: bool,
    /// It waits for a word before it takes visitors, and can leave them to another one.
    hands_over: bool,
    /// It has ended, and its trial knows that.
    is_counted: bool,
    /// Since another one has the visitors: when it has to be gone, and whether it was told so.
    leaves_by: Option<(Instant, bool)>,
}

type Lines = tokio::io::Lines<BufReader<OwnedReadHalf>>;

/// What a version says.
enum Said {
    /// It can be asked for pages at this address, by this name.
    Listens(String, String),
    /// Another version should run.
    Change,
}

/// Why the starter has something to do.
enum Happened {
    /// The version says that another one should run.
    Change,
    Ended {
        code: u8,
        /// It was on trial, and is started again, or the one before is.
        goes_on: bool,
    },
}

/// What becomes of the site after a change that it went on during.
enum Next {
    /// It goes on.
    Stays,
    /// It stops, because the change needs that.
    Leaves,
    /// This one takes the visitors.
    Takes(Box<Running>),
}

enum Outcome {
    Works(Box<Running>),
    Failed(Why),
    /// Somebody stopped the starter.
    Stopped,
    /// Somebody cut off the change of the database.
    Interrupted,
}

/// What the site does after a switch.
enum After {
    /// The version that was tried works, and runs.
    Runs(Box<Running>),
    /// The one that is written down starts.
    Starts,
    /// Nothing can go on now. The next start does it.
    Ends(u8),
}

/// Why a command didn't work, with the last that it said.
enum Cut {
    Failed(String),
    /// Because of something outside it.
    Elsewhere(String),
    /// Somebody didn't want to wait for it.
    Interrupted,
}

impl Starter {
    fn new(programs: Programs) -> io::Result<Self> {
        Ok(Self {
            programs,
            stop: Stop {
                interrupt: signal(SignalKind::interrupt())?,
                terminate: signal(SignalKind::terminate())?,
                asked: false,
            },
            sockets: None,
            leaving: Vec::new(),
            serving: None,
            undone: None,
            undone_because: None,
            alone_for: None,
            begun_again_for: None,
            not_followed: None,
            restarts: Restarts::default(),
        })
    }

    /// Run the site until somebody stops it, or until it ends by itself.
    async fn run(&mut self) -> u8 {
        // Whoever waits for a new version, in another terminal, sees when nobody is left to start it.
        let _started = self.programs.started();
        let code = self.go_on().await;
        self.end_leaving().await;
        code
    }

    async fn end_leaving(&mut self) {
        for mut leaving in std::mem::take(&mut self.leaving) {
            leaving.end().await;
        }
    }

    async fn go_on(&mut self) -> u8 {
        // The trial for which the version before was seen to work.
        let mut before_works = None;
        let mut running: Option<Running> = None;
        loop {
            let mut site = match running.take() {
                Some(site) => site,
                None => match self.begin().await {
                    Ok(site) => site,
                    Err(code) => return code,
                },
            };
            let (code, goes_on) = match self.wait(&mut site).await {
                Happened::Change => {
                    running = Some(self.change_or_stay(site).await);
                    continue;
                }
                Happened::Ended { code, goes_on } => (code, goes_on),
            };
            if site.listens {
                // It works, so the next time is another trouble.
                before_works = None;
            }
            // The version before takes over with the database as it is. So nothing is in its way.
            self.settle();
            // Before others can do it: then it would look as if this version had ended by itself.
            let next = self.programs.read().ok().flatten().and_then(|state| state.switch);
            let id = next.as_ref().map(|next| next.id);
            let undone = self.undone.take();
            if code == NOT_ITS_FAULT && next.is_none() && !self.stop.asked {
                if self.is_its_fault_after_all(&mut before_works).await {
                    continue;
                }
                return if self.stop.asked { 0 } else { code };
            }
            let is_done = undone.is_some() && id == undone;
            if self.stop.asked || !(goes_on || next.is_some()) || is_done {
                return code;
            }
            let Some(next) = next else { continue };
            if next.beside && id != self.alone_for && id != self.begun_again_for {
                // Once more, and the change goes on beside it.
                self.begun_again_for = id;
                continue;
            }
            // Nobody answers any more, so there's nothing to go beside.
            self.alone_for = id;
        }
    }

    fn switch_id(&self) -> Option<Uuid> {
        Some(self.programs.read().ok()??.switch?.id)
    }

    /// Start the version that the site uses, after changing it if that is written down and can't be done while the site
    /// runs. The error is the number to end with.
    async fn begin(&mut self) -> Result<Running, u8> {
        self.settle();
        let switch = self.programs.read().ok().flatten().and_then(|state| state.switch);
        let switch = switch.filter(|switch| !switch.beside || self.alone_for == Some(switch.id));
        let mut running = None;
        if switch.is_some() {
            // The change may be one of the database that the versions before can't use. And whoever waits until no site here
            // runs would wait for ever for a lock of its own.
            self.end_leaving().await;
            self.serving = None;
            let programs = self.programs.clone();
            let alone = tokio::task::spawn_blocking(move || programs.alone());
            let alone = tokio::select! {
                alone = alone => alone,
                // The thread that waits ends with the program.
                () = self.stop.wait() => std::process::exit(0),
            };
            match alone {
                Ok(Ok(Some(alone))) => {
                    let after = self.switch().await;
                    drop(alone);
                    match after {
                        After::Runs(new) => running = Some(*new),
                        After::Starts => {}
                        After::Ends(code) => return Err(code),
                    }
                }
                // Another starter has done it.
                Ok(Ok(None)) => {}
                Ok(Err(error)) => eprintln!("The version can't be changed: {error}"),
                Err(error) => eprintln!("The version can't be changed: {error}"),
            }
            if running.is_none() && is_asked(&mut self.stop).await {
                return Err(0);
            }
        }
        // Without a folder or locks, nobody can change the version.
        if self.serving.is_none() {
            self.serving = self.programs.serving().ok().flatten();
        }
        if let Some(mut running) = running {
            running.open().await;
            return Ok(running);
        }
        // Only the one that was tried just now. Another server may have written down a new one meanwhile.
        let tried = switch.map(|switch| switch.id);
        self.undone = self.switch_id().filter(|left| Some(*left) == tried);
        chosen(&self.programs)
            .and_then(|(program, version)| self.start(&program, version, self.undone))
            .map_err(|error| {
                eprintln!("Couldn't start the site: {error}");
                1
            })
    }

    /// The version that has just ended says that something outside it is to blame. When it's on trial, this looks whether
    /// the version before works on the same settings. If it does, the new one is asked once more, because a database can
    /// come back meanwhile. And if that says the same again, the site goes back. True when there is something to start.
    async fn is_its_fault_after_all(&mut self, before_works: &mut Option<Uuid>) -> bool {
        let Some((current, trial)) = self.programs.read().ok().flatten().and_then(|state| {
            let trial = state.trial?;
            Some((state.current, trial))
        }) else {
            return false;
        };
        // Another site here that runs shows that the version can.
        let Ok(Some(alone)) = self.programs.alone_already(&mut self.serving) else {
            return false;
        };
        let is_its_fault = self.is_its_fault(current, &trial, before_works).await;
        self.serving = alone.serves();
        is_its_fault
    }

    async fn is_its_fault(&mut self, current: Release, trial: &Trial, before_works: &mut Option<Uuid>) -> bool {
        if *before_works == Some(trial.id) {
            eprintln!(
                "Componentor {current} can't start here, and {} can. The site goes back to it.",
                trial.from
            );
            let left = self.programs.change(|state| {
                state.trial.as_ref().is_some_and(|now| now.id == trial.id)
                    && state.leave(Why::new(
                        What::Elsewhere,
                        "it ended twice, and the version before started",
                    ))
            });
            return left.unwrap_or_default();
        }
        eprintln!("Looking whether Componentor {} could start now.", trial.from);
        let Ok(mut before) = self.try_out(trial.from).await else {
            return false;
        };
        before.end().await;
        *before_works = Some(trial.id);
        true
    }

    /// Start a version, and see whether it answers at all. The error is nothing when somebody stopped the starter.
    async fn try_out(&mut self, version: Release) -> Result<Running, Option<Why>> {
        let program = self.program(version).map_err(Some)?;
        let mut running = self
            .start(&program, version, None)
            .map_err(|error| Why::new(What::WrongProgram, error.to_string()))?;
        // How well its pages work says nothing here.
        let any = pages::OF_THE_SITE.map(str::to_owned);
        let tried = tokio::select! {
            tried = running.answers(&any) => tried.map_err(Some),
            () = self.stop.wait() => Err(None),
        };
        match tried {
            Ok(()) => Ok(running),
            Err(why) => {
                running.end().await;
                Err(why)
            }
        }
    }

    /// Wait until a version ends, and pass on that it should, or until it says that another one should run. Counts for its
    /// trial meanwhile.
    async fn wait(&mut self, running: &mut Running) -> Happened {
        let mut counting = Counting::begin(&self.programs);
        if running.listens {
            counting.listens();
        }
        let ended = loop {
            tokio::select! {
                ended = running.child.wait() => break ended,
                said = says(&mut running.from) => match said {
                    Said::Listens(..) => {
                        running.listens = true;
                        counting.listens();
                        running.open().await;
                    }
                    Said::Change => {
                        counting.end(None);
                        return Happened::Change;
                    }
                },
                never = counting.go_on() => match never {},
                () = one_gone(&mut self.leaving) => {}
                () = self.stop.wait() => {
                    running.ask_to_stop().await;
                    for leaving in &mut self.leaving {
                        leaving.ask_to_stop().await;
                    }
                    tokio::select! {
                        ended = running.child.wait() => break ended,
                        // Ctrl+C again: whoever sits there doesn't want to wait for what is in progress.
                        _ = self.stop.interrupt.recv() => {
                            for leaving in &mut self.leaving {
                                let _ = leaving.child.start_kill();
                            }
                            let _ = running.child.start_kill();
                            break running.child.wait().await;
                        }
                    }
                }
            }
        };
        let code = match &ended {
            Ok(status) => status.code().map_or(1, |code| u8::try_from(code).unwrap_or(1)),
            Err(_) => 1,
        };
        let is_error = !is_asked(&mut self.stop).await && !running.is_counted && code != 0 && code != NOT_ITS_FAULT;
        let error = is_error.then(|| ended.map_or_else(|error| error.to_string(), |status| status.to_string()));
        let goes_on = counting.end(error);
        if goes_on {
            eprintln!("Componentor {} has ended with an error ({code}).", running.version);
        }
        Happened::Ended { code, goes_on }
    }

    /// Bring the site to the version that is written down, while this one runs. Visitors never notice: the new one shows
    /// first that it works, and only then takes them over. Returns the one that has them.
    ///
    /// Whatever takes its time here, such as another starter or a large database, somebody watches the site meanwhile.
    async fn change_or_stay(&mut self, site: Running) -> Running {
        let version = site.version;
        let mut kept = Kept {
            programs: self.programs.clone(),
            sockets: self.sockets.clone(),
            site,
            restarts: std::mem::take(&mut self.restarts),
            starts_at: None,
        };
        let next = tokio::select! {
            next = self.change(version) => next,
            never = kept.keep() => match never {},
        };
        if matches!(next, Next::Stays) && kept.starts_at.is_some() && !self.stop.asked {
            // Nothing else is on its way now, so whatever comes next is as after any end.
            kept.start();
        }
        self.restarts = kept.restarts;
        match next {
            Next::Stays => {}
            Next::Leaves => kept.site.ask_to_stop().await,
            Next::Takes(new) => return self.hand_over(kept.site, *new).await,
        }
        kept.site
    }

    async fn change(&mut self, version: Release) -> Next {
        // In a thread that nobody waits for: another starter may have it for long, and this one can still be stopped.
        let (done, leading) = oneshot::channel();
        let programs = self.programs.clone();
        std::thread::spawn(move || drop(done.send(programs.leading())));
        let leading = tokio::select! {
            leading = leading => leading,
            () = self.stop.wait() => return Next::Stays,
        };
        let Ok(Ok(_leading)) = leading else { return Next::Stays };
        self.settle();
        let Some(state) = self.programs.read().ok().flatten() else {
            return Next::Stays;
        };
        let Some(mut switch) = state.switch.clone() else {
            return self.follow(&state, version).await;
        };
        if self.undone == Some(switch.id) {
            // There may be room for it now, and for the reason.
            let because = self
                .undone_because
                .clone()
                .unwrap_or_else(|| Why::new(What::NoRoom, ""));
            switch.why.get_or_insert(because);
            if self.give_up(&switch).is_ok() {
                self.undone = None;
                self.undone_because = None;
            }
            return Next::Stays;
        }
        // The database is only changed under the last version, and a change that nobody waits for has time. Whatever the ones
        // before still send comes to its end, or their time does. The site asks again soon.
        let most = if switch.migrates || !switch.by_hand {
            0
        } else {
            MOST_LEAVING
        };
        if self.leaving.len() > most {
            return Next::Stays;
        }
        // An older starter that has its turn waits until every site here has stopped.
        let Some(_turn) = self.programs.turn().ok().flatten().filter(|_| switch.beside) else {
            self.alone_for = Some(switch.id);
            return Next::Leaves;
        };
        let outcome = if switch.tries >= TRIES {
            Outcome::Failed(Why::new(What::Interrupted, ""))
        } else {
            self.go(&mut switch).await
        };
        let why = match outcome {
            // Before visitors come to it: whatever happens then, the next start knows which one they had.
            Outcome::Works(mut new) => match self.finish(true) {
                Ok(()) => {
                    eprintln!("The site uses Componentor {} now.", switch.to);
                    return Next::Takes(new);
                }
                Err(error) => {
                    new.end().await;
                    Why::of_disk(&error)
                }
            },
            Outcome::Stopped => {
                // Somebody wanted that, so it isn't one of the interruptions that count.
                switch.tries = switch.tries.saturating_sub(1);
                self.write(&switch);
                return Next::Stays;
            }
            // The step and the count are written down already.
            Outcome::Interrupted => return Next::Stays,
            Outcome::Failed(why) => why,
        };
        eprintln!(
            "Componentor {} doesn't work here ({}). {} The site stays with {}.",
            switch.to,
            why.what.as_str(),
            why.detail,
            switch.from
        );
        switch.why = Some(why);
        if let Err(error) = self.give_up(&switch) {
            eprintln!("`{}` can't be written: {error}", self.programs.folder().display());
            self.undone = Some(switch.id);
            self.undone_because = switch.why;
        }
        Next::Stays
    }

    /// The version before takes over after a trial that failed, with the database as it is. So nothing is left to do but to
    /// write that down.
    fn settle(&self) {
        let is_so = |state: &State| {
            let switch = state.switch.as_ref();
            switch.is_some_and(|switch| switch.beside && switch.step == Step::Returning)
        };
        if self.programs.read().ok().flatten().is_some_and(|state| is_so(&state)) {
            let settled = self.programs.change(|state| {
                if is_so(state) {
                    state.finish(false, Timestamp::now().as_second());
                }
            });
            if let Err(error) = settled {
                eprintln!("`{}` can't be written: {error}", self.programs.folder().display());
            }
        }
    }

    /// Another starter has changed the version. This one's site goes there too.
    ///
    /// When it can't, the reason may go away, such as a database that didn't answer just then. The site asks for this every
    /// few seconds while it's behind and reaches its database, so the next try comes with one of those, and each waits
    /// twice as long as the one before.
    async fn follow(&mut self, state: &State, version: Release) -> Next {
        let id = state.last.as_ref().map(|last| last.id);
        let before = self.not_followed.take().filter(|before| Some(before.switch) == id);
        if !state.is_after(version) || !can_hand_over(state.current) {
            return Next::Stays;
        }
        if before
            .as_ref()
            .is_some_and(|before| before.since.elapsed() < before.waited)
        {
            self.not_followed = before;
            return Next::Stays;
        }
        match self.try_out(state.current).await {
            Ok(new) => return Next::Takes(Box::new(new)),
            Err(None) => {}
            Err(Some(why)) => {
                let detail = format!("{} {}", why.what.as_str(), why.detail);
                eprintln!("Componentor {} doesn't work here ({detail}).", state.current);
                if why.what != What::Elsewhere {
                    // It counts for the trial of all, if that isn't over.
                    let _ = self.programs.change(|state| state.ended_with_an_error(detail));
                }
                let waited = before.map_or(FIRST_WAIT, |before| (before.waited * 2).min(LONGEST_WAIT));
                self.not_followed = id.map(|switch| NotFollowed {
                    switch,
                    waited,
                    since: Instant::now(),
                });
            }
        }
        Next::Stays
    }

    /// The new one takes the visitors, and the old one finishes what it has begun.
    async fn hand_over(&mut self, mut old: Running, mut new: Running) -> Running {
        new.open().await;
        old.leave().await;
        old.leaves_by = Some((Instant::now() + TO_LEAVE, false));
        self.leaving.push(old);
        new
    }

    /// Go from one version to another, from the step that is written down. When the new version doesn't work, the old one is
    /// chosen again.
    async fn switch(&mut self) -> After {
        let Some(mut switch) = self.programs.read().ok().flatten().and_then(|state| state.switch) else {
            return After::Starts;
        };
        if switch.step != Step::Returning {
            let outcome = if switch.tries >= TRIES {
                Outcome::Failed(Why::new(What::Interrupted, ""))
            } else {
                self.go(&mut switch).await
            };
            match outcome {
                Outcome::Works(running) => {
                    eprintln!("The site uses Componentor {} now.", switch.to);
                    if let Err(error) = self.finish(true) {
                        // It works, but the next start would try it again.
                        eprintln!("`{}` can't be written: {error}", self.programs.folder().display());
                    }
                    return After::Runs(running);
                }
                Outcome::Stopped => {
                    // Somebody wanted that, so it isn't one of the interruptions that count.
                    switch.tries = switch.tries.saturating_sub(1);
                    self.write(&switch);
                    return After::Starts;
                }
                // The step and the count are written down already.
                Outcome::Interrupted => return After::Starts,
                Outcome::Failed(why) => {
                    eprintln!(
                        "Componentor {} doesn't work here ({}). {} The site goes back to {}.",
                        switch.to,
                        why.what.as_str(),
                        why.detail,
                        switch.from
                    );
                    switch.why = Some(why);
                    switch.step = Step::Returning;
                    switch.tries = 0;
                    self.write(&switch);
                }
            }
        }
        let after = self.go_back(&mut switch).await;
        if let Some(after) = &after
            && !matches!(after, After::Ends(_))
            && let Err(error) = self.finish(false)
        {
            eprintln!("`{}` can't be written: {error}", self.programs.folder().display());
        }
        after.unwrap_or(After::Starts)
    }

    /// Change the database back, if that's needed. Nothing when somebody cut it off, and the next start goes on.
    async fn go_back(&mut self, switch: &mut Switch) -> Option<After> {
        if !switch.undo || !switch.changed {
            return Some(After::Starts);
        }
        let detail = if switch.tries >= TRIES {
            "That was tried three times.".to_owned()
        } else {
            switch.tries += 1;
            self.write(switch);
            match self.undo(switch).await {
                Ok(()) => return Some(After::Starts),
                Err(Cut::Interrupted) => return None,
                Err(Cut::Failed(detail)) => detail,
                Err(Cut::Elsewhere(_)) => return Some(self.is_worth_a_try(switch).await),
            }
        };
        eprintln!("The database couldn't be changed back. {detail}");
        if let Some(why) = switch.why.as_mut() {
            why.detail = format!("{}\nThe database couldn't be changed back. {detail}", why.detail);
            self.write(switch);
        }
        Some(After::Starts)
    }

    /// The database couldn't be changed back now, because of something outside. So the next start does it. When the older
    /// version can't start either, nobody could, and this try doesn't count.
    async fn is_worth_a_try(&mut self, switch: &mut Switch) -> After {
        let nobody_could = match self.try_out(switch.from).await {
            Ok(mut before) => {
                before.end().await;
                false
            }
            Err(Some(why)) => why.what == What::Elsewhere,
            // Somebody stopped it.
            Err(None) => true,
        };
        if nobody_could {
            switch.tries -= 1;
            self.write(switch);
        }
        After::Ends(if self.stop.asked { 0 } else { NOT_ITS_FAULT })
    }

    async fn go(&mut self, switch: &mut Switch) -> Outcome {
        eprintln!(
            "Changing from Componentor {} to {}. Don't stop this.",
            switch.from, switch.to
        );
        switch.tries += 1;
        switch.step = Step::Migrating;
        if let Err(error) = self.programs.change(|state| state.switch = Some(switch.clone())) {
            return Outcome::Failed(Why::of_disk(&error));
        }
        if let Err(why) = self.program(switch.to) {
            return Outcome::Failed(why);
        }
        if switch.migrates {
            switch.changed = true;
            if let Err(error) = self.programs.change(|state| state.switch = Some(switch.clone())) {
                // Nothing has been changed yet.
                switch.changed = false;
                return Outcome::Failed(Why::of_disk(&error));
            }
            // Only the newer one knows the changes, whichever way it goes.
            let (program, mut words) = if switch.to > switch.from {
                (switch.to, vec!["migrate".to_owned()])
            } else {
                let from = switch.undone_by.unwrap_or(switch.from);
                (from, vec!["migrate:back".to_owned(), switch.to.to_string()])
            };
            words.push("--force".to_owned());
            if switch.copy_exists {
                words.push("--copy-exists".to_owned());
            }
            if let Err(cut) = self.command(program, &words).await {
                let (what, detail) = match cut {
                    Cut::Interrupted => return Outcome::Interrupted,
                    Cut::Failed(detail) => (What::Database, detail),
                    Cut::Elsewhere(detail) => (What::Elsewhere, detail),
                };
                // Something cut it off, although it ends by itself. That is no failure of the version.
                if is_asked(&mut self.stop).await {
                    return Outcome::Stopped;
                }
                return Outcome::Failed(Why::new(what, detail));
            }
        }
        if is_asked(&mut self.stop).await {
            return Outcome::Stopped;
        }
        switch.step = Step::Trying;
        self.write(switch);
        // Changing the database took its time, so it's looked at once more.
        let program = match self.program(switch.to) {
            Ok(program) => program,
            Err(why) => return Outcome::Failed(why),
        };
        let mut running = match self.start(&program, switch.to, None) {
            Ok(running) => running,
            Err(error) => return Outcome::Failed(Why::new(What::WrongProgram, error.to_string())),
        };
        let tried = tokio::select! {
            tried = running.answers(&switch.failing) => tried,
            () = self.stop.wait() => {
                running.end().await;
                return Outcome::Stopped;
            }
        };
        match tried {
            Ok(()) => Outcome::Works(Box::new(running)),
            Err(why) => {
                running.end().await;
                Outcome::Failed(why)
            }
        }
    }

    /// The program of a version, looked at just now.
    fn program(&self, version: Release) -> Result<PathBuf, Why> {
        program_of(&self.programs, version)
    }

    /// Bring the database back to what the old version left. The old one can use it without this in most cases (record
    /// 0001, Decision 82), so it goes on when this fails. Nothing that people wrote is lost: what only the newer version
    /// has a place for is set aside.
    async fn undo(&mut self, switch: &Switch) -> Result<(), Cut> {
        let (program, mut words) = if switch.to > switch.from {
            (switch.to, vec!["migrate:back".to_owned(), switch.from.to_string()])
        } else {
            (switch.undone_by.unwrap_or(switch.from), vec!["migrate".to_owned()])
        };
        words.push("--force".to_owned());
        // The copy from before the switch is there already. After a trial, people have written since, so it's an old one.
        if !switch.after_trial || switch.copy_exists || !switch.copies {
            words.push("--copy-exists".to_owned());
        }
        self.command(program, &words).await
    }

    /// Run a command of a version to its end, also when somebody wants to stop: a change of the database isn't left
    /// halfway. Only who presses Ctrl+C twice cuts it off, after hearing what that does. When this starter dies, the command
    /// ends too where the system can do that, which is Linux. On a Mac, it goes on to its end, and the next start waits for it.
    async fn command(&mut self, version: Release, words: &[String]) -> Result<(), Cut> {
        let program = self.program(version).map_err(|why| Cut::Failed(why.detail))?;
        let mut command = Command::new(program);
        command
            .args(words)
            .env(HANDED, started())
            .stdin(Stdio::null())
            .stderr(Stdio::piped())
            // Ctrl+C in a terminal goes to a whole group.
            .process_group(0);
        end_with_this(&mut command);
        let mut child = shielded(|| command.spawn()).map_err(|error| Cut::Failed(error.to_string()))?;
        let mut errors = child.stderr.take().map(|errors| BufReader::new(errors).lines());
        let mut said: Vec<String> = Vec::new();
        let (mut pressed, mut is_cut) = (false, false);
        let status = loop {
            tokio::select! {
                line = next(&mut errors) => match line {
                    Some(line) => {
                        eprintln!("{line}");
                        if said.len() == LINES {
                            said.remove(0);
                        }
                        said.push(line.chars().take(400).collect());
                    }
                    None => errors = None,
                },
                status = child.wait(), if errors.is_none() => break status,
                _ = self.stop.interrupt.recv() => {
                    self.stop.asked = true;
                    if pressed {
                        cut_off(&mut child);
                        is_cut = true;
                        errors = None;
                    } else {
                        pressed = true;
                        eprintln!(
                            "The database is being changed, and the site stops when that's done. Press Ctrl+C again to end \
                             it now. That counts as interrupted, and the next start goes on with it."
                        );
                    }
                }
                _ = self.stop.terminate.recv() => self.stop.asked = true,
            }
        };
        let status = status.map_err(|error| Cut::Failed(error.to_string()))?;
        if status.success() {
            return Ok(());
        }
        if is_cut {
            eprintln!("The change of the database was cut off.");
            return Err(Cut::Interrupted);
        }
        let detail = if said.is_empty() {
            status.to_string()
        } else {
            said.join("\n")
        };
        Err(if status.code() == Some(NOT_ITS_FAULT.into()) {
            Cut::Elsewhere(detail)
        } else {
            Cut::Failed(detail)
        })
    }

    /// Start the site with a program.
    fn start(&mut self, program: &Path, version: Release, undone: Option<Uuid>) -> io::Result<Running> {
        if can_hand_over(version) {
            if self.sockets.is_none() {
                self.sockets = Sockets::open()
                    .inspect_err(|error| eprintln!("The site stops for a moment when its version changes: {error}"))
                    .ok()
                    .map(Arc::new);
            }
        } else {
            // It opens its own, and can't when this one is there.
            self.sockets = None;
        }
        Running::start(program, version, self.sockets.as_deref(), undone)
    }

    fn write(&self, switch: &Switch) {
        if let Err(error) = self.programs.change(|state| state.switch = Some(switch.clone())) {
            // The step before is still there, and doing that again changes nothing.
            eprintln!("`{}` can't be written: {error}", self.programs.folder().display());
        }
    }

    /// Write down that a switch came to nothing, and why, in one step.
    fn give_up(&self, switch: &Switch) -> io::Result<()> {
        self.finish_after(false, |state| state.switch = Some(switch.clone()))
    }

    fn finish(&self, worked: bool) -> io::Result<()> {
        self.finish_after(worked, |_| {})
    }

    fn finish_after(&self, worked: bool, first: impl FnOnce(&mut State)) -> io::Result<()> {
        self.programs.change(|state| {
            first(state);
            state.finish(worked, Timestamp::now().as_second());
        })?;
        if let Err(error) = self.programs.make_room() {
            eprintln!("An old version couldn't be deleted: {error}");
        }
        Ok(())
    }
}

/// The next line that a program says. None at the end, and never without something to read.
async fn next(lines: &mut Option<tokio::io::Lines<BufReader<ChildStderr>>>) -> Option<String> {
    match lines {
        Some(lines) => lines.next_line().await.ok().flatten(),
        None => std::future::pending().await,
    }
}

/// End a program at once, and what it has started.
fn cut_off(child: &mut Child) {
    let group = child.id().and_then(|id| i32::try_from(id).ok()).map(Pid::from_raw);
    if group.is_none_or(|group| killpg(group, nix::sys::signal::SIGKILL).is_err()) {
        let _ = child.start_kill();
    }
}

/// Whether somebody has asked to stop meanwhile, without waiting.
async fn is_asked(stop: &mut Stop) -> bool {
    timeout(Duration::ZERO, stop.wait()).await.is_ok()
}

/// How long a site that has ended waits before it's started again.
#[derive(Clone, Copy, Default)]
struct Restarts {
    pause: Duration,
    last: Option<Instant>,
}

impl Restarts {
    fn next(&mut self) -> Duration {
        if self.last.is_none_or(|last| last.elapsed() >= STEADY) {
            self.pause = Duration::ZERO;
        }
        let pause = self.pause;
        self.pause = (pause * 2).clamp(FIRST_PAUSE, LONGEST_PAUSE);
        pause
    }
}

/// The site while something else is on its way. It isn't left alone for a moment: when it's gone, it's started again, also
/// when it had hardly begun, and whatever is on its way goes on.
struct Kept {
    programs: Programs,
    sockets: Option<Arc<Sockets>>,
    site: Running,
    restarts: Restarts,
    /// It has ended, and is started again then.
    starts_at: Option<Instant>,
}

impl Kept {
    /// Never ends. It can be dropped at any moment, and the site is as it is then.
    async fn keep(&mut self) -> Infallible {
        loop {
            let starts_at = self.starts_at;
            tokio::select! {
                () = sleep_until(starts_at.unwrap_or_else(Instant::now)), if starts_at.is_some() => self.start(),
                status = self.site.child.wait(), if starts_at.is_none() => {
                    if status.as_ref().is_ok_and(std::process::ExitStatus::success) {
                        // One that somebody has stopped stays so. Whoever goes on with it sees that it has ended.
                        std::future::pending::<()>().await;
                    }
                    self.has_ended(status);
                }
                said = says(&mut self.site.from) => match said {
                    Said::Listens(..) => {
                        self.site.listens = true;
                        self.site.open().await;
                    }
                    // That is what is on its way.
                    Said::Change => {}
                },
            }
        }
    }

    fn has_ended(&mut self, status: io::Result<std::process::ExitStatus>) {
        let pause = self.restarts.next();
        let when = match pause.as_secs() {
            0 => "now".to_owned(),
            seconds => format!("in {seconds} s"),
        };
        let why = ended(status);
        eprintln!(
            "Componentor {} has ended ({}), and is started again {when}.",
            self.site.version, why.detail
        );
        if why.what != What::Elsewhere {
            // It counts for its trial, if there is one.
            let _ = self.programs.change(|state| state.ended_with_an_error(why.detail));
        }
        self.site.is_counted = true;
        self.starts_at = Some(Instant::now() + pause);
    }

    fn start(&mut self) {
        let version = self.site.version;
        let started = program_of(&self.programs, version)
            .map_err(|why| io::Error::other(why.detail))
            .and_then(|program| Running::start(&program, version, self.sockets.as_deref(), None));
        self.restarts.last = Some(Instant::now());
        match started {
            Ok(site) => {
                self.site = site;
                self.starts_at = None;
            }
            Err(error) => {
                let pause = self.restarts.next();
                eprintln!(
                    "Couldn't start the site: {error}. It's tried again in {} s.",
                    pause.as_secs()
                );
                self.starts_at = Some(Instant::now() + pause);
            }
        }
    }
}

impl Running {
    /// Start a version, in a group of its own: the starter passes on what it should hear.
    fn start(program: &Path, version: Release, sockets: Option<&Sockets>, undone: Option<Uuid>) -> io::Result<Self> {
        let (ours, theirs) = StdStream::pair()?;
        ours.set_nonblocking(true)?;
        let mut command = Command::new(program);
        if let Some(undone) = undone {
            command.env(LEFT, undone.to_string());
        }
        if let Some(sockets) = sockets {
            sockets.give(&mut command);
        }
        command
            // What a list of programs shows.
            .arg0(if program.starts_with("/proc") {
                started()
            } else {
                program.into()
            })
            .args(std::env::args_os().skip(1))
            .env(LINKED, started())
            .stdin(Stdio::from(OwnedFd::from(theirs)))
            .process_group(0);
        let child = shielded(|| command.spawn())?;
        let (from, to) = UnixStream::from_std(ours)?.into_split();
        Ok(Self {
            version,
            child,
            from: BufReader::new(from).lines(),
            to,
            listens: false,
            hands_over: sockets.is_some(),
            is_counted: false,
            leaves_by: None,
        })
    }

    async fn say(&mut self, word: &str) {
        let _ = self.to.write_all(format!("{word}\n").as_bytes()).await;
    }

    async fn ask_to_stop(&mut self) {
        self.say(STOP).await;
    }

    /// It may take visitors. One that takes them by itself hears nothing.
    async fn open(&mut self) {
        if self.hands_over {
            self.say(OPEN).await;
        }
    }

    /// Another one takes the visitors.
    async fn leave(&mut self) {
        self.say(LEAVE).await;
    }

    /// Wait until one that is leaving has gone. When its time is over, it has as long as any to stop. This can be dropped at
    /// any moment and begun anew.
    async fn gone(&mut self) {
        let Some((by, is_told)) = self.leaves_by else {
            let _ = self.child.wait().await;
            return;
        };
        if timeout_at(by, self.child.wait()).await.is_ok() {
            return;
        }
        if !is_told {
            self.leaves_by = Some((by, true));
            eprintln!(
                "Componentor {} is still sending something after an hour, and is stopped.",
                self.version
            );
            self.ask_to_stop().await;
        }
        if timeout_at(by + TO_STOP, self.child.wait()).await.is_err() {
            let _ = self.child.kill().await;
        }
    }

    /// Stop it, whether it wants to or not.
    async fn end(&mut self) {
        self.ask_to_stop().await;
        if timeout(TO_STOP, self.child.wait()).await.is_err() {
            let _ = self.child.kill().await;
        }
    }

    /// Whether the site works with this version.
    async fn answers(&mut self, failing: &[String]) -> Result<(), Why> {
        let (address, host) = tokio::select! {
            said = timeout(TO_LISTEN, listening(&mut self.from)) => match said {
                Ok(Some(said)) => said,
                // It closed the line, so it's ending.
                Ok(None) => return Err(ended(self.child.wait().await)),
                Err(_) => return Err(Why::new(What::Silent, "")),
            },
            status = self.child.wait() => return Err(ended(status)),
        };
        self.listens = true;
        for page in [pages::UP].into_iter().chain(pages::OF_THE_SITE) {
            let status = tokio::select! {
                status = timeout(pages::TO_ANSWER, pages::ask(&address, &host, page)) => match status {
                    Ok(Ok(status)) => status,
                    Ok(Err(error)) => return Err(Why::new(What::Silent, format!("{page}: {error}"))),
                    Err(_) => return Err(Why::new(What::Silent, page)),
                },
                status = self.child.wait() => return Err(ended(status)),
            };
            let is_well = if page == pages::UP {
                status < 400
            } else {
                // One that failed already before isn't this version's fault.
                !pages::is_failure(status) || failing.iter().any(|failing| failing == page)
            };
            if !is_well {
                return Err(Why::new(What::BadAnswer, format!("{page}: {status}")));
            }
        }
        Ok(())
    }
}

fn ended(status: io::Result<std::process::ExitStatus>) -> Why {
    let is_elsewhere = matches!(&status, Ok(status) if status.code() == Some(NOT_ITS_FAULT.into()));
    Why::new(
        if is_elsewhere { What::Elsewhere } else { What::Ended },
        status.map_or_else(|error| error.to_string(), |status| status.to_string()),
    )
}

/// Where a version can be asked for pages, as soon as it can. Nothing when it's ending.
async fn listening(from: &mut Lines) -> Option<(String, String)> {
    while let Ok(Some(line)) = from.next_line().await {
        if let Some(Said::Listens(address, name)) = understood(&line) {
            return Some((address, name));
        }
    }
    None
}

/// The next that a version says. One that has closed the line is ending, and says nothing more.
async fn says(from: &mut Lines) -> Said {
    while let Ok(Some(line)) = from.next_line().await {
        if let Some(said) = understood(&line) {
            return said;
        }
    }
    std::future::pending().await
}

fn understood(line: &str) -> Option<Said> {
    let mut words = line.split(' ');
    match words.next()? {
        LISTENING => Some(Said::Listens(words.next()?.to_owned(), words.next()?.to_owned())),
        CHANGE => Some(Said::Change),
        // Something that only a newer version says.
        _ => None,
    }
}

/// Wait until one of them has ended, and forget it. Never without any.
async fn one_gone(leaving: &mut Vec<Running>) {
    if leaving.is_empty() {
        std::future::pending::<()>().await;
    }
    let waits = leaving.iter_mut().map(|running| Box::pin(running.gone()));
    let (_, gone, _) = select_all(waits).await;
    leaving.swap_remove(gone);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newer_download_takes_the_place_of_the_oldest_version() {
        let site = tempfile::tempdir().unwrap();
        let programs = Programs::of(site.path());
        let preparing = programs.preparing().unwrap();
        let old = ["0.1.1", "0.1.2", "0.1.3", "0.1.4"].map(|text| text.parse::<Release>().unwrap());
        for version in old {
            let folder = programs.new_folder().unwrap();
            std::fs::write(folder.join("componentor-server"), version.to_string()).unwrap();
            programs.keep(version, &folder).unwrap();
        }
        programs
            .change(|state| {
                state.launched = old[3];
                state.current = old[3];
            })
            .unwrap();
        drop(preparing);
        assert_eq!(chosen(&programs).unwrap().1, this());
        let state = programs.read().unwrap().unwrap();
        let left: Vec<_> = state.versions.iter().map(|kept| kept.version).collect();
        assert_eq!(
            left,
            [old[2], old[3], this()],
            "the one before is there to come back to"
        );
        assert!(!programs.program(old[0]).exists());
    }

    #[tokio::test(start_paused = true)]
    async fn a_site_that_ends_again_and_again_is_started_ever_later() {
        let mut restarts = Restarts::default();
        let mut waited = Vec::new();
        for _ in 0..9 {
            let pause = restarts.next();
            waited.push(pause.as_secs());
            tokio::time::sleep(pause).await;
            restarts.last = Some(Instant::now());
            // It ends a little later.
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
        assert_eq!(waited, [0, 1, 2, 4, 8, 16, 32, 60, 60]);
        tokio::time::sleep(STEADY).await;
        assert_eq!(restarts.next(), Duration::ZERO);
    }

    /// A program that leaves, with what the starter says to it.
    fn leaving(script: &str, by: Instant) -> (Running, StdStream) {
        let (ours, theirs) = StdStream::pair().unwrap();
        ours.set_nonblocking(true).unwrap();
        let heard = theirs.try_clone().unwrap();
        let child = Command::new("sh")
            .args(["-c", script])
            .stdin(Stdio::from(OwnedFd::from(theirs)))
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let (from, to) = UnixStream::from_std(ours).unwrap().into_split();
        let running = Running {
            version: this(),
            child,
            from: BufReader::new(from).lines(),
            to,
            listens: true,
            hands_over: true,
            is_counted: false,
            leaves_by: Some((by, false)),
        };
        (running, heard)
    }

    #[tokio::test]
    async fn an_old_version_goes_on_until_its_time_is_over() {
        let soon = Instant::now() + Duration::from_millis(600);
        let (mut busy, _line) = leaving("read said; test \"$said\" = stop", soon);
        // Looked at again and again, as when something else happens meanwhile.
        for _ in 0..3 {
            assert!(timeout(Duration::from_millis(100), busy.gone()).await.is_err());
        }
        busy.gone().await;
        assert!(Instant::now() >= soon);
        assert!(
            busy.child.wait().await.unwrap().success(),
            "it heard that it should stop"
        );

        let (mut done, _line) = leaving("exit 0", Instant::now() + TO_LEAVE);
        timeout(Duration::from_secs(20), done.gone()).await.unwrap();
    }
}
