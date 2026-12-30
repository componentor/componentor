//! Wasmtime with everything turned off that a plugin doesn't need, and a clean copy of the plugin for each call.
//!
//! **The interface** (Decision 4). A plugin exports its memory, `reserve` and `call`, and imports `ask` from `site`:
//!
//! - `reserve(length) -> from`: make room for a message, which the site then writes there.
//! - `call(from, length) -> answer`: a request, `{"function": "...", "input": ...}`. The answer is `{"ok": ...}` or
//!   `{"error": "..."}`.
//! - `ask(from, length) -> answer`: a question to the site. Its answer has the same two forms.
//!
//! An answer is one number of 64 bits: where it begins in the upper half, and its length in the lower.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

use wasmtime::{
    Caller, Config, Engine, Error, InstanceAllocationStrategy, InstancePre, Linker, Memory, Module, OptLevel,
    ResourceLimiter, Result, Store, TypedFunc, UpdateDeadline, WasmFeatures,
};

use super::conversation::Conversation;
use crate::limits::{LONGEST, Limits};
use crate::wire::{Unusable, Why};

/// How often the clock looks at a call.
const TICK: Duration = Duration::from_millis(10);
/// What WebAssembly may have on the stack. A thread that calls it needs more than that.
pub const STACK: usize = 512 << 10;

/// Finished code only works with the same settings, so both programs use this. Whoever changes something here also
/// changes `outside::kept::SETTINGS`.
pub fn new() -> Result<Engine> {
    let mut config = Config::new();
    config
        .cranelift_opt_level(OptLevel::Speed)
        .allocation_strategy(InstanceAllocationStrategy::OnDemand)
        .epoch_interruption(true)
        // Would need files without a name, which the walls refuse, and isn't faster.
        .memory_init_cow(false)
        .generate_address_map(false)
        .wasm_backtrace_max_frames(None)
        .wasm_tail_call(false)
        .wasm_multi_memory(false)
        .wasm_memory64(false)
        .wasm_relaxed_simd(false)
        .wasm_simd(false)
        .wasm_extended_const(false)
        // The engine's own list of what is on grows with its versions. What Rust and other compilers need is far less.
        .wasm_gc(false)
        .wasm_features(WasmFeatures::FUNCTION_REFERENCES, false)
        .max_wasm_stack(STACK);
    // Ordinary signals, because the walls refuse a new connection to the system.
    #[cfg(target_os = "macos")]
    config.macos_use_mach_ports(false);
    Engine::new(&config)
}

/// What the engine says, on one line that isn't long. Some of it comes from the plugin.
pub fn short(error: &Error) -> String {
    let all = error.chain().map(ToString::to_string).collect::<Vec<_>>().join(": ");
    let line: String = all.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().take(300).collect()
}

/// The plugin, ready for calls.
pub struct Plugin {
    ready: InstancePre<Call>,
    /// What all calls together have of memory, and may have.
    taken: Arc<AtomicUsize>,
    most: usize,
}

/// One call.
struct Call {
    conversation: Conversation,
    limits: Limits,
    /// Where this call began, on the clock and in the time of its thread.
    began: (Instant, Duration),
    questions: u32,
    guest: Option<(Memory, TypedFunc<u32, u32>)>,
    /// Its own part of `Plugin::taken`.
    own: usize,
    taken: Arc<AtomicUsize>,
    most: usize,
    has_been_refused_memory: bool,
    /// Why it was ended, when that wasn't the engine's doing.
    why: Option<Why>,
}

impl Plugin {
    pub fn new(engine: &Engine, code: &[u8], most: usize) -> std::result::Result<Self, Unusable> {
        // SAFETY: the program that compiles made it, and the server gives no other. If a plugin had taken that program
        // over, this could be anything, and it would still only get what this program has: nothing.
        let module =
            unsafe { Module::deserialize(engine, code) }.map_err(|error| Unusable::OtherCode(short(&error)))?;
        let not_right = |error: Error| Unusable::Plugin(short(&error));
        let mut linker = Linker::new(engine);
        linker.func_wrap("site", "ask", ask).map_err(not_right)?;
        for name in ["memory", "reserve", "call"] {
            if module.get_export(name).is_none() {
                return Err(Unusable::Plugin(format!("it has no `{name}`")));
            }
        }
        Ok(Self {
            ready: linker.instantiate_pre(&module).map_err(not_right)?,
            taken: Arc::new(AtomicUsize::new(0)),
            most,
        })
    }

