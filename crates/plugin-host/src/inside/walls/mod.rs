//! What a program does to itself before it reads a plugin (record 0018, Decision 2).
//!
//! A plugin that broke out of the engine could do whatever its program can. So the program gives up everything that it
//! doesn't need, for good, while all code in it is still ours.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod mac;

use std::io;

use crate::wire::{Start, Wall, WallName};

/// How much a program may still do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    /// Compile, and never run what comes out.
    Compiling,
    /// Put finished code in place.
    Loading,
    /// Run it, and make no more code.
    Running,
}

/// Before anything else.
pub fn begin() {
    #[cfg(target_os = "linux")]
    linux::begin();
    close_the_rest();
}

/// Close everything that this program got open from the server, except for the three that it should have. The walls refuse
/// to open something new. They don't refuse what is open already, such as a database.
fn close_the_rest() {
    #[cfg(target_os = "linux")]
    if linux::close_from(3) {
        return;
    }
    // Every Unix lists them here.
    let Ok(open) = std::fs::read_dir("/dev/fd") else { return };
    let numbers: Vec<i32> = open
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
        .collect();
    for number in numbers.into_iter().filter(|number| *number > 2) {
        // SAFETY: nothing in this program has opened a file yet. The list itself is closed already.
        unsafe { libc::close(number) };
    }
}

/// Before any other thread is there.
#[must_use]
pub fn landlock() -> Wall {
    #[cfg(target_os = "linux")]
    let result = linux::landlock();
    #[cfg(not(target_os = "linux"))]
    let result = Err("only on Linux".to_owned());
    Wall::new(WallName::Landlock, result)
}

/// How much the whole program may take, and that it can't open or start anything.
pub fn limit(start: &Start) -> Vec<Wall> {
    // Linux counts the memory that the program can write to. A Mac has no such limit. The server watches too, on both.
    #[cfg(target_os = "linux")]
    let _ = at_most(libc::RLIMIT_DATA, start.memory);
    #[cfg(not(target_os = "linux"))]
    let _ = start.memory;
    if let Some(seconds) = start.processor {
        let _ = at_most(libc::RLIMIT_CPU, seconds);
    }
    // What it has in memory isn't written to a file when it breaks down.
    let _ = at_most(libc::RLIMIT_CORE, 0);
    let result = [
        ("files", libc::RLIMIT_NOFILE),
        ("programs", libc::RLIMIT_NPROC),
        ("sizes", libc::RLIMIT_FSIZE),
    ]
    .into_iter()
    .try_for_each(|(name, kind)| at_most(kind, 0).map_err(|error| format!("{name}: {error}")));
    vec![Wall::new(WallName::Limits, result.map(|()| String::new()))]
}

/// The strongest wall, for the whole program with all its threads.
#[must_use]
pub fn shut(filter: Filter) -> Vec<Wall> {
    #[cfg(target_os = "linux")]
    return linux::shut(filter);
    #[cfg(target_os = "macos")]
    return if filter == Filter::Running {
        // It's up already, and can't be made stronger. macOS has nothing that refuses new code.
        Vec::new()
    } else {
        vec![Wall::new(WallName::Sandbox, mac::sandbox())]
    };
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = filter;
        Vec::new()
    }
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
type Limited = libc::__rlimit_resource_t;
#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
type Limited = libc::c_int;

fn at_most(kind: Limited, most: u64) -> io::Result<()> {
    let mut now = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: the system only writes to `now`, and then only reads it.
    unsafe {
        if libc::getrlimit(kind, &raw mut now) != 0 {
            return Err(io::Error::last_os_error());
        }
        now.rlim_max = now.rlim_max.min(most);
        now.rlim_cur = now.rlim_cur.min(now.rlim_max);
        if libc::setrlimit(kind, &raw const now) != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}
