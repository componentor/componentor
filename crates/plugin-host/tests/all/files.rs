//! Which file is started for a plugin. The other tests start the file that they want.

use std::fs;
use std::io::{BufRead as _, BufReader, ErrorKind, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use crate::support::{PROGRAM, plugin_file};

/// Start a server from this folder, change something there, and hear what its plugin answers.
fn served(folder: &Path, change: impl FnOnce(&Path)) -> String {
    let file = folder.join("server");
    fs::copy(PROGRAM, &file).unwrap();
    let mut command = Command::new(&file);
    command.arg("server").arg(plugin_file()).arg(folder.join("code"));
    command.stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut server = loop {
        match command.spawn() {
            // On Linux, a program that another test starts right now has the new file open for writing, for a moment.
            Err(error) if error.kind() == ErrorKind::ExecutableFileBusy => thread::sleep(Duration::from_millis(10)),
            started => break started.unwrap(),
        }
    };
    change(&file);
    let mut to = server.stdin.take().unwrap();
    to.write_all(b"x").unwrap();
    let mut said = String::new();
    BufReader::new(server.stdout.take().unwrap())
        .read_line(&mut said)
        .unwrap();
    let (_, answer) = said.trim().split_once(' ').unwrap();
    drop(to);
    assert!(server.wait().unwrap().success());
    answer.to_owned()
}

#[test]
fn the_server_starts_itself() {
    let folder = tempfile::tempdir().unwrap();
    let answer = served(folder.path(), |_| {});
    assert!(answer.starts_with('"'), "{answer}");
}

/// Linux still has the file that it runs, after an update has put another one in its place.
#[cfg(target_os = "linux")]
#[test]
fn it_starts_itself_also_after_an_update() {
    let folder = tempfile::tempdir().unwrap();
    let update = |file: &Path| {
        fs::remove_file(file).unwrap();
        fs::write(file, "something else").unwrap();
    };
    let answer = served(folder.path(), update);
    assert!(answer.starts_with('"'), "{answer}");
}
