//! The small part that a person starts, which runs the version that the site uses (record 0012, Decision 10).
//!
//! It isn't updated with the rest, so it does as little as it can. It never opens the database and never asks anybody on
//! the internet. It reads `state.json`, starts a program, waits for it, and starts another one.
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
//! on trial for a while yet ([`super::trial`]). When it ends because of something outside it, the starter looks whether the
//! version before could work now, and goes back only then.
//!
//! **Only `serve` chooses a version.** Every other command is handed to the one that the site uses, and changes nothing
//! about that. **Before each run of a kept program,** it's read and compared with its checksum, and root looks at who else
//! can change it ([`super::owner`]).

use std::io;
use std::os::unix::net::UnixStream as StdStream;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{ExitCode, Stdio};
use std::time::Duration;

use componentor_migrations::Release;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use nix::sys::signal::killpg;
use nix::unistd::Pid;
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::process::{Child, ChildStderr, Command};
use tokio::signal::unix::{Signal, SignalKind, signal};
use tokio::time::timeout;

use super::link::{HANDED, LEFT, LINKED, LISTENING, NOT_ITS_FAULT, STOP, end_with_this, shielded, started};
use super::owner;
use super::pages;
use super::programs::{Programs, State, Step, Switch, What, Why, own_program, this};
use super::trial::Counting;
use crate::start::folder::Called;

/// How often an interrupted switch is begun before it's given up.
const TRIES: u32 = 3;
/// How long a new version has until it listens. Its database is ready by then.
const TO_LISTEN: Duration = Duration::from_mins(2);
/// How long a version that doesn't work has to stop. The framework gives what is in progress 30 seconds.
const TO_STOP: Duration = Duration::from_secs(40);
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

/// The program that runs the site from now on. Somebody who downloaded a newer one and starts the site with it has chosen
/// that. It's copied into the folder first, so that the site has it whatever becomes of the download.
fn chosen(programs: &Programs) -> io::Result<PathBuf> {
    let Some(state) = state(programs) else {
        return own_program();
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
        }
        if is_newer {
            current = this();
        }
    }
    if current == this() {
        return own_program();
    }
    match kept(programs, &state, current) {
        Ok(program) => Ok(program),
        Err(why) if why.what == What::OtherUser => Err(io::Error::other(why.detail)),
        Err(why) => {
            eprintln!("{} This is version {} instead.", why.detail, this());
            own_program()
        }
    }
}

