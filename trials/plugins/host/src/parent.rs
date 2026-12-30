//! The server's side: start the program, call it, and end it when its time is over, whatever it does.

use std::io::{self, BufReader, Write as _};
use std::os::unix::process::CommandExt as _;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::Value;
use serde_json::value::RawValue;

use crate::child::ARGUMENT;
use crate::engine::LONGEST;
use crate::wire::{FromPlugin, Start, ToPlugin, frame, read, write};

pub struct Plugin {
    child: Child,
    /// None: it has ended.
    input: Option<ChildStdin>,
    pub output: BufReader<ChildStdout>,
    room: Vec<u8>,
    watch: Arc<Watch>,
    watcher: Option<JoinHandle<()>>,
}

/// The clock outside the plugin.
struct Watch {
    from: Instant,
    /// When to end the program, in microseconds after `from`. 0: nobody waits. 1: this watch is over.
    end: AtomicU64,
    memory: AtomicU64,
}

/// How long a call may take: the plugin itself, and with everything it waits for.
#[derive(Clone, Copy)]
pub struct Times {
    pub own: Duration,
    pub all: Duration,
}

pub const VISITOR: Times = Times {
    own: Duration::from_millis(100),
    all: Duration::from_secs(2),
};

/// The clock inside comes first, because it ends only the call. This is for when it doesn't.
const GRACE: Duration = Duration::from_millis(50);

pub struct Ended {
    pub how: String,
    /// The most memory that it had at any time.
    pub most_memory: u64,
}

impl Plugin {
    /// Start a program for this plugin. Says how long compiling took, and gives the compiled code if `start` asks for it.
    pub fn start(start: &Start, wasm: &[u8], within: Duration) -> io::Result<(Self, Duration, Vec<u8>)> {
        let mut plugin = Self::begin(start, wasm, within)?;
        let (took, bytes) = plugin.wait_until_ready()?;
        let mut compiled = Vec::new();
        io::Read::read_to_end(&mut io::Read::take(&mut plugin.output, bytes), &mut compiled)?;
        plugin.rest();
        Ok((plugin, took, compiled))
    }

