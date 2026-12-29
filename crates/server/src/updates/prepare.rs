//! Putting a new version beside the others, while the site runs. Nothing here changes which one the site uses.

use std::fs::{self, File};
use std::io;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use componentor_migrations::Release;
use componentor_releases::{PROGRAM, Platform, Published, unpack};
use tokio::process::Command;

use super::Updates;
use super::programs::{ABOUT, About, Programs, State, What, Why, own_program, this};
use super::source::{Heard, check};
use crate::backup::place::{free, private_file, size};
use crate::media::worker::STARTING_PROGRAMS;

const ARCHIVE: &str = "archive.tar.gz";
/// How much an unpacked archive takes, with the archive itself, as a multiple of it. They hold two to three times as
/// much.
const ROOM: u64 = 6;
/// How long a program has to say what it is. That takes a moment, but a Mac first looks through each program that is new to
/// it, one after another, and that is part of this time. While somebody builds programs there, it's minutes. The site goes
/// on meanwhile, so this is only for a program that never answers.
const TO_SAY: Duration = Duration::from_mins(30);

/// How far it has come, for the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Now {
    /// In hundredths.
    Fetching(u8),
    Checking,
    /// Until nobody uploads anything and no backup is made.
    Waiting,
    /// The site is about to stop.
    Changing,
}

impl Now {
    /// The end of the name of its text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fetching(_) => "fetching",
            Self::Checking => "checking",
            Self::Waiting => "waiting",
            Self::Changing => "changing",
        }
    }
}

/// Whether the disk has room for a release and for a copy of this program, as far as they aren't there. Looked at before
/// anything is written, because the site needs the disk too.
pub(super) async fn has_room(programs: &Programs, release: &Published) -> Result<(), Why> {
    let state = read(programs)?;
    let mut needed = 0;
    if !is_whole(programs, &state, release.version).await? {
        let file = Platform::this().and_then(|platform| release.file(platform));
        needed += file.map_or(0, |file| file.size.saturating_mul(ROOM));
    }
    if !is_whole(programs, &state, this()).await? {
        let own = own_program().and_then(fs::metadata);
        needed += own.map_or(0, |own| own.len());
    }
    match free(programs.folder()).filter(|free| *free < needed) {
        Some(free) => {
            let detail = format!("it needs about {}, and {} are free", size(needed), size(free));
            Err(Why::new(What::NoRoom, detail))
        }
        None => Ok(()),
    }
}

/// Make sure that a release is in the folder, whole and able to run here. Only one server of a folder does this at a
/// time: `alone` is its lock.
pub(super) async fn prepare(
    programs: &Programs,
    release: &Published,
    updates: &Updates,
    say: &(dyn Fn(Now) + Send + Sync),
    alone: File,
) -> Result<(), Why> {
    let version = release.version;
    let state = read(programs)?;
    if is_whole(programs, &state, version).await? {
        return Ok(());
    }
    let platform = Platform::this();
    let file = platform.and_then(|platform| Some((platform, release.file(platform)?.clone())));
    let Some((platform, file)) = file else {
        return Err(Why::new(What::WrongProgram, "it isn't made for this kind of computer"));
    };
    let on_disk = |error: io::Error| Why::of_disk(&error);
    let folder = programs.new_folder().map_err(on_disk)?;
    let archive = folder.join(ARCHIVE);
    let mut to = private_file(&archive).map_err(on_disk)?;
    let heard: Heard<'_> = &|part| say(Now::Fetching(part));
    heard(0);
    updates.source.fetch(version, platform, &file, &mut to, heard).await?;
    say(Now::Checking);
    // Linux doesn't start a program that somebody has open to write, and a program that starts meanwhile would have it open.
    let still = STARTING_PROGRAMS.read().await;
    let done = {
        let (folder, programs) = (folder.clone(), programs.clone());
        tokio::task::spawn_blocking(move || {
            check(&to, &file)?;
            drop(to);
            let from = File::open(&archive).map_err(on_disk)?;
            unpack(from, version, &folder).map_err(|error| match error.kind() {
                io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof => {
                    Why::new(What::WrongFile, error.to_string())
                }
                _ => Why::of_disk(&error),
            })?;
            fs::remove_file(&archive).map_err(on_disk)?;
            Ok(programs)
        })
    };
    let programs = done.await.map_err(|error| Why::new(What::Other, error.to_string()))??;
    drop(still);
    let new = folder.join(PROGRAM);
    if updates.needs_mac_signature {
        is_from_the_same_company(&new).await?;
    }
    let about = about(&new).await?;
    if about.version != version || about.database != release.database {
        return Err(Why::new(What::WrongProgram, "it says that it's another version"));
    }
    let kept = tokio::task::spawn_blocking(move || {
        // Until here, so that nobody else empties the folder.
        let _alone = alone;
        programs.keep(version, &folder)
    });
    kept.await
        .map_err(|error| Why::new(What::Other, error.to_string()))?
        .map_err(on_disk)
}