struct Starter {
    programs: Programs,
    stop: Stop,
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
    child: Child,
    from: tokio::io::Lines<BufReader<OwnedReadHalf>>,
    to: OwnedWriteHalf,
    /// It can be asked for pages.
    listens: bool,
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
        })
    }

    /// Run the site until somebody stops it, or until it ends by itself.
    async fn run(&mut self) -> u8 {
        // Whoever waits for a new version, in another terminal, sees when nobody is left to start it.
        let _started = self.programs.started();
        // How the version of this starter ended, when that was the end of its trial. It's left as soon as the way back is done.
        let mut leave_with = None;
        // The trial for which the version before was seen to work.
        let mut before_works = None;
        loop {
            let switch = self.programs.read().ok().flatten().and_then(|state| state.switch);
            let mut running = None;
            if switch.is_some() {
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
                            After::Ends(code) => return code,
                        }
                    }
                    // Another starter has done it.
                    Ok(Ok(None)) => {}
                    Ok(Err(error)) => eprintln!("The version can't be changed: {error}"),
                    Err(error) => eprintln!("The version can't be changed: {error}"),
                }
            }
            // Also when another starter has gone back already.
            if let Some(code) = leave_with {
                // Nobody would stop it any more.
                if let Some(mut running) = running {
                    running.end().await;
                }
                // As after any other version that ends: whoever started this decides whether to start it again.
                return code;
            }
            if switch.is_some() && running.is_none() && is_asked(&mut self.stop).await {
                return 0;
            }
            // As long as this is held, nobody changes the version. Without a folder or locks, nobody can.
            let serving = self.programs.serving().ok().flatten();
            let left = |programs: &Programs| Some(programs.read().ok()??.switch?.id);
            let mut undone = None;
            let mut running = match running {
                Some(running) => running,
                None => {
                    // Only the one that was tried just now. Another server may have written down a new one meanwhile.
                    let tried = switch.map(|switch| switch.id);
                    undone = left(&self.programs).filter(|left| Some(*left) == tried);
                    match chosen(&self.programs).and_then(|program| start(&program, undone)) {
                        Ok(running) => running,
                        Err(error) => {
                            eprintln!("Couldn't start the site: {error}");
                            return 1;
                        }
                    }
                }
            };
            let (code, is_over) = self.wait(&mut running).await;
            if running.listens {
                // It works, so the next time is another trouble.
                before_works = None;
            }
            // Before others can do it: then it would look as if this version had ended by itself.
            let next = left(&self.programs);
            drop(serving);
            if code == NOT_ITS_FAULT && next.is_none() && !self.stop.asked {
                if self.is_its_fault_after_all(&mut before_works).await {
                    continue;
                }
                return if self.stop.asked { 0 } else { code };
            }
            if self.stop.asked || next.is_none() || (undone.is_some() && next == undone) {
                return code;
            }
            leave_with = is_over.then_some(code);
        }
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
        let Ok(Some(_alone)) = self.programs.alone_already() else {
            return false;
        };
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
        let mut running = start(&program, None).map_err(|error| Why::new(What::WrongProgram, error.to_string()))?;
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

    /// Wait until a version ends, and pass on that it should. Counts for its trial meanwhile. How it ended, and whether that
    /// was the end of its trial.
    async fn wait(&mut self, running: &mut Running) -> (u8, bool) {
        let mut counting = Counting::begin(&self.programs);
        let count = async {
            running.listens = running.listens || listening(&mut running.from).await.is_some();
            if running.listens {
                counting.listens();
            }
            counting.go_on().await
        };
        let ended = tokio::select! {
            ended = running.child.wait() => ended,
            never = count => match never {},
            () = self.stop.wait() => {
                running.ask_to_stop().await;
                tokio::select! {
                    ended = running.child.wait() => ended,
                    // Ctrl+C again: whoever sits there doesn't want to wait for what is in progress.
                    _ = self.stop.interrupt.recv() => {
                        let _ = running.child.start_kill();
                        running.child.wait().await
                    }
                }
            }
        };
        let code = match &ended {
            Ok(status) => status.code().map_or(1, |code| u8::try_from(code).unwrap_or(1)),
            Err(_) => 1,
        };
        let is_error = !is_asked(&mut self.stop).await && code != 0 && code != NOT_ITS_FAULT;
        let error = is_error.then(|| ended.map_or_else(|error| error.to_string(), |status| status.to_string()));
        (code, counting.end(error))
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
                (switch.from, vec!["migrate:back".to_owned(), switch.to.to_string()])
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
        let mut running = match start(&program, None) {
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
        if version == this() {
            return own_program().map_err(|error| Why::of_disk(&error));
        }
        let state = self.programs.read().ok().flatten().unwrap_or_else(State::first);
        kept(&self.programs, &state, version)
    }

    /// Bring the database back to what the old version left. The old one can use it without this in most cases (record
    /// 0001, Decision 82), so it goes on when this fails. Nothing that people wrote is lost: what only the newer version
    /// has a place for is set aside.
    async fn undo(&mut self, switch: &Switch) -> Result<(), Cut> {
        let (program, mut words) = if switch.to > switch.from {
            (switch.to, vec!["migrate:back".to_owned(), switch.from.to_string()])
        } else {
            (switch.from, vec!["migrate".to_owned()])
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

    fn write(&self, switch: &Switch) {
        if let Err(error) = self.programs.change(|state| state.switch = Some(switch.clone())) {
            // The step before is still there, and doing that again changes nothing.
            eprintln!("`{}` can't be written: {error}", self.programs.folder().display());
        }
    }

    fn finish(&self, worked: bool) -> io::Result<()> {
        self.programs
            .change(|state| state.finish(worked, Timestamp::now().as_second()))?;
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

/// Start the site with a program, in a group of its own: the starter passes on what it should hear.
fn start(program: &Path, undone: Option<Uuid>) -> io::Result<Running> {
    let (ours, theirs) = StdStream::pair()?;
    ours.set_nonblocking(true)?;
    let mut command = Command::new(program);
    if let Some(undone) = undone {
        command.env(LEFT, undone.to_string());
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
        .stdin(Stdio::from(std::os::fd::OwnedFd::from(theirs)))
        .process_group(0);
    let child = shielded(|| command.spawn())?;
    let (from, to) = UnixStream::from_std(ours)?.into_split();
    Ok(Running {
        child,
        from: BufReader::new(from).lines(),
        to,
        listens: false,
    })
}

impl Running {
    async fn ask_to_stop(&mut self) {
        let _ = self.to.write_all(format!("{STOP}\n").as_bytes()).await;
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

async fn listening(from: &mut tokio::io::Lines<BufReader<OwnedReadHalf>>) -> Option<(String, String)> {
    while let Ok(Some(line)) = from.next_line().await {
        let mut words = line.split(' ');
        if words.next() == Some(LISTENING) {
            return Some((words.next()?.to_owned(), words.next()?.to_owned()));
        }
    }
    None
}
