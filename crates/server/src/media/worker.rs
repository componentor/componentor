//! Making the copies of a picture, in a program of its own (record 0009, "As built").
//!
//! A stranger's file can end the program that reads it, whatever we check before. So the server starts itself again with
//! nothing to do but this one picture, and gives it nothing but the file: no settings, no secrets and no connections.
//! When that program ends without an answer, takes too much memory or never ends, the person reads that this picture
//! didn't work, and the site goes on.

use std::io;
use std::path::PathBuf;
use std::process::{ExitStatus, Stdio};
use std::sync::OnceLock;
use std::time::Duration;

use componentor_pictures::worker::{self, ARGUMENT, OTHER_VERSION};
use componentor_pictures::{LEAST_MEMORY, Limits, Made, Refused};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::process::Command;
use tokio::time::timeout;

use super::memory;
use crate::contact::VERSION;

/// The program stops by itself when its time is over. If it doesn't, it's stopped this much later.
const MORE_TIME: Duration = Duration::from_secs(5);
/// More bytes than all the copies of a picture ever have.
const LONGEST_ANSWER: u64 = 80_000_000;

/// Held alone while a program is started. Tests with several sites in one program have it shared while they need a lock on
/// a file for themselves.
///
/// A new program has all open files of this one for a moment, until it runs code of its own. The locks on them last as
/// long. So without this, a site that a test has stopped could still seem to run.
#[doc(hidden)]
pub static STARTING_PROGRAMS: tokio::sync::RwLock<()> = tokio::sync::RwLock::const_new(());

static PROGRAM: OnceLock<PathBuf> = OnceLock::new();

/// Use another program than this one. Only tests need it, because they are programs of their own.
#[doc(hidden)]
pub fn use_program(path: PathBuf) {
    let _ = PROGRAM.set(path);
}

fn program() -> io::Result<PathBuf> {
    if let Some(program) = PROGRAM.get() {
        return Ok(program.clone());
    }
    // This one is there also after a newer server has taken its place on the disk. Elsewhere, the newer one would start.
    // It ends at once, because it's asked for this version.
    if cfg!(target_os = "linux") {
        return Ok(PathBuf::from("/proc/self/exe"));
    }
    std::env::current_exe()
}

/// Make the copies of a file. The memory for it is what is free now.
pub async fn make(file: &[u8], limits: &Limits) -> Result<Made, Refused> {
    let Some(free) = memory::for_a_picture() else {
        tracing::warn!("there is too little memory to make the copies of a picture");
        return Err(Refused::NoMemory);
    };
    let limits = Limits {
        memory: limits.memory.min(free),
        ..limits.clone()
    };
    let question = worker::question(&limits, file.len() as u64);
    match program() {
        Ok(program) => {
            let time = limits.time + MORE_TIME;
            let made = run(Command::new(program), &question, file, time, memory::runs_out()).await;
            // A picture that is too heavy with so little isn't too heavy soon, so nobody has to make it smaller.
            made.map_err(|refused| match refused {
                Refused::TooHeavy { .. } if limits.memory < LEAST_MEMORY => Refused::NoMemory,
                refused => refused,
            })
        }
        Err(error) => Err(failed(&error)),
    }
}

/// The server's own trouble. The person can only try again.
fn failed(error: &io::Error) -> Refused {
    tracing::error!(%error, "the program that makes the copies of a picture couldn't be started");
    Refused::NoMemory
}

