//! Wasmtime with everything turned off that a plugin doesn't need, and one fresh instance for each call.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

use wasmtime::{
    Caller, Config, Engine, Error, InstanceAllocationStrategy, InstancePre, Linker, Memory, Module, OptLevel, Result,
    Store, StoreLimits, StoreLimitsBuilder, TypedFunc, UpdateDeadline,
};

use crate::wire::Settings;

/// How often the clock inside ticks while a call is going on.
const TICK: Duration = Duration::from_millis(10);
/// The longest question or answer of a plugin.
pub const LONGEST: usize = 1_000_000;

const OVER: &str = "its own time is over";

pub struct Runner {
    pub module: Module,
    ready: InstancePre<State>,
    settings: Settings,
    clock: Option<Arc<Clock>>,
}

type Ask<'a> = *mut (dyn FnMut(&[u8]) -> Result<Vec<u8>> + 'a);

struct State {
    limits: StoreLimits,
    ask: Ask<'static>,
    memory: Option<Memory>,
    reserve: Option<TypedFunc<u32, u32>>,
    begun: Instant,
    waited: Duration,
    own_time: Option<u64>,
}

pub fn engine(settings: &Settings) -> Result<Engine> {
    let mut config = Config::new();
    config
        .cranelift_opt_level(OptLevel::Speed)
        .epoch_interruption(settings.own_time.is_some())
        .memory_init_cow(settings.copy_on_write)
        .generate_address_map(false)
        .wasm_backtrace_max_frames(None)
        .wasm_tail_call(false)
        .wasm_multi_memory(false)
        .wasm_memory64(false)
        .wasm_relaxed_simd(false)
        .wasm_simd(false)
        .wasm_extended_const(false)
        .max_wasm_stack(512 << 10);
    #[cfg(feature = "parallel")]
    config.parallel_compilation(settings.parallel);
    #[cfg(target_os = "macos")]
    config.macos_use_mach_ports(settings.mach_ports);
    #[cfg(feature = "pool")]
    if settings.pool {
        let mut pool = wasmtime::PoolingAllocationConfig::default();
        pool.total_core_instances(4)
            .total_memories(4)
            .total_tables(4)
            .max_memory_size(settings.memory)
            .linear_memory_keep_resident(2 << 20)
            .table_keep_resident(64 << 10);
        config.allocation_strategy(InstanceAllocationStrategy::Pooling(pool));
    }
    if !settings.pool {
        config.allocation_strategy(InstanceAllocationStrategy::OnDemand);
    }
    Engine::new(&config)
}

/// Refuse what would take the compiler too long, before the compiler sees it.
pub fn check(wasm: &[u8], largest: usize) -> Result<()> {
    for part in wasmparser::Parser::new(0).parse_all(wasm) {
        if let wasmparser::Payload::CodeSectionEntry(body) = part.map_err(|error| Error::msg(error.to_string()))? {
            let bytes = body.range().len();
            if bytes > largest {
                return Err(Error::msg(format!(
                    "a function of {bytes} bytes, and {largest} is the most"
                )));
            }
        }
    }
    Ok(())
}

impl Runner {
    pub fn new(engine: &Engine, module: Module, settings: &Settings, clock: Option<Arc<Clock>>) -> Result<Self> {
        let mut linker = Linker::new(engine);
        linker.func_wrap(
            "site",
            "ask",
            |mut caller: Caller<'_, State>, from: u32, length: u32| -> Result<u64> {
                let memory = caller
                    .data()
                    .memory
                    .ok_or_else(|| Error::msg("it asked before it was called"))?;
                let question = text(memory.data(&caller), from, length)?.to_vec();
                let before = Instant::now();
                // SAFETY: `call` made this from a reference that lives as long as the call.
                let answer = unsafe { (*caller.data_mut().ask)(&question) }?;
                let state = caller.data_mut();
                state.waited += before.elapsed();
                if state.is_over() {
                    return Err(Error::msg(OVER));
                }
                give(&mut caller, &answer)
            },
        )?;
        Ok(Self {
            ready: linker.instantiate_pre(&module)?,
            module,
            settings: settings.clone(),
            clock,
        })
    }

    /// Call the plugin in a clean copy of it.
    pub fn call(&self, request: &[u8], mut ask: impl FnMut(&[u8]) -> Result<Vec<u8>>) -> Result<Vec<u8>> {
        let ask: &mut dyn FnMut(&[u8]) -> Result<Vec<u8>> = &mut ask;
        let state = State {
            limits: StoreLimitsBuilder::new()
                .memory_size(self.settings.memory)
                .memories(1)
                .tables(4)
                .table_elements(100_000)
                .instances(1)
                .build(),
            // SAFETY: only the type changes. The store is gone before the end of this function.
            ask: unsafe { std::mem::transmute::<Ask<'_>, Ask<'static>>(ask) },
            memory: None,
            reserve: None,
            begun: Instant::now(),
            waited: Duration::ZERO,
            own_time: self.settings.own_time,
        };
        let mut store = Store::new(self.module.engine(), state);
        store.limiter(|state| &mut state.limits);
        let _ticking = self.settings.own_time.map(|_| {
            store.set_epoch_deadline(1);
            // Ticks can come late when the computer is busy, so they only say when to look at the time.
            store.epoch_deadline_callback(|store| {
                if store.data().is_over() {
                    Err(Error::msg(OVER))
                } else {
                    Ok(UpdateDeadline::Continue(1))
                }
            });
            self.clock.as_deref().map(Clock::tick)
        });
        let instance = self.ready.instantiate(&mut store)?;
        let memory = instance
            .get_memory(&mut store, "memory")
            .ok_or_else(|| Error::msg("it has no memory"))?;
        let reserve = instance.get_typed_func(&mut store, "reserve")?;
        store.data_mut().memory = Some(memory);
        store.data_mut().reserve = Some(reserve.clone());
        let from = reserve.call(&mut store, size(request)?)?;
        memory.write(&mut store, from as usize, request)?;
        let answer = instance
            .get_typed_func::<(u32, u32), u64>(&mut store, "call")?
            .call(&mut store, (from, size(request)?))?;
        #[allow(clippy::cast_possible_truncation)] // Two numbers of 32 bits in one.
        Ok(text(memory.data(&store), (answer >> 32) as u32, answer as u32)?.to_vec())
    }
}

