//! What a program does to itself before it reads a stranger's file (see `worker`).
#![allow(unsafe_code)]

use std::time::Duration;

use crate::place;

/// How much longer than its time a program may use the processor. The server stops it before that.
#[cfg(unix)]
const BESIDES: Duration = Duration::from_secs(30);

/// When the memory of a computer or a container runs out, Linux stops the program that has the most points here. Every
/// program may give itself more, and none can have more than this.
pub fn begin() {
    #[cfg(target_os = "linux")]
    let _ = std::fs::write("/proc/self/oom_score_adj", "1000");
    // Only now, because the line above isn't possible afterwards.
    hide();
}

/// Let no other program of the same user read this one's memory or the settings that it was started with (Linux). A
/// stranger's file that took over the program that reads it would look there first.
pub fn hide() {
    #[cfg(target_os = "linux")]
    // SAFETY: it only sets a flag of this program.
    unsafe {
        libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0);
    }
}

/// Give large pieces of memory back to the system as soon as they are free (Linux). Otherwise the C library learns from
/// the first large file that is dropped, and keeps up to twice as much as that for the next ones. A small server then has
/// too little left for the program that makes the copies.
pub fn keep_little() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: it only sets a number that the library reads when memory is asked for.
    unsafe {
        libc::mallopt(libc::M_MMAP_THRESHOLD, 256 * 1024);
    }
}

/// Take no more than this from now on. Whoever asks for more memory gets none, and that ends the program.
pub fn limit(memory: u64, time: Duration) {
    place::limit(memory);
    #[cfg(unix)]
    {
        // What it has in memory isn't written to a file when it breaks down.
        at_most(libc::RLIMIT_CORE, 0);
        // All that it can write to, except for what is in a file.
        #[cfg(target_os = "linux")]
        at_most(libc::RLIMIT_DATA, memory);
        at_most(libc::RLIMIT_CPU, time.saturating_add(BESIDES).as_secs().max(1));
    }
    #[cfg(not(unix))]
    let _ = time;
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
type Kind = libc::__rlimit_resource_t;
#[cfg(all(unix, not(all(target_os = "linux", target_env = "gnu"))))]
type Kind = libc::c_int;

#[cfg(unix)]
fn at_most(kind: Kind, most: u64) {
    let mut now = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: the system only writes to `now`, and then only reads it.
    unsafe {
        if libc::getrlimit(kind, &raw mut now) == 0 {
            now.rlim_max = now.rlim_max.min(most);
            now.rlim_cur = now.rlim_cur.min(now.rlim_max);
            libc::setrlimit(kind, &raw const now);
        }
    }
}