async fn run(
    mut command: Command,
    question: &[u8],
    file: &[u8],
    time: Duration,
    runs_out: impl Future<Output = ()>,
) -> Result<Made, Refused> {
    command
        .args([ARGUMENT, VERSION])
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        // What it says when it breaks down is in the server's own log.
        .stderr(Stdio::inherit())
        // Also when the server itself stops, or nobody waits any more.
        .kill_on_drop(true);
    // Programs on Windows don't start without it.
    if let Some(root) = std::env::var_os("SystemRoot") {
        command.env("SystemRoot", root);
    }
    #[cfg(unix)]
    crate::updates::link::leave_signals_as_usual(&mut command);
    let mut child = {
        let _alone = STARTING_PROGRAMS.write().await;
        command.spawn().map_err(|error| failed(&error))?
    };
    let (Some(mut to), Some(from)) = (child.stdin.take(), child.stdout.take()) else {
        return Err(Refused::NoMemory);
    };
    let answer = timeout(time, async {
        // If it has ended already, there is no answer either, and that says enough.
        let _ = async {
            to.write_all(question).await?;
            to.write_all(file).await?;
            to.flush().await
        }
        .await;
        let mut answer = Vec::new();
        from.take(LONGEST_ANSWER + 1).read_to_end(&mut answer).await?;
        io::Result::Ok(answer)
    });
    let answer = tokio::select! {
        answer = answer => Some(answer),
        () = runs_out => None,
    };
    // It's gone before the next one begins, with its memory and its file.
    let killed = child.start_kill();
    let status = child.wait().await;
    drop(to);
    let Some(answer) = answer else {
        tracing::warn!(
            ?killed,
            "the memory ran out while the copies of a picture were made, so that was stopped"
        );
        return Err(Refused::NoMemory);
    };
    let Ok(answer) = answer else {
        tracing::warn!(?killed, "the copies of a picture took too long, and were stopped");
        return Err(Refused::TooSlow);
    };
    let answer = answer.ok().filter(|answer| answer.len() as u64 <= LONGEST_ANSWER);
    let answer = answer.and_then(worker::answer);
    answer.unwrap_or_else(|| {
        if matches!(&status, Ok(status) if status.code() == Some(OTHER_VERSION)) {
            tracing::error!(
                "The program on the disk isn't version {VERSION} any more, which still runs. Pictures can be uploaded \
                 again after a restart."
            );
            return Err(Refused::NoMemory);
        }
        let status = status.map_or_else(|error| error.to_string(), |status: ExitStatus| status.to_string());
        tracing::warn!(
            status,
            "the program that makes the copies of a picture ended without an answer"
        );
        Err(Refused::NoMemory)
    })
}

#[cfg(all(test, unix))]
mod tests {
    use std::future::pending;
    use std::time::{Duration, Instant};

    use componentor_pictures::{Limits, Refused};
    use tokio::process::Command;

    use super::{run, worker};

    /// What becomes of a picture when the program that makes it does this instead.
    async fn with(script: &str) -> Refused {
        let mut command = Command::new("/bin/sh");
        command.arg("-c").arg(script);
        // More than a pipe holds, so that the server is still writing.
        let file = vec![b'x'; 2_000_000];
        let question = worker::question(&Limits::default(), file.len() as u64);
        let since = Instant::now();
        let refused = run(command, &question, &file, Duration::from_secs(2), pending())
            .await
            .unwrap_err();
        assert!(since.elapsed() < Duration::from_secs(20), "{script}");
        refused
    }

    #[tokio::test]
    async fn a_program_that_breaks_down_costs_one_picture() {
        for script in [
            "kill -9 $$",
            "head -c 1000 >/dev/null; kill -SEGV $$",
            "cat >/dev/null & echo half an answer",
            "exit 0",
            "exit 3",
        ] {
            assert_eq!(with(script).await, Refused::NoMemory, "{script}");
        }
    }

    /// It takes the whole file and never says anything, or doesn't even do that.
    #[tokio::test]
    async fn a_program_that_never_ends_is_stopped() {
        for script in ["head -c 2000000 >/dev/null; exec sleep 600", "exec sleep 600"] {
            assert_eq!(with(script).await, Refused::TooSlow, "{script}");
        }
    }

    /// Before the system stops something, which could be the server.
    #[tokio::test]
    async fn a_program_is_stopped_when_the_memory_runs_out() {
        let mut command = Command::new("/bin/sh");
        command.arg("-c").arg("exec sleep 600");
        let since = Instant::now();
        let soon = tokio::time::sleep(Duration::from_millis(200));
        let refused = run(command, &[], &[], Duration::from_secs(60), soon).await.unwrap_err();
        assert_eq!(refused, Refused::NoMemory);
        assert!(since.elapsed() < Duration::from_secs(30));
    }

    #[tokio::test]
    async fn a_program_that_is_not_there_is_our_own_trouble() {
        let nothing = Command::new("/this/is/not/there");
        let refused = run(nothing, &[], &[], Duration::from_secs(2), pending())
            .await
            .unwrap_err();
        assert_eq!(refused, Refused::NoMemory);
    }

    /// The server's settings have the key of the site and the way into its database.
    #[tokio::test]
    async fn it_gets_no_settings() {
        assert!(std::env::vars_os().any(|(name, _)| name.to_string_lossy().starts_with("CARGO")));
        let folder = tempfile::tempdir().unwrap();
        let said = folder.path().join("said");
        with(&format!("export > {}", said.display())).await;
        let said = std::fs::read_to_string(said).unwrap();
        // The shell makes some of its own.
        let own = ["PWD", "OLDPWD", "SHLVL", "PATH", "_", "__CF_USER_TEXT_ENCODING"];
        for line in said.lines() {
            let name = line.trim_start_matches("export ").trim_start_matches("declare -x ");
            assert!(own.contains(&name.split('=').next().unwrap()), "{line}");
        }
    }
}
