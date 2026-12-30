//! One running program: what is written to it and read from it, and ending it whatever it does.
//!
//! Nothing that it says is believed. A plugin that broke out of the engine writes these messages itself.

use std::collections::HashMap;
use std::io;
use std::process::Stdio;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWriteExt as _};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::{Notify, OwnedSemaphorePermit, Semaphore, mpsc};
use tokio::time::{sleep, timeout};

use super::{Launch, file, watch};
use crate::inside::{COMPILE, OTHER_VERSION, RUN};
use crate::limits::{AT_ONCE, FOR_ANYBODY, Limits};
use crate::wire::{self, BEFORE, Frame, Head, Kind, LONGEST_CODE, LONGEST_MESSAGE, Start, Unusable, Wall, Why};

/// How often the server looks at a program that works.
const LOOK: Duration = Duration::from_millis(50);
/// How often it looks at one that nobody has called.
const LOOK_AT_REST: Duration = Duration::from_secs(2);
/// The clock inside ends a call. When that didn't help, the server ends the program so much later.
pub const LATER: Duration = Duration::from_millis(500);
/// How long a program may take to put up its walls, or to put finished code in place. It takes some milliseconds.
const TO_BEGIN: Duration = Duration::from_secs(30);
/// How long one may take to end when it's asked to.
const TO_END: Duration = Duration::from_secs(1);
/// So much of what a program says when it breaks down is written in the log.
const MOST_SAID: u64 = 4_000;

/// Why a program didn't get as far as it should.
#[derive(Debug)]
pub enum NotReady {
    Unusable(Unusable),
    /// It ended, or was ended.
    Ended(String),
    System(String),
}

impl From<io::Error> for NotReady {
    fn from(error: io::Error) -> Self {
        Self::System(error.to_string())
    }
}

/// How a program is started, and what it may take.
pub struct Beginning<'a> {
    pub launch: &'a dyn Launch,
    pub version: &'a str,
    pub plugin: &'a str,
    pub start: Start,
}

/// A program that has put up its walls, and has nothing of the plugin's yet.
struct Begun {
    child: Child,
    number: u32,
    to: ChildStdin,
    from: ChildStdout,
    walls: Vec<Wall>,
}

async fn read_frame(from: &mut (impl AsyncRead + Unpin), longest: usize) -> io::Result<Frame> {
    let mut before = [0; BEFORE];
    from.read_exact(&mut before).await?;
    let head = Head::read(&before, longest)?;
    // Room is only taken for what really comes.
    let mut content = Vec::new();
    from.take(head.length as u64).read_to_end(&mut content).await?;
    if content.len() != head.length {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(head.with(content))
}

fn content<T: DeserializeOwned>(frame: &Frame, kind: Kind) -> io::Result<T> {
    if frame.kind != kind {
        return Err(io::Error::other(format!("it said {:?} and not {kind:?}", frame.kind)));
    }
    Ok(serde_json::from_slice(&frame.content)?)
}

impl Beginning<'_> {
    async fn begin(&self, work: &str) -> Result<Begun, NotReady> {
        let mut command = Command::new(file::program()?);
        command
            .args([work, self.version])
            // No settings, and no keys.
            .env_clear()
            .current_dir("/")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = self.launch.launch(command).await?;
        let (Some(number), Some(to), Some(from), Some(said)) =
            (child.id(), child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            return Err(NotReady::System("it has no pipes".to_owned()));
        };
        let name = self.plugin.to_owned();
        tokio::spawn(async move {
            let mut text = Vec::new();
            // What comes after that has nowhere to go. Otherwise a plugin could fill the disk with the log.
            let _ = said.take(MOST_SAID).read_to_end(&mut text).await;
            if !text.is_empty() {
                tracing::warn!(plugin = name, said = ?String::from_utf8_lossy(&text), "a plugin's program said something");
            }
        });
        let mut begun = Begun {
            child,
            number,
            to,
            from,
            walls: Vec::new(),
        };
        let walls = begun
            .watched(TO_BEGIN, TO_BEGIN, u64::MAX, async |to, from| {
                to.write_all(&Frame::json(Kind::Start, 0, &self.start)?.bytes()?)
                    .await?;
                content(&read_frame(from, LONGEST_MESSAGE).await?, Kind::Walls)
            })
            .await;
        match walls {
            Ok(walls) => {
                begun.walls = walls;
                Ok(begun)
            }
            Err(why) => Err(begun.gone(why, self.version).await),
        }
    }
}

