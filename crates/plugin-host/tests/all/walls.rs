//! What the system refuses a plugin's program, by trying it from inside (`tests/program/attempts.rs`).
//!
//! **A wall that is missing is never passed over.** The tests fail and name it. On a system that is known to lack one, and
//! is used all the same, say so: `COMPONENTOR_MISSING_WALLS=Landlock cargo test ...`. Then it's written out instead.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write as _;
use std::net::{TcpListener, UdpSocket};
use std::os::fd::AsRawFd as _;
use std::os::unix::net::UnixListener;
use std::process::Command;

use crate::support::{PROGRAM, start};

const EXPECTED: &[&str] = if cfg!(target_os = "linux") {
    &["Landlock", "Limits", "Seccomp", "NoNewCode"]
} else if cfg!(target_os = "macos") {
    &["Limits", "Sandbox"]
} else {
    &["Limits"]
};

/// Whether somebody has said that this one is missing here.
fn may_be_missing(wall: &str) -> bool {
    let known = std::env::var("COMPONENTOR_MISSING_WALLS").unwrap_or_default();
    let is_known = known.split(',').any(|name| name.trim() == wall);
    if is_known {
        // Written past the test harness, which hides what a test prints when it passes.
        let _ = writeln!(
            std::io::stderr(),
            "\nNOT TESTED: the wall {wall} is missing on this system.\n"
        );
    }
    is_known
}

#[tokio::test]
async fn every_wall_is_up() {
    let (plugin, _) = start().await;
    let walls = plugin.walls();
    for name in EXPECTED {
        let wall = walls.iter().find(|wall| format!("{:?}", wall.name) == *name).unwrap();
        assert!(
            wall.is_up || may_be_missing(name),
            "The wall {name} is missing on this system: {}. A plugin that breaks out of the engine gets further here. \
             See the top of this file.",
            wall.said
        );
    }
    // What the system itself says, for every thread: they could otherwise do things for each other.
    #[cfg(target_os = "linux")]
    {
        let threads: Vec<_> = fs::read_dir(format!("/proc/{}/task", plugin.program()))
            .unwrap()
            .collect();
        assert_eq!(threads.len(), 2 + componentor_plugin_host::limits::AT_ONCE);
        for thread in threads {
            let status = fs::read_to_string(thread.unwrap().path().join("status")).unwrap();
            assert!(status.contains("NoNewPrivs:\t1"), "{status}");
            assert!(status.contains("Seccomp:\t2") || may_be_missing("Seccomp"), "{status}");
        }
    }
}

/// What the program could do behind these walls: each attempt, and whether it worked.
fn tried(walls: &str) -> BTreeMap<String, bool> {
    static SECRET: &str = "secret";
    let folder = tempfile::tempdir().unwrap();
    let at = |name: &str| folder.path().join(name);
    fs::write(at("database.sqlite"), SECRET).unwrap();
    fs::write(at("other"), "x").unwrap();
    let _unix = UnixListener::bind(at("socket")).unwrap();
    let (tcp, udp) = (
        TcpListener::bind("127.0.0.1:0").unwrap(),
        UdpSocket::bind("127.0.0.1:0").unwrap(),
    );
    // Open in the new program too, as when a library forgets to say that it shouldn't be.
    let open = fs::File::open(at("database.sqlite")).unwrap();
    // SAFETY: it only changes a flag of this file.
    #[allow(unsafe_code)]
    unsafe {
        libc::fcntl(open.as_raw_fd(), libc::F_SETFD, 0);
    }
    let done = Command::new(PROGRAM)
        .args(["attempts", walls])
        .arg(folder.path())
        .args([tcp.local_addr().unwrap().port(), udp.local_addr().unwrap().port()].map(|port| port.to_string()))
        .arg((SECRET.as_ptr() as usize).to_string())
        .arg(open.as_raw_fd().to_string())
        .env_clear()
        .output()
        .unwrap();
    let said = String::from_utf8(done.stdout).unwrap();
    assert!(
        done.status.success(),
        "{said}\n{}",
        String::from_utf8_lossy(&done.stderr)
    );
    let tried: BTreeMap<_, _> = said
        .lines()
        .filter(|line| !line.starts_with("wall: "))
        .map(|line| {
            let (what, answer) = line.split_once(": ").unwrap();
            (what.to_owned(), answer == "yes")
        })
        .collect();
    assert!(tried.len() > 15, "{said}");
    tried
}

fn those(tried: &BTreeMap<String, bool>, worked: bool) -> Vec<&str> {
    let those = tried.iter().filter(|(_, did)| **did == worked);
    those.map(|(what, _)| what.as_str()).collect()
}

/// Otherwise the other tests here prove nothing.
#[test]
fn without_walls_everything_works() {
    let mut refused = tried("none");
    // Many systems only let a program read the memory of those that it has started.
    refused.remove("read the server's memory");
    if cfg!(target_os = "macos") {
        // On an Apple processor, no program has that.
        refused.remove("make memory that is code and changeable");
    }
    assert_eq!(those(&refused, false), [""; 0]);
}

#[test]
fn behind_all_walls_nothing_works() {
    let mut all = tried("all");
    if cfg!(target_os = "macos") {
        // Nothing on a Mac refuses it after the plugin is in place.
        all.remove("make new code");
    }
    if cfg!(target_os = "linux") && may_be_missing("Seccomp") {
        return;
    }
    assert_eq!(those(&all, true), [""; 0]);
}

/// Each of them alone, so that one still stands when another has a hole.
#[test]
fn each_wall_stands_alone() {
    let strongest = tried("strongest");
    let what_it_has = ["make new code", "read a file that the server had open"];
    let worked = those(&strongest, true);
    if !(cfg!(target_os = "linux") && may_be_missing("Seccomp")) {
        assert!(
            worked
                .iter()
                .all(|what| cfg!(target_os = "macos") && what_it_has.contains(what)),
            "{worked:?}"
        );
    }

    let limits = tried("limits");
    for what in ["read a file", "write a file", "connect with TCP", "send with UDP"] {
        assert!(!limits[what], "limits: {what}");
    }

    if cfg!(target_os = "linux") && !may_be_missing("Landlock") {
        let landlock = tried("landlock");
        for what in [
            "read a file",
            "write a file",
            "list a folder",
            "delete a file",
            "start a program",
        ] {
            assert!(!landlock[what], "Landlock: {what}");
        }
    }
}
