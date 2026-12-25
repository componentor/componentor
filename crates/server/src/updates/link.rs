//! How a version and the starter that began it talk: over the version's standard input, which is a socket.
//!
//! | Who | Says | Means |
//! |---|---|---|
//! | the version | `listening <address> <host>` | it can be asked for pages there, by that name |
//! | the starter | `stop` | stop, and finish what is in progress |
//! | the starter | nothing any more, because it's gone | the same. Otherwise the port would stay taken |
//!
//! An older starter talks to newer versions, so nothing here may change its meaning.

use std::io::{BufRead as _, BufReader, Write as _};
use std::os::fd::AsFd as _;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, OnceLock, PoisonError};

use laravel::str::Uuid;
use nix::sys::signal::{SigSet, SigmaskHow};
use rustix::process::{Signal, getpid, kill_process};
use tokio::sync::watch;

/// Set for a command that was handed to the chosen version, so that it isn't handed on again. It's where the starter is.
pub const HANDED: &str = "COMPONENTOR_HANDED";
/// Set for a version that a starter began, so that it doesn't start another one. It's where the starter is.
pub const LINKED: &str = "COMPONENTOR_LINKED";
/// The switch that a starter couldn't do and couldn't write down either, such as on a full disk. The version that it began
/// instead does that when it can, and doesn't make way for it.
pub const LEFT: &str = "COMPONENTOR_LEFT_SWITCH";
pub const STOP: &str = "stop";
pub const LISTENING: &str = "listening";

/// How a program ends because of something outside it, such as a database that can't be reached, or another program on its
/// port ([`super::elsewhere`]). For systems that know such codes, it means "try again later".
pub const NOT_ITS_FAULT: u8 = 75;

fn terminate() -> SigSet {
    let mut signals = SigSet::empty();
    signals.add(nix::sys::signal::Signal::SIGTERM);
    signals
}

/// Start a program that a stop by the system doesn't cut off. systemd sends SIGTERM to every program of a site at once.
/// The program has it blocked from its first moment, because it gets what the thread that starts it has. A site takes it
/// back in [`take_signals`]. A change of the database never does, and runs to its end.
pub fn shielded<T>(start: impl FnOnce() -> T) -> T {
    let before = terminate().thread_swap_mask(SigmaskHow::SIG_BLOCK);
    let started = start();
    if let Ok(before) = before {
        // One that came meanwhile arrives now.
        let _ = before.thread_set_mask();
    }
    started
}