impl Begun {
    /// Do something with the program, and stop when it takes more than this.
    async fn watched<T>(
        &mut self,
        processor: Duration,
        clock: Duration,
        memory: u64,
        work: impl AsyncFnOnce(&mut ChildStdin, &mut ChildStdout) -> io::Result<T>,
    ) -> Result<T, String> {
        let begun = Instant::now();
        let number = self.number;
        let too_much = async {
            loop {
                sleep(LOOK).await;
                if begun.elapsed() > clock || watch::processor_time(number).is_some_and(|used| used > processor) {
                    return "it took too long";
                }
                if watch::memory(number).is_some_and(|used| used > memory) {
                    return "it took too much memory";
                }
            }
        };
        tokio::select! {
            done = work(&mut self.to, &mut self.from) => done.map_err(|error| error.to_string()),
            why = too_much => Err(why.to_owned()),
        }
    }

    /// Why the program isn't there any more, after something went wrong.
    async fn gone(mut self, why: String, version: &str) -> NotReady {
        drop(self.to);
        // One that ended by itself says more than its silence does.
        let status = match timeout(LOOK, self.child.wait()).await {
            Ok(status) => status,
            Err(_) => {
                let _ = self.child.start_kill();
                let _ = self.child.wait().await;
                return NotReady::Ended(why);
            }
        };
        match status {
            Ok(status) if status.code() == Some(OTHER_VERSION) => NotReady::System(format!(
                "the program on the disk isn't version {version} any more, which still runs. It works again after a \
                 restart"
            )),
            Ok(status) => NotReady::Ended(format!("{why} ({status})")),
            Err(error) => error.into(),
        }
    }
}

/// Compile a plugin in a program that then ends.
pub async fn compile(beginning: &Beginning<'_>, wasm: Vec<u8>, time: Duration) -> Result<Vec<u8>, NotReady> {
    let mut begun = beginning.begin(COMPILE).await?;
    for wall in begun.walls.iter().filter(|wall| !wall.is_up) {
        tracing::debug!(?wall, "a wall around the compiler is missing");
    }
    let memory = beginning.start.memory;
    // The time is of the processor. A computer that is very busy gets ten times as long by the clock.
    let answer = begun
        .watched(time, time * 10, memory, async |to, from| {
            let wasm = Frame::new(Kind::Code, 0, 0, wasm).bytes()?;
            to.write_all(&wasm).await?;
            read_frame(from, LONGEST_CODE).await
        })
        .await;
    match answer {
        Ok(frame) if frame.kind == Kind::Code => Ok(frame.content),
        Ok(frame) => match content(&frame, Kind::Unusable) {
            Ok(unusable) => Err(NotReady::Unusable(unusable)),
            Err(error) => Err(begun.gone(error.to_string(), beginning.version).await),
        },
        Err(why) => Err(begun.gone(why, beginning.version).await),
    }
}

/// What a call hears from the plugin.
pub enum Heard {
    Ask { question: u32, content: Vec<u8> },
    Done(Vec<u8>),
    Failed(Why),
}

struct Waiting {
    to: mpsc::UnboundedSender<Heard>,
    limits: Limits,
    began: Instant,
    /// What the program had used of the processor when the server first looked, and what all calls together were allowed
    /// before that.
    from: Option<(Duration, Duration)>,
    questions: u32,
    is_asking: bool,
    /// Held until the plugin is done with the call, also when nobody waits for it any more.
    _turn: Turn,
}