fn size(text: &[u8]) -> Result<u32> {
    u32::try_from(text.len()).map_err(|_| Error::msg("too long"))
}

fn text(memory: &[u8], from: u32, length: u32) -> Result<&[u8]> {
    if length as usize > LONGEST {
        return Err(Error::msg(format!("a text of {length} bytes")));
    }
    memory
        .get(from as usize..)
        .and_then(|rest| rest.get(..length as usize))
        .ok_or_else(|| Error::msg("a text outside its memory"))
}

fn give(caller: &mut Caller<'_, State>, text: &[u8]) -> Result<u64> {
    let (Some(reserve), Some(memory)) = (caller.data().reserve.clone(), caller.data().memory) else {
        return Err(Error::msg("it asked before it was called"));
    };
    let length = size(text)?;
    let from = reserve.call(&mut *caller, length)?;
    memory.write(&mut *caller, from as usize, text)?;
    Ok(u64::from(from) << 32 | u64::from(length))
}

impl State {
    fn is_over(&self) -> bool {
        let used = self.begun.elapsed().saturating_sub(self.waited);
        self.own_time
            .is_some_and(|own_time| used > Duration::from_millis(own_time))
    }
}

/// A thread that ticks while a call is going on, and sleeps otherwise.
pub struct Clock {
    is_calling: AtomicBool,
    sleeps: AtomicBool,
    thread: std::sync::OnceLock<Thread>,
}

impl Clock {
    pub fn start(engine: &Engine) -> std::io::Result<Arc<Self>> {
        let clock = Arc::new(Self {
            is_calling: AtomicBool::new(false),
            sleeps: AtomicBool::new(false),
            thread: std::sync::OnceLock::new(),
        });
        let (inside, engine) = (Arc::clone(&clock), engine.clone());
        // SAFETY: it only asks for a number.
        let server = unsafe { libc::getppid() };
        let (begins, has_begun) = std::sync::mpsc::channel();
        let thread = thread::Builder::new().stack_size(64 << 10).spawn(move || {
            let _ = begins.send(());
            loop {
                inside.sleeps.store(true, SeqCst);
                while !inside.is_calling.load(SeqCst) {
                    thread::park();
                }
                thread::sleep(TICK);
                engine.increment_epoch();
                // SAFETY: as above. When the server is gone, nobody waits for the answer.
                if unsafe { libc::getppid() } != server {
                    std::process::exit(1);
                }
            }
        })?;
        // A new thread asks the system for a few things before it begins. If the walls came first, that would end the
        // program now and then.
        let _ = has_begun.recv();
        let _ = clock.thread.set(thread.thread().clone());
        Ok(clock)
    }

    fn tick(&self) -> Ticking<'_> {
        self.is_calling.store(true, SeqCst);
        if self.sleeps.swap(false, SeqCst)
            && let Some(thread) = self.thread.get()
        {
            thread.unpark();
        }
        Ticking(self)
    }
}

struct Ticking<'a>(&'a Clock);

impl Drop for Ticking<'_> {
    fn drop(&mut self) {
        self.0.is_calling.store(false, SeqCst);
    }
}
