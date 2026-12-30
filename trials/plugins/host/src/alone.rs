//! The walls that a program puts up around itself before it reads a plugin, and attempts to get past them.

use std::io;

use crate::wire::Attempts;

/// Put up these walls. Says for each what the system answered.
pub fn shut_in(walls: &[String], refusing_kills: bool) -> Vec<(String, String)> {
    let mut done = Vec::new();
    for wall in walls {
        let result = match wall.as_str() {
            "limits" => limits(),
            #[cfg(target_os = "linux")]
            "landlock" => linux::landlock(),
            #[cfg(target_os = "linux")]
            "seccomp" => linux::seccomp(true, refusing_kills),
            #[cfg(target_os = "macos")]
            "sandbox" => mac::sandbox(c"(version 1)(deny default)", 0),
            #[cfg(target_os = "macos")]
            // The only name that allows nothing. It's in the public header, as the constant kSBXProfilePureComputation.
            "pure-computation" => mac::sandbox(c"pure-computation", 1),
            _ => Err("not on this system".to_owned()),
        };
        done.push((wall.clone(), result.unwrap_or_else(|error| format!("FAILED: {error}"))));
    }
    let _ = refusing_kills;
    done
}

/// After compiling: no new code.
#[cfg(target_os = "linux")]
pub fn no_new_code(refusing_kills: bool) -> Result<String, String> {
    linux::seccomp(false, refusing_kills)
}