struct Talk {
    /// None: nothing is written to the program any more.
    to: Option<mpsc::UnboundedSender<Vec<u8>>>,
    calls: HashMap<u64, Waiting>,
    /// How many calls there have been, which is also the number of the last one.
    count: u64,
    /// What all calls since the beginning were allowed of the processor.
    allowed: Duration,
    is_watched: bool,
    is_retired: bool,
    ended: Option<Arc<str>>,
}

struct Shared {
    talk: Mutex<Talk>,
    /// Something changed that the task which watches should know.
    changed: Notify,
}

impl Shared {
    fn talk(&self) -> MutexGuard<'_, Talk> {
        self.talk.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn end(&self, why: &str) {
        let mut talk = self.talk();
        if talk.ended.is_none() {
            talk.ended = Some(why.into());
        }
        drop(talk);
        self.changed.notify_one();
    }
}

/// A thread in the program for one call.
pub struct Turn {
    _thread: OwnedSemaphorePermit,
    _of_anybody: Option<OwnedSemaphorePermit>,
}

/// A plugin's program that can be called.
pub struct Program {
    shared: Arc<Shared>,
    threads: Arc<Semaphore>,
    /// Those of them that calls of anybody can have.
    for_anybody: Arc<Semaphore>,
    pub walls: Vec<Wall>,
    pub number: u32,
}

impl Program {
    pub async fn start(beginning: &Beginning<'_>, code: Vec<u8>) -> Result<Self, NotReady> {
        let mut begun = beginning.begin(RUN).await?;
        let memory = beginning.start.memory;
        let ready = begun
            .watched(TO_BEGIN, TO_BEGIN, memory, async |to, from| {
                let code = Frame::new(Kind::Code, 0, 0, code).bytes()?;
                to.write_all(&code).await?;
                read_frame(from, LONGEST_MESSAGE).await
            })
            .await;
        let last: Result<Vec<Wall>, _> = match &ready {
            Ok(frame) if frame.kind == Kind::Unusable => match content(frame, Kind::Unusable) {
                Ok(unusable) => return Err(NotReady::Unusable(unusable)),
                Err(error) => Err(error.to_string()),
            },
            Ok(frame) => content(frame, Kind::Ready).map_err(|error| error.to_string()),
            Err(why) => Err(why.clone()),
        };
        let last = match last {
            Ok(last) => last,
            Err(why) => return Err(begun.gone(why, beginning.version).await),
        };
        let Begun {
            child,
            number,
            to: mut pipe,
            from,
            mut walls,
        } = begun;
        walls.extend(last);
        let (to, mut messages) = mpsc::unbounded_channel::<Vec<u8>>();
        // A task of its own, because a call that gives up mustn't leave half a message behind.
        tokio::spawn(async move {
            while let Some(message) = messages.recv().await {
                if pipe.write_all(&message).await.is_err() {
                    break;
                }
            }
        });
        let shared = Arc::new(Shared {
            talk: Mutex::new(Talk {
                to: Some(to),
                calls: HashMap::new(),
                count: 0,
                allowed: Duration::ZERO,
                is_watched: false,
                is_retired: false,
                ended: None,
            }),
            changed: Notify::new(),
        });
        tokio::spawn(listen(from, Arc::clone(&shared)));
        let name = beginning.plugin.to_owned();
        tokio::spawn(watch_over(child, number, Arc::clone(&shared), memory, name));
        Ok(Self {
            shared,
            threads: Arc::new(Semaphore::new(AT_ONCE)),
            for_anybody: Arc::new(Semaphore::new(FOR_ANYBODY)),
            walls,
            number,
        })
    }

    pub fn has_ended(&self) -> bool {
        let talk = self.shared.talk();
        talk.ended.is_some() || talk.is_retired
    }

    pub fn why_it_ended(&self) -> Arc<str> {
        let ended = self.shared.talk().ended.clone();
        ended.unwrap_or_else(|| "it was replaced".into())
    }

    /// How many calls it has had.
    pub fn count(&self) -> u64 {
        self.shared.talk().count
    }