pub(super) fn read(programs: &Programs) -> Result<State, Why> {
    match programs.read() {
        Ok(state) => Ok(state.unwrap_or_else(State::first)),
        Err(error) => Err(Why::of_disk(&error)),
    }
}

pub(super) async fn is_whole(programs: &Programs, state: &State, version: Release) -> Result<bool, Why> {
    let (programs, state) = (programs.clone(), state.clone());
    tokio::task::spawn_blocking(move || programs.is_still_whole(&state, version))
        .await
        .map_err(|error| Why::new(What::Other, error.to_string()))
}

/// Run a program to its end. While it starts, it has our open files, and the locks on them.
async fn output(command: &mut Command) -> io::Result<std::process::Output> {
    #[cfg(unix)]
    super::link::leave_signals_as_usual(command);
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = {
        let _alone = STARTING_PROGRAMS.write().await;
        command.spawn()?
    };
    child.wait_with_output().await
}

/// Ask a program what it is. It gets none of the site's settings, and has nothing else to do.
pub(super) async fn about(program: &Path) -> Result<About, Why> {
    let failed = |detail: String| Why::new(What::WrongProgram, detail);
    let mut asked = Command::new(program);
    asked.arg(ABOUT).env_clear().stdin(Stdio::null()).kill_on_drop(true);
    let answer = tokio::time::timeout(TO_SAY, output(&mut asked))
        .await
        .map_err(|_| failed("it doesn't answer".into()))?
        .map_err(|error| failed(error.to_string()))?;
    if !answer.status.success() {
        let said = String::from_utf8_lossy(&answer.stderr);
        return Err(failed(format!(
            "{}. {}",
            answer.status,
            said.chars().take(400).collect::<String>()
        )));
    }
    serde_json::from_slice(&answer.stdout).map_err(|_| failed("it doesn't say what it is".into()))
}

/// Start each of these versions once, while the site still runs. The starter gives a version two minutes, and what a Mac
/// needs before the first start isn't the version's fault. Whether they work is for the starter to see.
pub(super) async fn start_once(programs: &Programs, versions: [Release; 2]) {
    let Ok(state) = read(programs) else { return };
    for version in versions {
        // One that somebody changed isn't started, here either.
        if is_whole(programs, &state, version).await.unwrap_or_default() {
            let _ = about(&programs.program(version)).await;
        }
    }
}

/// On a Mac, the new program must be signed, and by the same company as this one. One that nobody has signed as a
/// company, such as one that somebody built, is only followed by our signature on the list.
async fn is_from_the_same_company(program: &Path) -> Result<(), Why> {
    let failed = |detail: &str| Why::new(What::WrongProgram, detail);
    let mut verify = Command::new("/usr/bin/codesign");
    let verified = output(verify.args(["--verify", "--strict"]).arg(program))
        .await
        .map_err(|error| failed(&error.to_string()))?;
    if !verified.status.success() {
        return Err(failed("its signature for the Mac isn't right"));
    }
    let this = own_program().map_err(|error| failed(&error.to_string()))?;
    match (company(&this).await, company(program).await) {
        (Some(ours), theirs) if theirs.as_ref() != Some(&ours) => {
            Err(failed("it isn't signed for the Mac by the same company"))
        }
        _ => Ok(()),
    }
}

async fn company(program: &Path) -> Option<String> {
    let mut display = Command::new("/usr/bin/codesign");
    let said = output(display.args(["--display", "--verbose=2"]).arg(program))
        .await
        .ok()?;
    let said = String::from_utf8_lossy(&said.stderr).into_owned();
    let team = said.lines().find_map(|line| line.strip_prefix("TeamIdentifier="))?;
    (team != "not set").then(|| team.to_owned())
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;

    /// As on a Mac that has a long line of new programs to look through before this one.
    #[tokio::test]
    async fn a_program_that_begins_late_is_still_heard() {
        let folder = tempfile::tempdir().unwrap();
        let (program, may_begin) = (folder.path().join("program"), folder.path().join("may-begin"));
        let about_it = r#"{"version":"0.5.1","database":"0.5.0","usable_from":"0.4.0","beside":"0.4.0","keys":1}"#;
        let script = format!(
            "#!/bin/sh\nuntil [ -e '{}' ]; do /bin/sleep 0.05; done\necho '{about_it}'\n",
            may_begin.display()
        );
        fs::write(&program, script).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();

        let asked = tokio::spawn(async move { about(&program).await });
        // Until it runs and has its limit. The clock only goes on when the test says so, as long as this never rests.
        for _ in 0..100 {
            tokio::task::yield_now().await;
        }
        tokio::time::pause();
        tokio::time::advance(Duration::from_mins(20)).await;
        for _ in 0..100 {
            tokio::task::yield_now().await;
        }
        assert!(!asked.is_finished(), "it isn't given up");
        fs::write(may_begin, "").unwrap();
        while !asked.is_finished() {
            tokio::task::yield_now().await;
        }
        assert_eq!(asked.await.unwrap().unwrap().version, "0.5.1".parse().unwrap());
    }
}
