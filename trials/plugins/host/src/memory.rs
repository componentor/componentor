//! How much memory a program has, as the system counts it.

use crate::wire::Memory;

/// Opened before the walls are up, and read again and again.
pub struct Gauge {
    #[cfg(target_os = "linux")]
    file: Option<std::fs::File>,
}

impl Gauge {
    pub fn new() -> Self {
        Self {
            #[cfg(target_os = "linux")]
            file: std::fs::File::open("/proc/self/smaps_rollup").ok(),
        }
    }

    #[cfg(target_os = "linux")]
    pub fn read(&self) -> Memory {
        use std::io::{Read as _, Seek as _};
        let mut text = String::new();
        if let Some(mut file) = self.file.as_ref() {
            let _ = file.rewind();
            let _ = file.read_to_string(&mut text);
        }
        let of = |names: &[&str]| {
            text.lines()
                .filter_map(|line| line.split_once(':'))
                .filter(|(name, _)| names.contains(name))
                .filter_map(|(_, value)| value.trim().trim_end_matches(" kB").parse::<u64>().ok())
                .sum::<u64>()
                * 1024
        };
        Memory {
            own: of(&["Private_Clean", "Private_Dirty", "Private_Hugetlb"]),
            share: of(&["Pss"]),
            all: of(&["Rss"]),
        }
    }

    /// `own` is the "footprint", which is also what Activity Monitor shows as Memory.
    #[cfg(target_os = "macos")]
    #[allow(clippy::unused_self)]
    pub fn read(&self) -> Memory {
        // SAFETY: the system fills in the room that it's given.
        unsafe {
            let mut usage: libc::rusage_info_v4 = std::mem::zeroed();
            libc::proc_pid_rusage(libc::getpid(), libc::RUSAGE_INFO_V4, (&raw mut usage).cast());
            Memory {
                own: usage.ri_phys_footprint,
                share: 0,
                all: usage.ri_resident_size,
            }
        }
    }
}

/// Give memory that was freed back to the system.
pub fn give_back() {
    // SAFETY: both only touch memory that nobody uses.
    unsafe {
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        libc::malloc_trim(0);
        #[cfg(target_os = "macos")]
        {
            unsafe extern "C" {
                fn malloc_zone_pressure_relief(zone: *mut libc::c_void, goal: usize) -> usize;
            }
            malloc_zone_pressure_relief(std::ptr::null_mut(), 0);
        }
    }
}

/// What a program that the server watches has now (macOS, where no limit does it).
#[cfg(target_os = "macos")]
pub fn of(pid: i32) -> u64 {
    // SAFETY: as above.
    unsafe {
        let mut usage: libc::rusage_info_v4 = std::mem::zeroed();
        libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V4, (&raw mut usage).cast());
        usage.ri_phys_footprint
    }
}