/// Let a program end when this one is gone, however that happened. Only Linux can do that. It's for a program that the main
/// thread starts, because Linux means the thread.
pub fn end_with_this(command: &mut tokio::process::Command) {
    #[cfg(target_os = "linux")]
    {
        use rustix::process::{getppid, set_parent_process_death_signal};

        let this = getpid();
        let end = move || {
            // What it changes in the database is undone, as after a power cut. It doesn't hear SIGTERM.
            set_parent_process_death_signal(Some(Signal::KILL))?;
            // Gone already, so nothing would come any more.
            if getppid() == Some(this) {
                Ok(())
            } else {
                Err(std::io::ErrorKind::Interrupted.into())
            }
        };
        // SAFETY: only calls that are allowed between the start of a program and its own code.
        unsafe {
            command.pre_exec(end);
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = command;
}

/// Stop once when SIGTERM comes, from systemd or from a person. The starter passes on the same, and the framework would
/// take the second for "at once" and cut off what is in progress. So one thread waits for all of them. Called while there
/// is one thread, because the others get what this one has.
pub fn take_signals() {
    if !is_linked() {
        return;
    }
    let signals = terminate();
    if signals.thread_block().is_err() {
        return;
    }
    std::thread::spawn(move || {
        while signals.wait().is_ok() {
            stop();
        }
    });
}

/// A program that this one starts ends at SIGTERM, although this one waits for it in a thread of its own.
pub fn leave_signals_as_usual(command: &mut tokio::process::Command) {
    if is_linked() {
        // SAFETY: only a call that is allowed between the start of a program and its own code.
        unsafe {
            command.pre_exec(|| terminate().thread_unblock().map_err(std::io::Error::from));
        }
    }
}

static STARTER: OnceLock<Mutex<UnixStream>> = OnceLock::new();
/// How far the server has come. While it brings its database up to date, nobody cuts it off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Starting,
    Serving,
    Stopping,
}
static STAGE: Mutex<Stage> = Mutex::new(Stage::Starting);
static STOPPING: LazyLock<watch::Sender<bool>> = LazyLock::new(|| watch::channel(false).0);

/// Listen to the starter, if there is one. Called once, before the server starts.
pub fn begin() {
    if !is_linked() || STARTER.get().is_some() {
        return;
    }
    let stream = std::io::stdin().as_fd().try_clone_to_owned().map(UnixStream::from);
    let halves = stream.and_then(|stream| Ok((stream.try_clone()?, stream)));
    let (reading, writing) = match halves {
        Ok(halves) => halves,
        Err(error) => {
            tracing::warn!(%error, "couldn't listen to the program that started this one");
            return;
        }
    };
    let _ = STARTER.set(Mutex::new(writing));
    std::thread::spawn(move || {
        for line in BufReader::new(reading).lines() {
            match line {
                Ok(line) if line == STOP => break,
                // Something that only a newer starter says.
                Ok(_) => {}
                Err(_) => break,
            }
        }
        stop();
    });
}

/// The program that a person started, for telling them what to run. The version that runs may be another file, which goes
/// away some versions later.
///
/// Empty when the system doesn't say.
#[must_use]
pub fn started() -> PathBuf {
    let starter = [LINKED, HANDED]
        .into_iter()
        .find_map(std::env::var_os)
        .map(PathBuf::from);
    let starter = starter.filter(|starter| starter.is_absolute());
    starter.or_else(|| std::env::current_exe().ok()).unwrap_or_default()
}

/// The switch that is still written down although it came to nothing.
#[must_use]
pub fn left() -> Option<Uuid> {
    std::env::var(LEFT).ok()?.parse().ok()
}

/// Whether a starter began this program.
#[must_use]
pub fn is_linked() -> bool {
    std::env::var_os(LINKED).is_some()
}

/// Whether a starter waits for how this program ends: a site, or a command that was handed on.
#[must_use]
pub fn has_starter() -> bool {
    is_linked() || std::env::var_os(HANDED).is_some()
}

/// Stop this server as Ctrl+C does. Once: a second one would cut off what is in progress. One that isn't serving yet
/// hears it from [`may_serve`].
pub fn stop() {
    let mut stage = STAGE.lock().unwrap_or_else(PoisonError::into_inner);
    let before = std::mem::replace(&mut *stage, Stage::Stopping);
    STOPPING.send_replace(true);
    if before == Stage::Serving
        && let Err(error) = kill_process(getpid(), Signal::INT)
    {
        tracing::error!(%error, "couldn't stop");
    }
}

/// The database is ready. False when somebody has asked this server to stop meanwhile.
pub fn may_serve() -> bool {
    let mut stage = STAGE.lock().unwrap_or_else(PoisonError::into_inner);
    if *stage == Stage::Starting {
        *stage = Stage::Serving;
    }
    *stage == Stage::Serving
}

/// Completes when this server has been told to stop.
pub async fn stopping() {
    let _ = STOPPING.subscribe().wait_for(|stopping| *stopping).await;
}

/// Tell the starter where the site can be asked for pages.
pub fn say_listening(address: &str, host: &str) {
    if let Some(starter) = STARTER.get() {
        let mut starter = starter.lock().unwrap_or_else(PoisonError::into_inner);
        // A starter that is gone has said so, too.
        let _ = writeln!(starter, "{LISTENING} {address} {host}");
    }
}
