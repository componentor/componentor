//! What a program has used, seen from the server. The second of the two clocks (record 0018, Decision 7), which doesn't
//! trust anything that happens in the program.
#![allow(unsafe_code)]

use std::time::Duration;

/// What the program has used of the processor since it began. The number must be of a program that nobody has waited for
/// yet, because the system may give it to another one afterwards.
#[cfg(target_os = "linux")]
pub fn processor_time(program: u32) -> Option<Duration> {
    let mut clock = 0;
    let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: the system fills in the room that it's given.
    unsafe {
        if libc::clock_getcpuclockid(program.cast_signed(), &raw mut clock) != 0
            || libc::clock_gettime(clock, &raw mut time) != 0
        {
            return None;
        }
    }
    Some(Duration::new(
        time.tv_sec.try_into().ok()?,
        time.tv_nsec.try_into().ok()?,
    ))
}

#[cfg(target_os = "macos")]
fn usage(program: u32) -> Option<libc::rusage_info_v4> {
    // SAFETY: all of it are numbers, and the system fills them in.
    unsafe {
        let mut usage: libc::rusage_info_v4 = std::mem::zeroed();
        let answer = libc::proc_pid_rusage(program.cast_signed(), libc::RUSAGE_INFO_V4, (&raw mut usage).cast());
        (answer == 0).then_some(usage)
    }
}

#[cfg(target_os = "macos")]
#[allow(deprecated)] // In favor of a crate of its own, for one question.
pub fn processor_time(program: u32) -> Option<Duration> {
    let usage = usage(program)?;
    let mut base = libc::mach_timebase_info { numer: 0, denom: 0 };
    // SAFETY: as above.
    unsafe {
        libc::mach_timebase_info(&raw mut base);
    }
    // These two are in the ticks of the processor, unlike what the name of the first one says elsewhere.
    let ticks = usage.ri_user_time + usage.ri_system_time;
    let time = u128::from(ticks) * u128::from(base.numer) / u128::from(base.denom.max(1));
    Some(Duration::from_nanos(time.try_into().ok()?))
}

/// How much memory it has. On Linux the program has a limit too, which it puts up itself before the plugin is there.
#[cfg(target_os = "macos")]
pub fn memory(program: u32) -> Option<u64> {
    usage(program).map(|usage| usage.ri_phys_footprint)
}

#[cfg(target_os = "linux")]
pub fn memory(program: u32) -> Option<u64> {
    let sizes = std::fs::read_to_string(format!("/proc/{program}/statm")).ok()?;
    let pages: u64 = sizes.split(' ').nth(1)?.parse().ok()?;
    // SAFETY: it only asks for a number.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    Some(pages * u64::try_from(page).ok()?)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub const fn memory(_: u32) -> Option<u64> {
    None
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub const fn processor_time(_: u32) -> Option<Duration> {
    None
}

/// The processor time of a program that nobody calls hardly grows, and that of one that works is about the time that
/// passes. How much it may use for its calls, with room for reading and writing messages.
pub fn most(allowed: Duration) -> Duration {
    allowed * 2 + Duration::from_millis(200)
}

/// The same for one that has no call at all.
pub fn most_without_calls(since: Duration) -> Duration {
    since / 10 + Duration::from_millis(200)
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    #[test]
    fn it_sees_what_a_program_uses() {
        let own = std::process::id();
        let (before, begun) = (processor_time(own).unwrap(), Instant::now());
        while processor_time(own).unwrap().saturating_sub(before) < Duration::from_millis(50) {
            assert!(begun.elapsed() < Duration::from_secs(20), "{before:?}");
        }
        // Other tests run at the same time in this program, on every processor.
        let used = processor_time(own).unwrap().saturating_sub(before);
        assert!(used < begun.elapsed() * 200, "{used:?}");
        let memory = memory(own).unwrap();
        assert!(memory > 100_000 && memory < 100 << 30, "{memory}");
    }
}