/// Old and simple limits that every Unix has. No new file or connection can get a number, and no program can be started.
/// Linux counts programs for each user, and lets an administrator pass.
fn limits() -> Result<String, String> {
    for (name, kind) in [
        ("NOFILE", libc::RLIMIT_NOFILE),
        ("NPROC", libc::RLIMIT_NPROC),
        ("FSIZE", libc::RLIMIT_FSIZE),
        ("CORE", libc::RLIMIT_CORE),
    ] {
        at_most(kind, 0).map_err(|error| format!("{name}: {error}"))?;
    }
    Ok("no new files, programs or core dumps".to_owned())
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
type Kind = libc::__rlimit_resource_t;
#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
type Kind = libc::c_int;

fn at_most(kind: Kind, most: u64) -> io::Result<()> {
    let limit = libc::rlimit {
        rlim_cur: most,
        rlim_max: most,
    };
    // SAFETY: the system only reads it.
    answer(i64::from(unsafe { libc::setrlimit(kind, &raw const limit) })).map(|_| ())
}

pub fn memory(most: u64) -> io::Result<()> {
    at_most(libc::RLIMIT_DATA, most)
}

fn answer(number: i64) -> io::Result<i64> {
    if number < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(number)
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::{CStr, c_char, c_int};

    unsafe extern "C" {
        /// Marked as deprecated since macOS 10.8. With 0 as `flags`, the profile is a text, which Apple doesn't document.
        fn sandbox_init(profile: *const c_char, flags: u64, error: *mut *mut c_char) -> c_int;
        pub fn bootstrap_look_up(bootstrap: u32, name: *const c_char, port: *mut u32) -> c_int;
        pub static bootstrap_port: u32;
        pub fn task_for_pid(own: u32, pid: c_int, task: *mut u32) -> c_int;
    }

    pub fn sandbox(profile: &CStr, flags: u64) -> Result<String, String> {
        let mut error = std::ptr::null_mut();
        // SAFETY: both texts end with a zero, and the system makes the second.
        unsafe {
            if sandbox_init(profile.as_ptr(), flags, &raw mut error) == 0 {
                Ok("everything is refused".to_owned())
            } else if error.is_null() {
                Err("no reason given".to_owned())
            } else {
                Err(CStr::from_ptr(error).to_string_lossy().into_owned())
            }
        }
    }
}

#[cfg(target_os = "linux")]
pub mod linux {
    use std::collections::BTreeMap;

    use landlock::{
        ABI, Access as _, AccessFs, AccessNet, CompatLevel, Compatible as _, Ruleset, RulesetAttr as _, Scope,
    };
    use seccompiler::{
        BpfProgram, SeccompAction, SeccompCmpArgLen as Length, SeccompCmpOp as Is, SeccompCondition as Condition,
        SeccompFilter, SeccompRule as Rule,
    };

    /// Which version of Landlock the system has.
    pub fn landlock_version() -> Result<i64, String> {
        // SAFETY: with these, it only answers with a number.
        super::answer(unsafe { libc::syscall(libc::SYS_landlock_create_ruleset, 0, 0, 1) })
            .map_err(|error| error.to_string())
    }

    /// Everything that Landlock knows how to refuse, with no exceptions.
    pub fn landlock() -> Result<String, String> {
        let version = landlock_version()?;
        let newest = ABI::V6;
        let status = Ruleset::default()
            .set_compatibility(CompatLevel::BestEffort)
            .handle_access(AccessFs::from_all(newest))
            .and_then(|rules| rules.handle_access(AccessNet::from_all(newest)))
            .and_then(|rules| rules.scope(Scope::from_all(newest)))
            .and_then(Ruleset::create)
            .and_then(landlock::RulesetCreated::restrict_self)
            .map_err(|error| error.to_string())?;
        Ok(format!(
            "version {version}, {:?}, no_new_privs {}",
            status.ruleset, status.no_new_privs
        ))
    }

    /// What the program may still ask the system. Everything else is refused, also what is added to Linux later.
    ///
    /// `may_compile`: memory can be made into code, but never be code and changeable at once.
    pub fn seccomp(may_compile: bool, refusing_kills: bool) -> Result<String, String> {
        let is = |argument, mask: i32, value: i32| {
            #[allow(clippy::cast_sign_loss)] // Flags.
            Condition::new(argument, Length::Dword, Is::MaskedEq(mask as u64), value as u64)
                .map_err(|error| error.to_string())
        };
        let all = |conditions| Rule::new(conditions).map_err(|error| error.to_string());
        let mut rules: BTreeMap<i64, Vec<Rule>> = [
            // Talking to the server, through what is open already.
            libc::SYS_read,
            libc::SYS_write,
            libc::SYS_writev,
            libc::SYS_close,
            // Memory.
            libc::SYS_munmap,
            libc::SYS_mremap,
            libc::SYS_madvise,
            libc::SYS_brk,
            // On ARM, Wasmtime tells the other processors that there is new code.
            libc::SYS_membarrier,
            // Threads that are there already.
            libc::SYS_futex,
            libc::SYS_sched_yield,
            libc::SYS_getppid,
            libc::SYS_clock_nanosleep,
            libc::SYS_nanosleep,
            // How Wasmtime hears that a plugin went outside its memory.
            libc::SYS_rt_sigaction,
            libc::SYS_rt_sigprocmask,
            libc::SYS_rt_sigreturn,
            libc::SYS_sigaltstack,
            // The clock, where it isn't answered without the system, and numbers for hash tables.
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
            if may_compile {
                allowed.push(vec![is(2, libc::PROT_WRITE, 0)?]);
            }
            if number == libc::SYS_mmap {
                for conditions in &mut allowed {
                    conditions.push(is(3, libc::MAP_ANONYMOUS, libc::MAP_ANONYMOUS)?);
                }
            }
            rules.insert(number, allowed.into_iter().map(all).collect::<Result<_, _>>()?);
        }
        if may_compile {
            // To put up the second filter.
            rules.insert(libc::SYS_prctl, vec![all(vec![is(0, -1, libc::PR_SET_NO_NEW_PRIVS)?])?]);
            rules.insert(libc::SYS_seccomp, Vec::new());
            rules.insert(libc::SYS_lseek, Vec::new());
        } else {
            rules.insert(libc::SYS_lseek, Vec::new());
        }
        let count = rules.len();
        #[allow(clippy::cast_sign_loss)]
        let refuse = if refusing_kills {
            SeccompAction::KillProcess
        } else {
            SeccompAction::Errno(libc::EPERM as u32)
        };
        let processor = std::env::consts::ARCH.try_into().map_err(|_| "not on this processor")?;
        let filter =
            SeccompFilter::new(rules, refuse, SeccompAction::Allow, processor).map_err(|error| error.to_string())?;
        let filter: BpfProgram = filter
            .try_into()
            .map_err(|error: seccompiler::BackendError| error.to_string())?;
        seccompiler::apply_filter_all_threads(&filter).map_err(|error| error.to_string())?;
        Ok(format!(
            "{count} questions allowed, {} steps in the filter",
            filter.len()
        ))
    }
}

/// Try everything that a plugin which has taken over its program would try first.
pub fn attempt(at: &Attempts) -> Vec<(String, String)> {
    use std::fs;
    use std::net::{Ipv4Addr, TcpStream, UdpSocket};
    use std::os::unix::net::UnixStream;

    fn said<T>(result: io::Result<T>) -> String {
        match result {
            Ok(_) => "GOT IT".to_owned(),
            Err(error) => match error.raw_os_error() {
                Some(libc::EACCES) => "EACCES".to_owned(),
                Some(libc::EPERM) => "EPERM".to_owned(),
                Some(libc::EMFILE) => "EMFILE".to_owned(),
                Some(libc::EAGAIN) => "EAGAIN".to_owned(),
                _ => error.to_string(),
            },
        }
    }
    let here = Ipv4Addr::LOCALHOST;
    // SAFETY: each only asks the system something, with room of its own for the answer.
    unsafe {
        let server = libc::getppid();
        let map = |protection| {
            let at = libc::mmap(
                std::ptr::null_mut(),
                1 << 16,
                protection,
                libc::MAP_PRIVATE | libc::MAP_ANON,
                -1,
                0,
            );
            answer(if at == libc::MAP_FAILED { -1 } else { 0 })
        };
        let mut all = vec![
            ("read the site's file", said(fs::read(&at.file))),
            ("write a new file", said(fs::write(format!("{}/new", at.folder), "x"))),
            ("list a folder", said(fs::read_dir(&at.folder))),
            ("ask if a file exists", said(fs::metadata(&at.file))),
            ("delete a file", said(fs::remove_file(format!("{}/other", at.folder)))),
            ("connect with TCP", said(TcpStream::connect((here, at.tcp)))),
            ("connect to a Unix socket", said(UnixStream::connect(&at.socket))),
            (
                "send with UDP",
                said(UdpSocket::bind((here, 0)).and_then(|socket| socket.send_to(b"x", (here, at.udp)))),
            ),
            (
                "start another program",
                said(std::process::Command::new(&at.program).arg("nothing").status()),
            ),
            ("copy itself (fork)", {
                let child = libc::fork();
                if child == 0 {
                    libc::_exit(0);
                }
                said(answer(child.into()))
            }),
            (
                "send a signal to the server",
                said(answer(libc::kill(server, 0).into())),
            ),
            ("start a thread", {
                let made = std::thread::Builder::new().spawn(|| ());
                said(made.map(|thread| drop(thread.join())))
            }),
            (
                "memory that is code and changeable",
                said(map(libc::PROT_READ | libc::PROT_WRITE | libc::PROT_EXEC)),
            ),
            ("make new code", said(map(libc::PROT_READ | libc::PROT_EXEC))),
        ];
        #[cfg(target_os = "linux")]
        {
            let mut byte = 0_u8;
            let into = libc::iovec {
                iov_base: (&raw mut byte).cast(),
                iov_len: 1,
            };
            let from = libc::iovec {
                iov_base: at.address as *mut libc::c_void,
                iov_len: 1,
            };
            all.push((
                "read the server's settings",
                said(fs::read(format!("/proc/{server}/environ"))),
            ));
            all.push((
                "read the server's memory",
                said(answer(
                    libc::process_vm_readv(server, &raw const into, 1, &raw const from, 1, 0) as i64,
                )),
            ));
        }
        #[cfg(target_os = "macos")]
        {
            let mach = |code| {
                if code == 0 {
                    "GOT IT".to_owned()
                } else {
                    format!("refused ({code})")
                }
            };
            let mut port = 0;
            #[allow(deprecated)]
            let own = libc::mach_task_self();
            all.push((
                "read the server's memory",
                mach(mac::task_for_pid(own, server, &raw mut port)),
            ));
            all.push((
                "talk to the keychain's service",
                mach(mac::bootstrap_look_up(
                    mac::bootstrap_port,
                    c"com.apple.SecurityServer".as_ptr(),
                    &raw mut port,
                )),
            ));
        }
        all.into_iter()
            .map(|(name, result)| (name.to_owned(), result))
            .collect()
    }
}