    /// Wait in line for a thread. None: never, because these are never closed.
    pub async fn turn(&self, is_anybodys: bool) -> Option<Turn> {
        // This line first. Otherwise one who waits in it would hold a thread.
        let of_anybody = match is_anybodys {
            true => Some(Arc::clone(&self.for_anybody).acquire_owned().await.ok()?),
            false => None,
        };
        Some(Turn {
            _thread: Arc::clone(&self.threads).acquire_owned().await.ok()?,
            _of_anybody: of_anybody,
        })
    }

    /// Send a call. None: the program has ended, and another one has to do it.
    pub fn call(&self, limits: Limits, request: &[u8], turn: Turn) -> io::Result<Option<Call>> {
        let content = wire::call(&limits, request)?;
        let mut talk = self.shared.talk();
        if talk.ended.is_some() || talk.is_retired {
            return Ok(None);
        }
        talk.count += 1;
        let number = talk.count;
        let message = Frame::new(Kind::Call, number, 0, content).bytes()?;
        if talk.to.as_ref().is_none_or(|to| to.send(message).is_err()) {
            return Ok(None);
        }
        talk.allowed += limits.own;
        let (to, heard) = mpsc::unbounded_channel();
        let waiting = Waiting {
            to,
            limits,
            began: Instant::now(),
            from: None,
            questions: 0,
            is_asking: false,
            _turn: turn,
        };
        talk.calls.insert(number, waiting);
        let has_to_wake = !std::mem::replace(&mut talk.is_watched, true);
        drop(talk);
        if has_to_wake {
            self.shared.changed.notify_one();
        }
        Ok(Some(Call {
            shared: Arc::clone(&self.shared),
            number,
            heard,
            is_over: false,
        }))
    }

    /// Let it finish what it has, and then end.
    pub fn retire(&self) {
        self.shared.talk().is_retired = true;
        self.shared.changed.notify_one();
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        if !self.shared.talk().is_retired {
            self.shared.end("nobody needs it any more");
        }
    }
}

/// A call that has been sent. When it's dropped before it's over, the plugin hears that nobody waits.
pub struct Call {
    shared: Arc<Shared>,
    number: u64,
    heard: mpsc::UnboundedReceiver<Heard>,
    is_over: bool,
}

impl Call {
    /// None: the program ended.
    pub async fn hear(&mut self) -> Option<Heard> {
        let heard = self.heard.recv().await;
        self.is_over = !matches!(heard, Some(Heard::Ask { .. }));
        heard
    }

    pub fn answer(&self, question: u32, content: Vec<u8>) -> io::Result<()> {
        let message = Frame::new(Kind::Answer, self.number, question, content).bytes()?;
        let mut talk = self.shared.talk();
        if let Some(waiting) = talk.calls.get_mut(&self.number) {
            waiting.is_asking = false;
            if let Some(to) = &talk.to {
                let _ = to.send(message);
            }
        }
        Ok(())
    }
}

impl Drop for Call {
    fn drop(&mut self) {
        if !self.is_over
            && let Some(to) = &self.shared.talk().to
            && let Ok(message) = Frame::new(Kind::Stop, self.number, 0, Vec::new()).bytes()
        {
            let _ = to.send(message);
        }
    }
}

/// Pass on what the program says, until it breaks the rules or ends.
async fn listen(from: ChildStdout, shared: Arc<Shared>) {
    let mut from = tokio::io::BufReader::new(from);
    loop {
        let heard = match read_frame(&mut from, LONGEST_MESSAGE).await {
            Ok(frame) => shared.talk().hear(frame),
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Err("it said nothing more".to_owned()),
            Err(error) => Err(error.to_string()),
        };
        if let Err(why) = heard {
            shared.end(&why);
            return;
        }
    }
}