    /// Call a clean copy of the plugin.
    pub fn call(
        &self,
        request: &[u8],
        limits: Limits,
        conversation: Conversation,
    ) -> (std::result::Result<Vec<u8>, Why>, Conversation) {
        let call = Call {
            conversation,
            limits,
            began: (Instant::now(), own_time()),
            questions: 0,
            guest: None,
            own: 0,
            taken: Arc::clone(&self.taken),
            most: self.most,
            has_been_refused_memory: false,
            why: None,
        };
        let mut store = Store::new(self.ready.module().engine(), call);
        store.limiter(|call| call);
        // A tick can come late, so it only says when to look at the time.
        store.set_epoch_deadline(1);
        store.epoch_deadline_callback(|mut store| {
            store.data_mut().look_at_the_time()?;
            Ok(UpdateDeadline::Continue(1))
        });
        let result = self.answer(&mut store, request);
        let mut call = store.into_data();
        let result = result.map_err(|error| {
            if let Some(why) = call.why.take() {
                why
            } else if call.has_been_refused_memory {
                Why::Memory
            } else if error.is::<wasmtime::Trap>() {
                Why::Trap(short(&error))
            } else {
                Why::Interface(short(&error))
            }
        });
        call.taken.fetch_sub(call.own, Ordering::Relaxed);
        (result, call.conversation)
    }

    fn answer(&self, store: &mut Store<Call>, request: &[u8]) -> Result<Vec<u8>> {
        let instance = self.ready.instantiate(&mut *store)?;
        let memory = instance
            .get_memory(&mut *store, "memory")
            .ok_or_else(|| Error::msg("`memory` is something else"))?;
        let reserve = instance.get_typed_func(&mut *store, "reserve")?;
        let call = instance.get_typed_func::<(u32, u32), u64>(&mut *store, "call")?;
        store.data_mut().guest = Some((memory, reserve.clone()));
        let length = u32::try_from(request.len())?;
        let from = reserve.call(&mut *store, length)?;
        memory.write(&mut *store, from as usize, request)?;
        let answer = call.call(&mut *store, (from, length))?;
        // What was used after the last tick counts too.
        store.data_mut().look_at_the_time()?;
        let (memory, call) = memory.data_and_store_mut(&mut *store);
        let (from, length) = halves(answer);
        Ok(call.text(memory, from, length)?.to_vec())
    }
}

#[allow(clippy::cast_possible_truncation)] // Two numbers of 32 bits in one.
const fn halves(both: u64) -> (u32, u32) {
    ((both >> 32) as u32, both as u32)
}

/// The plugin's question to the site.
fn ask(mut caller: Caller<'_, Call>, from: u32, length: u32) -> Result<u64> {
    let Some((memory, reserve)) = caller.data().guest.clone() else {
        return Err(Error::msg("it asked before it was called"));
    };
    let (bytes, call) = memory.data_and_store_mut(&mut caller);
    let question = call.text(bytes, from, length)?.to_vec();
    call.look_at_the_time()?;
    call.questions += 1;
    if call.questions > call.limits.questions {
        return Err(call.end(Why::Questions));
    }
    let left = call.limits.all.saturating_sub(call.began.0.elapsed());
    let answer = match call.conversation.ask(call.questions, question, left) {
        Ok(answer) => answer,
        Err(why) => return Err(call.end(why)),
    };
    let length = u32::try_from(answer.len())?;
    let from = reserve.call(&mut caller, length)?;
    memory.write(&mut caller, from as usize, &answer)?;
    Ok(u64::from(from) << 32 | u64::from(length))
}

impl Call {
    fn end(&mut self, why: Why) -> Error {
        let error = Error::msg(format!("{why:?}"));
        self.why = Some(why);
        error
    }

