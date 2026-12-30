//! What the server does when it's started as one of the two programs (record 0018, Decision 2).
//!
//! Both do the same first: hide, close what isn't theirs, and put up the walls. Only then do they read the plugin.
#![allow(unsafe_code)]

mod compile;
mod conversation;
mod engine;
mod run;
pub mod walls;

use std::ffi::OsStr;
use std::fs::File;
use std::io;
use std::mem::ManuallyDrop;
use std::os::fd::FromRawFd as _;
use std::process;

/// The server's own program compiles a plugin when it's asked for this, with the version of the server after it.
pub const COMPILE: &str = "plugin-compiler";
/// And it runs one when it's asked for this.
pub const RUN: &str = "plugin-program";
/// How a program ends that isn't of the version it was asked for.
pub const OTHER_VERSION: i32 = 3;

/// Do the work and end the program, if that is what this program was started for. It must be the first thing that a
/// program does, before it reads any settings.
///
/// `version` is the program's own. A server says its version too: when the program on the disk is another one by now,
/// after an upgrade while the server runs, it does nothing and ends with [`OTHER_VERSION`].
pub fn run_if_asked(version: &str) {
    let mut arguments = std::env::args_os().skip(1);
    let work = match arguments.next() {
        Some(first) if first == COMPILE => compile::run,
        Some(first) if first == RUN => run::run,
        _ => return,
    };
    if arguments.next().as_deref() != Some(OsStr::new(version)) || arguments.next().is_some() {
        process::exit(OTHER_VERSION);
    }
    if let Err(error) = work() {
        eprintln!("{error}");
        process::exit(1);
    }
    process::exit(0);
}

/// What the server writes to this program. Read directly, so that nothing waits in between.
fn input() -> ManuallyDrop<File> {
    // SAFETY: it's open for as long as the program runs, and never closed here.
    ManuallyDrop::new(unsafe { File::from_raw_fd(0) })
}

fn output() -> ManuallyDrop<File> {
    // SAFETY: as above.
    ManuallyDrop::new(unsafe { File::from_raw_fd(1) })
}

/// A mistake of ours in one thread mustn't leave a call without an answer. So it ends the program, and the server
/// starts another.
fn end_at_a_mistake() {
    let say = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |about| {
        say(about);
        process::abort();
    }));
}

fn other(error: impl std::fmt::Display) -> io::Error {
    io::Error::other(error.to_string())
}
