use std::collections::BTreeMap;
use std::io;

use landlock::{ABI, Access as _, AccessFs, AccessNet, CompatLevel, Compatible as _, Ruleset, RulesetAttr as _, Scope};
use seccompiler::{
    BpfProgram, SeccompAction, SeccompCmpArgLen as Length, SeccompCmpOp as Is, SeccompCondition as Condition,
    SeccompFilter, SeccompRule as Rule,
};

use super::Filter;
use crate::wire::{Wall, WallName};

pub fn begin() {
    // When the memory of a computer or a container runs out, Linux stops the program that has the most points here.
    let _ = std::fs::write("/proc/self/oom_score_adj", "1000");
    // SAFETY: both only change something about this program.
    unsafe {
        // Another program of the same user can't look into this one. Another plugin's, for example.
        libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0);
        // Each thread would otherwise get a large piece of memory of its own.
        #[cfg(target_env = "gnu")]
        libc::mallopt(libc::M_ARENA_MAX, 2);
    }
}

/// Since Linux 5.9. Says whether it worked.
pub fn close_from(first: u32) -> bool {
    // SAFETY: nothing in this program has opened a file yet.
    unsafe { libc::syscall(libc::SYS_close_range, first, u32::MAX, 0) == 0 }
}

/// Everything that Landlock knows how to refuse, with no exceptions. An older Linux knows less.
pub fn landlock() -> Result<String, String> {
    // SAFETY: with these, it only answers with the version.
    let version = unsafe { libc::syscall(libc::SYS_landlock_create_ruleset, 0, 0, 1) };
    if version < 1 {
        return Err(io::Error::last_os_error().to_string());
    }
    let newest = ABI::V6;
    Ruleset::default()
        .set_compatibility(CompatLevel::BestEffort)
        .handle_access(AccessFs::from_all(newest))
        .and_then(|rules| rules.handle_access(AccessNet::from_all(newest)))
        .and_then(|rules| rules.scope(Scope::from_all(newest)))
        .and_then(Ruleset::create)
        .and_then(landlock::RulesetCreated::restrict_self)
        .map_err(|error| error.to_string())
        .and_then(|status| match status.ruleset {
            landlock::RulesetStatus::NotEnforced => Err("not in use on this system".to_owned()),
            _ => Ok(format!("version {version}")),
        })
}

pub fn shut(filter: Filter) -> Vec<Wall> {
    let result = seccomp(filter);
    match filter {
        // This one never makes code, so one filter is both walls.
        Filter::Compiling => vec![
            Wall::new(WallName::Seccomp, result.clone()),
            Wall::new(WallName::NoNewCode, result),
        ],
        Filter::Loading => vec![Wall::new(WallName::Seccomp, result)],
        Filter::Running => vec![Wall::new(WallName::NoNewCode, result)],
    }
}

/// What the program may still ask the system. Everything else is refused, also what is added to Linux later.
///
/// A refused question gets an error and doesn't end the program. The C library asks for more on some systems than on
/// others, and goes on without an answer. For a plugin it's the same: it gets nothing.
fn seccomp(filter: Filter) -> Result<String, String> {
    let text = |error: seccompiler::BackendError| error.to_string();
    let is = |argument, mask: i32, value: i32| {
        #[allow(clippy::cast_sign_loss)] // Flags.
        Condition::new(argument, Length::Dword, Is::MaskedEq(mask as u64), value as u64).map_err(text)
    };
    let all = |conditions| Rule::new(conditions).map_err(text);
    let mut rules: BTreeMap<i64, Vec<Rule>> = [
        // Talking to the server, through what is open already.
        libc::SYS_read,
        libc::SYS_write,
        // Memory.
        libc::SYS_munmap,
        libc::SYS_mremap,
        libc::SYS_madvise,
        libc::SYS_brk,
        // Threads that are there already.
        libc::SYS_futex,
        libc::SYS_sched_yield,
        libc::SYS_clock_nanosleep,
        libc::SYS_nanosleep,
        // How Wasmtime hears that a plugin went outside its memory.
        libc::SYS_rt_sigaction,
        libc::SYS_rt_sigprocmask,
        libc::SYS_rt_sigreturn,
        libc::SYS_sigaltstack,
        // The clocks, and numbers for hash tables.
        libc::SYS_clock_gettime,
        libc::SYS_getrandom,
        // The end.
        libc::SYS_exit,
        libc::SYS_exit_group,
    ]
    .map(|number| (number, Vec::new()))
    .into();
    for number in [libc::SYS_mmap, libc::SYS_mprotect] {
        let mut allowed = vec![vec![is(2, libc::PROT_EXEC, 0)?]];
        if filter == Filter::Loading {
            // Never code and changeable at once.
            allowed.push(vec![is(2, libc::PROT_WRITE, 0)?]);
        }
        if number == libc::SYS_mmap {
            for conditions in &mut allowed {
                // Not of a file, and not shared: Linux doesn't count shared memory in what a program may take.
                conditions.push(is(3, libc::MAP_ANONYMOUS | libc::MAP_SHARED, libc::MAP_ANONYMOUS)?);
            }
        }
        rules.insert(number, allowed.into_iter().map(all).collect::<Result<_, _>>()?);
    }
    if filter == Filter::Loading {
        // On ARM, Wasmtime tells the other processors that there is new code.
        rules.insert(libc::SYS_membarrier, Vec::new());
        // To put up the next filter. No filter takes away another, so this can only refuse more.
        rules.insert(libc::SYS_prctl, vec![all(vec![is(0, -1, libc::PR_SET_NO_NEW_PRIVS)?])?]);
        rules.insert(libc::SYS_seccomp, Vec::new());
    }
    #[allow(clippy::cast_sign_loss)]
    let refuse = SeccompAction::Errno(libc::EPERM as u32);
    let processor = std::env::consts::ARCH
        .try_into()
        .map_err(|_| format!("not on {}", std::env::consts::ARCH))?;
    let program: BpfProgram = SeccompFilter::new(rules, refuse, SeccompAction::Allow, processor)
        .and_then(TryInto::try_into)
        .map_err(text)?;
    seccompiler::apply_filter_all_threads(&program).map_err(|error| error.to_string())?;
    Ok(String::new())
}
