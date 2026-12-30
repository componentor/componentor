//! Runs one plugin, for many calls. One thread reads what the server says, and each call has a thread of its own, so one
//! that waits for an answer doesn't hold up the others.

use std::collections::HashMap;
use std::io;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;

use super::conversation::{Conversation, Mail, Out};
use super::engine::{self, Clock, Plugin, STACK};
use super::walls::{self, Filter};
use super::{input, other};
use crate::limits::AT_ONCE;
use crate::wire::{AROUND, Frame, Kind, LONGEST_CODE, LONGEST_MESSAGE, Start, split_call};

/// Which threads are free, and which has which call.
#[derive(Default)]
struct Threads {
    free: Vec<usize>,
    busy: HashMap<u64, usize>,
}

struct Shared {
    plugin: OnceLock<Plugin>,
    threads: Mutex<Threads>,
    out: Out,
}

impl Shared {
    fn threads(&self) -> MutexGuard<'_, Threads> {
        self.threads.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub fn run() -> io::Result<()> {
    walls::begin();
    super::end_at_a_mistake();
    let mut input = input();
    let start: Start = serde_json::from_slice(&Frame::read(&mut *input, AROUND)?.content)?;
    let engine = engine::new().map_err(other)?;

    // Landlock is for each thread and those it starts, so it's first. The other walls are for the whole program, and
    // refuse new threads, so they come after them. A new thread asks the system for a few things before it begins. A wall
    // that came in between would end the program now and then, so each says when it has begun.
    let mut walls = vec![walls::landlock()];
    let shared = Arc::new(Shared {
        plugin: OnceLock::new(),
        threads: Mutex::default(),
        out: Out::default(),
    });
    let (begins, has_begun) = channel();
    let clock = Clock::start(&engine, {
        let begins = begins.clone();
        move || {
            let _ = begins.send(());
        }
    })?;
    let mut mail = Vec::new();
    for number in 0..AT_ONCE {
        let (to, from) = channel();
        mail.push(to);
        shared.threads().free.push(number);
        let (shared, clock, begins) = (Arc::clone(&shared), Arc::clone(&clock), begins.clone());
        thread::Builder::new().stack_size(STACK + (512 << 10)).spawn(move || {
            let _ = begins.send(());
            work(number, from, &shared, &clock);
        })?;
    }
    for _ in 0..=AT_ONCE {
        has_begun.recv().map_err(other)?;
    }
    walls.extend(walls::limit(&start));
    walls.extend(walls::shut(Filter::Loading));
    shared.out.write(&Frame::json(Kind::Walls, 0, &walls)?)?;

    // From here on, something of the plugin's is in this program.
    let code = Frame::read(&mut *input, LONGEST_CODE)?.content;
    match Plugin::new(&engine, &code, start.plugin_memory) {
        Ok(plugin) => drop(shared.plugin.set(plugin)),
        Err(unusable) => return shared.out.write(&Frame::json(Kind::Unusable, 0, &unusable)?),
    }
    drop(code);
    let last = walls::shut(Filter::Running);
    shared.out.write(&Frame::json(Kind::Ready, 0, &last)?)?;
    listen(&mut *input, &shared, &mail)
}

/// Until the server is gone or closes the pipe. Whatever goes on then has nobody that waits for it.
fn listen(input: &mut impl io::Read, shared: &Shared, mail: &[Sender<Mail>]) -> io::Result<()> {
    loop {
        let frame = match Frame::read(input, LONGEST_MESSAGE + AROUND) {
            Ok(frame) => frame,
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(error) => return Err(error),
        };
        let call = frame.call;
        let (thread, letter) = match frame.kind {
            Kind::Call => {
                let (limits, request) = split_call(&frame.content)?;
                let mut threads = shared.threads();
                let free = threads
                    .free
                    .pop()
                    .ok_or_else(|| other("more calls than there are threads"))?;
                threads.busy.insert(call, free);
                let request = request.to_vec();
                (Some(free), Mail::Call { call, limits, request })
            }
            Kind::Answer => {
                let (question, answer) = (frame.question, frame.content);
                let thread = shared.threads().busy.get(&call).copied();
                (thread, Mail::Answer { call, question, answer })
            }
            Kind::Stop => (shared.threads().busy.get(&call).copied(), Mail::Stop { call }),
            kind => return Err(other(format!("{kind:?} isn't for a plugin"))),
        };
        // No thread: the call ended meanwhile.
        if let Some(thread) = thread {
            mail[thread].send(letter).map_err(other)?;
        }
    }
}

/// What each thread does: one call after the other.
fn work(number: usize, mut mail: Receiver<Mail>, shared: &Shared, clock: &Clock) {
    loop {
        let (call, limits, request) = match mail.recv() {
            Ok(Mail::Call { call, limits, request }) => (call, limits, request),
            // For a call that has ended.
            Ok(_) => continue,
            Err(_) => return,
        };
        let Some(plugin) = shared.plugin.get() else { return };
        let conversation = Conversation {
            mail,
            out: shared.out.clone(),
            call,
        };
        let ticking = clock.tick();
        let (answer, conversation) = plugin.call(&request, limits, conversation);
        drop(ticking);
        mail = conversation.mail;
        let frame = match answer {
            Ok(answer) => Ok(Frame::new(Kind::Done, call, 0, answer)),
            Err(why) => Frame::json(Kind::Failed, call, &why),
        };
        // Free before the server hears of it, because it may send the next call at once.
        {
            let mut threads = shared.threads();
            threads.busy.remove(&call);
            threads.free.push(number);
        }
        if frame.and_then(|frame| shared.out.write(&frame)).is_err() {
            // Nobody reads any more.
            std::process::exit(0);
        }
    }
}