    fn look_at_the_time(&mut self) -> Result<()> {
        if own_time().saturating_sub(self.began.1) > self.limits.own {
            return Err(self.end(Why::OwnTime));
        }
        if self.began.0.elapsed() > self.limits.all {
            return Err(self.end(Why::AllTime));
        }
        Ok(())
    }

    /// Something that the plugin wrote in its memory.
    fn text<'a>(&mut self, memory: &'a [u8], from: u32, length: u32) -> Result<&'a [u8]> {
        if length as usize > LONGEST {
            return Err(self.end(Why::TooLong));
        }
        memory
            .get(from as usize..)
            .and_then(|rest| rest.get(..length as usize))
            .ok_or_else(|| Error::msg("a message outside its memory"))
    }
}

impl Call {
    /// Take so much of what all calls may have together. It's given back when the call is over.
    fn take(&mut self, more: usize) -> bool {
        let has_room = self
            .taken
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |taken| {
                taken.checked_add(more).filter(|taken| *taken <= self.most)
            })
            .is_ok();
        if has_room {
            self.own += more;
        }
        has_room
    }
}

impl ResourceLimiter for Call {
    fn memory_growing(&mut self, now: usize, wanted: usize, largest: Option<usize>) -> Result<bool> {
        // The engine refuses this whatever is said here, so it must not count.
        if largest.is_some_and(|largest| wanted > largest) {
            return Ok(false);
        }
        let has_room = wanted <= self.limits.memory && self.take(wanted.saturating_sub(now));
        self.has_been_refused_memory |= !has_room;
        Ok(has_room)
    }

    /// A table is memory too, which the engine doesn't count as such.
    fn table_growing(&mut self, now: usize, wanted: usize, largest: Option<usize>) -> Result<bool> {
        if largest.is_some_and(|largest| wanted > largest) {
            return Ok(false);
        }
        Ok(wanted <= 100_000 && self.take(wanted.saturating_sub(now) * size_of::<usize>()))
    }

    fn instances(&self) -> usize {
        1
    }

    fn tables(&self) -> usize {
        4
    }

    fn memories(&self) -> usize {
        1
    }
}

/// What this thread has used of the processor.
fn own_time() -> Duration {
    let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: the system fills in the room that it's given.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &raw mut time) };
    Duration::new(
        time.tv_sec.try_into().unwrap_or_default(),
        time.tv_nsec.try_into().unwrap_or_default(),
    )
}

/// A thread that ticks while there are calls, and sleeps otherwise.
pub struct Clock {
    calls: AtomicUsize,
    sleeps: AtomicBool,
    thread: std::sync::OnceLock<Thread>,
}

impl Clock {
    /// `has_begun` is called in the new thread, before anything else.
    pub fn start(engine: &Engine, has_begun: impl FnOnce() + Send + 'static) -> std::io::Result<Arc<Self>> {
        let clock = Arc::new(Self {
            calls: AtomicUsize::new(0),
            sleeps: AtomicBool::new(false),
            thread: std::sync::OnceLock::new(),
        });
        let (inside, engine) = (Arc::clone(&clock), engine.clone());
        let thread = thread::Builder::new().stack_size(64 << 10).spawn(move || {
            has_begun();
            loop {
                inside.sleeps.store(true, Ordering::SeqCst);
                while inside.calls.load(Ordering::SeqCst) == 0 {
                    thread::park();
                }
                thread::sleep(TICK);
                engine.increment_epoch();
            }
        })?;
        let _ = clock.thread.set(thread.thread().clone());
        Ok(clock)
    }

    /// It ticks for as long as somebody has this.
    pub fn tick(&self) -> Ticking<'_> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.sleeps.swap(false, Ordering::SeqCst)
            && let Some(thread) = self.thread.get()
        {
            thread.unpark();
        }
        Ticking(self)
    }
}

pub struct Ticking<'a>(&'a Clock);

impl Drop for Ticking<'_> {
    fn drop(&mut self) {
        self.0.calls.fetch_sub(1, Ordering::SeqCst);
    }
}
