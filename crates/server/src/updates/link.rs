//! How a version and the starter that began it talk: over the version's standard input, which is a socket.
//!
//! | Who | Says | Means |
//! |---|---|---|
//! | the version | `listening <address> <host>` | it can be asked for pages there, by that name |
//! | the version | `change` | what is written down says that another version should run. Look at it |
//! | the starter | `open` | take visitors now |
//! | the starter | `leave` | another version takes them. Finish what is in progress and end. `stop` comes if that takes an hour |
//! | the starter | `stop` | stop, and finish what is in progress |
//! | the starter | nothing any more, because it's gone | the same. Otherwise the port would stay taken |
//!
//! `change`, `open` and `leave` are for a starter that gives its versions the site's [`SOCKETS`]. Those before 0.3.0 don't,
//! and then a version takes visitors as soon as it listens.
//!
//! An older starter talks to newer versions, so nothing here may change its meaning.

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::{SocketAddr, TcpListener};
use std::os::fd::{AsFd as _, FromRawFd as _, OwnedFd, RawFd};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, OnceLock, PoisonError};

use laravel::str::Uuid;
use nix::sys::signal::{SigSet, SigmaskHow};
use rustix::io::{FdFlags, fcntl_setfd};
use rustix::net::{SendFlags, bind, getsockname, listen, send, sockopt};
use rustix::process::{Signal, getpid, kill_process};
use tokio::sync::watch;

/// Set for a command that was handed to the chosen version, so that it isn't handed on again. It's where the starter is.
pub const HANDED: &str = "COMPONENTOR_HANDED";
/// Set for a version that a starter began, so that it doesn't start another one. It's where the starter is.
pub const LINKED: &str = "COMPONENTOR_LINKED";
/// The switch that a starter couldn't do and couldn't write down either, such as on a full disk. The version that it began
/// instead does that when it can, and doesn't make way for it.
pub const LEFT: &str = "COMPONENTOR_LEFT_SWITCH";
/// The numbers of two open sockets that the site can listen on, for IPv4 and for IPv6, if the computer has that. The
/// starter keeps them, and gives the same ones to every version, so visitors who come while the version changes wait in the
/// same line. It doesn't know the site's settings, so the first version chooses the address.
pub const SOCKETS: &str = "COMPONENTOR_SOCKETS";
pub const STOP: &str = "stop";
pub const LISTENING: &str = "listening";
pub const CHANGE: &str = "change";
pub const OPEN: &str = "open";
pub const LEAVE: &str = "leave";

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
static OPENED: LazyLock<watch::Sender<bool>> = LazyLock::new(|| watch::channel(false).0);
static LEAVING: LazyLock<watch::Sender<bool>> = LazyLock::new(|| watch::channel(false).0);
/// Those that the starter gave, until this server listens.
static GIVEN: Mutex<Vec<OwnedFd>> = Mutex::new(Vec::new());
static IS_GIVEN: OnceLock<()> = OnceLock::new();

/// Take the sockets that the starter gave. Called once, by a site, while there is one thread and nothing else is open.
pub fn take_sockets() {
    let Some(given) = std::env::var(SOCKETS).ok().filter(|_| is_linked()) else {
        return;
    };
    // SAFETY: there is one thread. Another program that this one starts must not take the numbers for its own.
    unsafe { std::env::remove_var(SOCKETS) };
    let mut sockets = Vec::new();
    for number in given.split(' ').filter_map(|number| number.parse::<RawFd>().ok()) {
        // SAFETY: the starter opened them for this program, and this is the only place that takes them.
        let socket = unsafe { OwnedFd::from_raw_fd(number) };
        // Not for the programs that this one starts. They would keep the port.
        if fcntl_setfd(&socket, FdFlags::CLOEXEC).is_err() {
            return;
        }
        sockets.push(socket);
    }
    if !sockets.is_empty() {
        *GIVEN.lock().unwrap_or_else(PoisonError::into_inner) = sockets;
        let _ = IS_GIVEN.set(());
    }
}

/// Whether the starter can change the version while the site runs.
#[must_use]
pub fn is_handed_over() -> bool {
    IS_GIVEN.get().is_some()
}

/// Listen on the site's socket. It may have an address already, from the version before. Then that one stays, because a
/// starter has one for as long as it runs.
///
/// # Errors
///
/// Fails when none of the addresses can be used.
pub fn listen_on(addresses: impl IntoIterator<Item = SocketAddr>) -> std::io::Result<TcpListener> {
    let sockets = std::mem::take(&mut *GIVEN.lock().unwrap_or_else(PoisonError::into_inner));
    let mut free = Vec::new();
    for (socket, is_ipv4) in sockets.into_iter().zip([true, false]) {
        if SocketAddr::try_from(getsockname(&socket)?)?.port() != 0 {
            // It listens already, unless the one that gave it the address was cut off just then.
            listen(&socket, 1024)?;
            return Ok(TcpListener::from(socket));
        }
        free.push((is_ipv4, socket));
    }
    let mut last = std::io::ErrorKind::AddrNotAvailable.into();
    for address in addresses {
        let Some(at) = free.iter().position(|(is_ipv4, _)| *is_ipv4 == address.is_ipv4()) else {
            continue;
        };
        let socket = &free[at].1;
        let tried = sockopt::set_socket_reuseaddr(socket, true)
            .and_then(|()| bind(socket, &address))
            .and_then(|()| listen(socket, 1024));
        match tried {
            Ok(()) => return Ok(TcpListener::from(free.swap_remove(at).1)),
            Err(error) => last = error.into(),
        }
    }
    Err(last)
}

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
                Ok(line) if line == OPEN => {
                    OPENED.send_replace(true);
                }
                Ok(line) if line == LEAVE => {
                    LEAVING.send_replace(true);
                }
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

/// Completes when this server may take visitors.
pub async fn opened() {
    let _ = OPENED.subscribe().wait_for(|opened| *opened).await;
}

/// Completes when another version takes the visitors.
pub async fn leaving() {
    let _ = LEAVING.subscribe().wait_for(|leaving| *leaving).await;
}

/// Whether another version has taken the visitors, and this one only finishes what is in progress.
#[must_use]
pub fn is_leaving() -> bool {
    *LEAVING.borrow()
}

/// Ask the starter to look at what is written down. It may be busy with just that, so this doesn't wait for it, and is said
/// again as long as there's a reason.
pub fn say_change() {
    if let Some(starter) = STARTER.get() {
        let starter = starter.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = send(&*starter, format!("{CHANGE}\n").as_bytes(), SendFlags::DONTWAIT);
    }
}

/// Tell the starter where the site can be asked for pages.
pub fn say_listening(address: &str, host: &str) {
    if let Some(starter) = STARTER.get() {
        let mut starter = starter.lock().unwrap_or_else(PoisonError::into_inner);
        // A starter that is gone has said so, too.
        let _ = writeln!(starter, "{LISTENING} {address} {host}");
    }
}