impl Talk {
    /// Give it to the call that it's for. An error is something that our own program never says.
    fn hear(&mut self, frame: Frame) -> Result<(), String> {
        let Frame {
            kind,
            call,
            question,
            content,
        } = frame;
        let Some(waiting) = self.calls.get_mut(&call) else {
            return Err(format!("it said {kind:?} for a call that isn't there"));
        };
        let heard = match kind {
            Kind::Ask => {
                waiting.questions += 1;
                if waiting.is_asking || waiting.questions != question || question > waiting.limits.questions {
                    return Err("it asked when it may not".to_owned());
                }
                waiting.is_asking = true;
                // Nobody hears it when nobody waits any more. The plugin knows that, or hears it soon.
                let _ = waiting.to.send(Heard::Ask { question, content });
                return Ok(());
            }
            Kind::Done => Heard::Done(content),
            Kind::Failed => Heard::Failed(serde_json::from_slice(&content).map_err(|error| error.to_string())?),
            _ => return Err(format!("it said {kind:?}")),
        };
        let _ = waiting.to.send(heard);
        self.calls.remove(&call);
        Ok(())
    }

    /// Whether one of the calls takes more than it may, although the clock inside should have ended it.
    fn too_much(&mut self, processor_time: Option<Duration>) -> Option<&'static str> {
        let all = self.allowed;
        // Those that began before the first look were allowed their part before it.
        let open: Duration = self.calls.values().map(|call| call.limits.own).sum();
        for call in self.calls.values_mut() {
            if call.began.elapsed() > call.limits.all + LATER {
                return Some("a call didn't end");
            }
            let Some(now) = processor_time else { continue };
            let (from, before) = *call.from.get_or_insert((now, all.saturating_sub(open)));
            if now.saturating_sub(from) > watch::most(all.saturating_sub(before)) {
                return Some("it used too much of the processor");
            }
        }
        None
    }
}

/// End the program when it takes too much, isn't needed any more or broke the rules, and tell everyone who waits.
async fn watch_over(mut child: Child, number: u32, shared: Arc<Shared>, memory: u64, plugin: String) {
    // Since when it has had no call, after how many of them, and what it had used by then.
    let mut rest: Option<(Instant, u64, Duration)> = None;
    let is_retired = loop {
        let is_watched = shared.talk().is_watched;
        tokio::select! {
            _ = child.wait() => {
                shared.end("it ended");
                break false;
            }
            () = shared.changed.notified() => {}
            () = sleep(if is_watched { LOOK } else { LOOK_AT_REST }) => {}
        }
        let mut talk = shared.talk();
        if talk.ended.is_some() {
            break false;
        }
        let took_memory = watch::memory(number).is_some_and(|used| used > memory);
        let processor_time = watch::processor_time(number);
        if talk.calls.is_empty() {
            talk.is_watched = false;
            if talk.is_retired {
                // Closes the pipe, and that ends it.
                talk.to = None;
                break true;
            }
        }
        let why = if took_memory {
            Some("it took too much memory")
        } else if !talk.calls.is_empty() {
            talk.too_much(processor_time)
        } else if let Some(now) = processor_time {
            if rest.is_none_or(|(_, count, _)| count != talk.count) {
                rest = Some((Instant::now(), talk.count, now));
            }
            let (since, _, before) = rest.unwrap_or((Instant::now(), 0, now));
            (now.saturating_sub(before) > watch::most_without_calls(since.elapsed()))
                .then_some("it worked although nobody had called it")
        } else {
            None
        };
        if let Some(why) = why {
            talk.ended = Some(why.into());
            break false;
        }
    };
    if !is_retired || timeout(TO_END, child.wait()).await.is_err() {
        let _ = child.start_kill();
    }
    let status = child
        .wait()
        .await
        .map_or_else(|error| error.to_string(), |status| status.to_string());
    let mut talk = shared.talk();
    talk.to = None;
    let why = Arc::clone(talk.ended.get_or_insert_with(|| "it was replaced".into()));
    // Those who wait hear nothing more, and look at `ended`.
    talk.calls.clear();
    drop(talk);
    tracing::debug!(plugin, status, %why, "a plugin's program ended");
}