    pub fn begin(start: &Start, wasm: &[u8], within: Duration) -> io::Result<Self> {
        let mut command = Command::new(std::env::current_exe()?);
        command.arg0("plugin").arg(ARGUMENT).env_clear().current_dir("/");
        let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(io::ErrorKind::BrokenPipe.into());
        };
        let watch = Arc::new(Watch {
            from: Instant::now(),
            end: AtomicU64::new(0),
            memory: AtomicU64::new(u64::MAX),
        });
        let (watching, pid) = (Arc::clone(&watch), child.id().cast_signed());
        let watcher = Some(std::thread::spawn(move || watching.watch(pid)));
        let output = BufReader::new(output);
        let mut plugin = Self {
            child,
            input: Some(input),
            output,
            room: Vec::new(),
            watch,
            watcher,
        };
        plugin.end_after(within);
        let start = Start {
            bytes: wasm.len() as u64,
            ..start.clone()
        };
        write(plugin.input()?, &start)?;
        // A program that ends before it has read everything isn't a reason to stop: it may have said why.
        if !start.in_steps {
            let _ = plugin.send(wasm);
        }
        Ok(plugin)
    }

    fn input(&mut self) -> io::Result<&mut ChildStdin> {
        self.input.as_mut().ok_or_else(|| io::ErrorKind::BrokenPipe.into())
    }

    pub fn number(&self) -> i32 {
        self.child.id().cast_signed()
    }

    pub fn wait_until_ready(&mut self) -> io::Result<(Duration, u64)> {
        match serde_json::from_slice(read(&mut self.output, &mut self.room, LONGEST)?)? {
            FromPlugin::Ready { took, bytes } => Ok((Duration::from_micros(took), bytes)),
            FromPlugin::Failed(why) => Err(io::Error::other(why)),
            other => Err(io::Error::other(format!("{other:?}"))),
        }
    }

    /// Read one message that isn't an answer.
    pub fn hear(&mut self) -> io::Result<FromPlugin<'_>> {
        Ok(serde_json::from_slice(read(
            &mut self.output,
            &mut self.room,
            LONGEST,
        )?)?)
    }

    pub fn send(&mut self, wasm: &[u8]) -> io::Result<()> {
        self.input()?.write_all(wasm)
    }

    pub fn go(&mut self) -> io::Result<()> {
        write(self.input()?, &ToPlugin::Go)
    }

    /// The program may have so much memory, watched from here. Only macOS needs it.
    pub fn watch_memory(&self, most: u64) {
        self.watch.memory.store(most, SeqCst);
    }

    pub fn rest(&self) {
        self.watch.end.store(0, SeqCst);
    }

    #[allow(clippy::cast_possible_truncation)] // Microseconds.
    fn end_after(&self, time: Duration) {
        self.watch
            .end
            .store(((self.watch.from.elapsed() + time).as_micros() as u64).max(2), SeqCst);
    }

    /// Ask the plugin. After an error, this program can't be used again unless the error came from the plugin's side of
    /// an intact conversation, which is the difference between the two.
    pub fn call(
        &mut self,
        function: &str,
        input: &RawValue,
        times: Times,
        mut answer: impl FnMut(&Value) -> Value,
    ) -> io::Result<Result<Value, String>> {
        let (mut own, mut all) = (times.own, times.all);
        let mut message = frame(&ToPlugin::Call { function, input })?;
        loop {
            self.end_after((own + GRACE).min(all));
            let sent = Instant::now();
            self.input()?.write_all(&message)?;
            let heard = serde_json::from_slice(read(&mut self.output, &mut self.room, LONGEST + 1000)?)?;
            let took = sent.elapsed();
            self.watch.end.store(0, SeqCst);
            own = own.saturating_sub(took);
            all = all.saturating_sub(took);
            match heard {
                FromPlugin::Done(value) => {
                    return Ok(serde_json::from_str(value.get()).map_err(|error| error.to_string()));
                }
                FromPlugin::Failed(why) => return Ok(Err(why)),
                FromPlugin::Ask(question) => {
                    let begun = Instant::now();
                    let value = answer(&serde_json::from_str(question.get())?);
                    message = frame(&ToPlugin::Answer(&serde_json::value::to_raw_value(&value)?))?;
                    all = all.saturating_sub(begun.elapsed());
                }
                _ => return Err(io::Error::other("not an answer")),
            }
        }
    }

    /// End it, and say how it went.
    pub fn end(mut self, asks_nicely: bool) -> io::Result<Ended> {
        if !asks_nicely {
            let _ = self.child.kill();
        }
        self.stop()
    }

    fn stop(&mut self) -> io::Result<Ended> {
        // It ends when the server says nothing more. One that a plugin has taken over may not, so it gets a second.
        self.end_after(Duration::from_secs(1));
        self.input = None;
        let (mut status, pid) = (0, self.child.id().cast_signed());
        // SAFETY: the system fills in the answer. It only waits, and the program keeps its number.
        unsafe {
            let mut about: libc::siginfo_t = std::mem::zeroed();
            libc::waitid(
                libc::P_PID,
                self.child.id(),
                &raw mut about,
                libc::WEXITED | libc::WNOWAIT,
            );
        }
        // First the watch, so that it never ends another program that got the same number.
        self.watch.end.store(1, SeqCst);
        let _ = self.watcher.take().map(JoinHandle::join);
        // SAFETY: the system fills in both, and nobody else waits for this program.
        let usage = unsafe {
            let mut usage: libc::rusage = std::mem::zeroed();
            if libc::wait4(pid, &raw mut status, 0, &raw mut usage) != pid {
                return Err(io::Error::last_os_error());
            }
            usage
        };
        let unit = if cfg!(target_os = "macos") { 1 } else { 1024 };
        Ok(Ended {
            how: if libc::WIFSIGNALED(status) {
                format!("signal {}", libc::WTERMSIG(status))
            } else {
                format!("ended with {}", libc::WEXITSTATUS(status))
            },
            most_memory: usage.ru_maxrss.cast_unsigned() * unit,
        })
    }
}

impl Drop for Plugin {
    fn drop(&mut self) {
        if self.input.is_some() {
            let _ = self.child.kill();
            let _ = self.stop();
        }
    }
}

impl Watch {
    #[allow(clippy::cast_possible_truncation)] // Microseconds.
    fn watch(&self, pid: i32) {
        loop {
            std::thread::sleep(Duration::from_millis(5));
            let end = self.end.load(SeqCst);
            if end == 1 {
                return;
            }
            let mut is_over = end != 0 && self.from.elapsed().as_micros() as u64 >= end;
            #[cfg(target_os = "macos")]
            {
                let most = self.memory.load(SeqCst);
                is_over |= most != u64::MAX && crate::memory::of(pid) > most;
            }
            if is_over {
                // SAFETY: `end` hasn't waited for the program yet, so the number is still its own.
                unsafe { libc::kill(pid, libc::SIGKILL) };
                return;
            }
        }
    }
}
