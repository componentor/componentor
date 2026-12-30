//! One plugin that can be called.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::time::{sleep, timeout_at};

use super::host::{Host, Which};
use super::process::{Call, Heard, LATER, Program};
use super::{CannotStart, Failed, Site};
use crate::health::{Health, Paused};
use crate::limits::{LONGEST, Limits, Purpose};
use crate::wire::{Wall, Why};

/// After a program couldn't be replaced, the next try is so much later.
const TRY_AGAIN: Duration = Duration::from_secs(10);

/// A plugin that has been started. When the last copy of this is dropped, its program ends.
#[derive(Clone)]
pub struct Plugin(Arc<Inner>);

struct Inner {
    host: Host,
    which: Which,
    site: Arc<dyn Site>,
    /// The program that gets the next call. It may have ended.
    now: Mutex<Arc<Program>>,
    /// Held while another one is started.
    starting: tokio::sync::Mutex<()>,
    is_replacing: AtomicBool,
    has_ended: AtomicBool,
    health: Mutex<Health>,
}

#[derive(Serialize)]
struct Request<'a> {
    function: &'a str,
    input: &'a Value,
}

/// What a plugin answers, and what it's answered.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Answer {
    Ok(Value),
    Error(String),
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl std::fmt::Debug for Plugin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Plugin")
            .field("name", &self.0.which.name)
            .field("paused", &self.paused())
            .finish_non_exhaustive()
    }
}

impl Plugin {
    pub(super) fn new(host: Host, which: Which, program: Program, site: Arc<dyn Site>) -> Self {
        let program = Arc::new(program);
        let inner = Arc::new(Inner {
            host,
            which,
            site,
            now: Mutex::new(Arc::clone(&program)),
            starting: tokio::sync::Mutex::default(),
            is_replacing: AtomicBool::new(false),
            has_ended: AtomicBool::new(false),
            health: Mutex::new(Health::new(Instant::now())),
        });
        inner.replace_in_time(&program);
        Self(inner)
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.0.which.name
    }

    /// Which walls are up around its program.
    #[must_use]
    pub fn walls(&self) -> Vec<Wall> {
        lock(&self.0.now).walls.clone()
    }

    /// The number of its program in the system.
    #[must_use]
    pub fn program(&self) -> u32 {
        lock(&self.0.now).number
    }

    /// Why it's paused, if it is.
    #[must_use]
    pub fn paused(&self) -> Option<Paused> {
        lock(&self.0.health).paused()
    }

    /// Let a paused plugin go on.
    pub fn resume(&self) {
        lock(&self.0.health).resume(Instant::now());
    }

    /// Take no more calls, and end the program when those that it has are done. For a plugin that another version has
    /// replaced, although somebody still holds on to this one.
    pub fn end(&self) {
        self.0.has_ended.store(true, Ordering::Relaxed);
        lock(&self.0.now).retire();
    }

    /// Call one of the plugin's functions.
    ///
    /// # Errors
    ///
    /// Whatever the plugin does, this ends in time. What an error means depends on what was asked (record 0018,
    /// Decision 8), and that is up to whoever calls.
    pub async fn call(&self, purpose: Purpose, function: &str, input: &Value) -> Result<Value, Failed> {
        self.call_within(purpose.limits(), function, input).await
    }

    /// The same, with other limits.
    ///
    /// # Errors
    ///
    /// As [`Plugin::call`].
    pub async fn call_within(&self, limits: Limits, function: &str, input: &Value) -> Result<Value, Failed> {
        self.call_for(&*self.0.site, limits, function, input).await
    }

    /// The same, where `site` answers what the plugin asks in this call. It can depend on who has set the call off.
    ///
    /// # Errors
    ///
    /// As [`Plugin::call`].
    pub async fn call_for(
        &self,
        site: &dyn Site,
        limits: Limits,
        function: &str,
        input: &Value,
    ) -> Result<Value, Failed> {
        self.call_and_read(site, limits, function, input, Ok).await
    }

    /// The same, where `read` makes of the answer what the site needs. An answer that isn't right is a failure of the plugin
    /// like any other.
    ///
    /// # Errors
    ///
    /// As [`Plugin::call`].
    pub async fn call_and_read<T>(
        &self,
        site: &dyn Site,
        limits: Limits,
        function: &str,
        input: &Value,
        read: impl FnOnce(Value) -> Result<T, String> + Send,
    ) -> Result<T, Failed> {
        if let Some(why) = self.paused() {
            return Err(Failed::Paused(why));
        }
        let request = serde_json::to_vec(&Request { function, input }).unwrap_or_default();
        if request.len() > LONGEST {
            return Err(Failed::TooLong);
        }
        let answer = self.0.call(site, limits, &request).await;
        let answer = answer.and_then(|answer| read(answer).map_err(Failed::Answer));
        match &answer {
            _ if !site.counts() => {}
            Ok(_) => self.0.count(true),
            // Not the plugin's doing. A program that can't be started is counted where that happens.
            Err(Failed::Busy | Failed::TooLong | Failed::Paused(_) | Failed::CannotStart(_)) => {}
            // Without the others, it may have been done in time.
            Err(Failed::Plugin(Why::AllTime)) if site.has_held_up() >= limits.all / 2 => {}
            Err(_) => self.0.count(false),
        }
        answer
    }
}

impl Inner {
    fn count(&self, went_well: bool) {
        let paused = lock(&self.health).count(Instant::now(), went_well);
        if let Some(why) = paused {
            tracing::warn!(
                plugin = self.which.name,
                ?why,
                "a plugin failed too often, and is paused"
            );
            // It needs no program meanwhile.
            lock(&self.now).retire();
        }
    }

    async fn call(self: &Arc<Self>, site: &dyn Site, limits: Limits, request: &[u8]) -> Result<Value, Failed> {
        // Whoever waits gives up after half as long again. The plugin's time begins when it hears of the call, because the line
        // isn't its doing.
        let in_line = tokio::time::Instant::now() + limits.all / 2;
        let (program, mut call) = loop {
            let program = timeout_at(in_line, self.program())
                .await
                .map_err(|_| Failed::Busy)?
                .map_err(Failed::CannotStart)?;
            let Ok(Some(turn)) = timeout_at(in_line, program.turn(!site.counts())).await else {
                return Err(Failed::Busy);
            };
            // None: it ended while this waited.
            if let Some(call) = program.call(limits, request, turn).map_err(cannot)? {
                break (program, call);
            }
        };
        if program.count() >= self.host.settings().replaced_after_calls {
            self.replace(&program);
        }
        let until = tokio::time::Instant::now() + limits.all;
        // The clock inside comes first, and says more.
        timeout_at(until + LATER, self.converse(site, &program, &mut call))
            .await
            .unwrap_or(Err(Failed::Plugin(Why::AllTime)))
    }

    /// Answer what the plugin asks, until it's done.
    async fn converse(&self, site: &dyn Site, program: &Program, call: &mut Call) -> Result<Value, Failed> {
        let mut heard = call.hear().await;
        loop {
            match heard {
                Some(Heard::Done(answer)) => {
                    return match serde_json::from_slice(&answer) {
                        Ok(Answer::Ok(value)) => Ok(value),
                        Ok(Answer::Error(why)) => Err(Failed::Said(why)),
                        Err(error) => Err(Failed::Answer(error.to_string())),
                    };
                }
                Some(Heard::Failed(why)) => return Err(Failed::Plugin(why)),
                None => return Err(Failed::Ended(program.why_it_ended())),
                Some(Heard::Ask { question, content }) => {
                    let answer = match serde_json::from_slice(&content) {
                        Ok(asked) => tokio::select! {
                            answer = site.answer(&self.which.name, asked) => answer,
                            // Its time is over, or its program has ended. Nobody needs the answer any more.
                            other = call.hear() => {
                                heard = other;
                                continue;
                            }
                        },
                        Err(error) => Err(format!("the question can't be read: {error}")),
                    };
                    let answer = answer.map_or_else(Answer::Error, Answer::Ok);
                    let mut content = serde_json::to_vec(&answer).unwrap_or_default();
                    if content.len() > LONGEST {
                        let too_long = Answer::Error("the answer is too long".to_owned());
                        content = serde_json::to_vec(&too_long).unwrap_or_default();
                    }
                    call.answer(question, content).map_err(cannot)?;
                    heard = call.hear().await;
                }
            }
        }
    }

    /// The program that runs, or a new one when it has ended.
    async fn program(self: &Arc<Self>) -> Result<Arc<Program>, CannotStart> {
        let now = Arc::clone(&lock(&self.now));
        if !now.has_ended() {
            return Ok(now);
        }
        if self.has_ended.load(Ordering::Relaxed) {
            return Err(CannotStart::System("it was replaced".to_owned()));
        }
        // In a task of its own: when this call gives up, the next one still has a program.
        let inner = Arc::clone(self);
        let started = tokio::spawn(async move {
            let _alone = inner.starting.lock().await;
            let now = Arc::clone(&lock(&inner.now));
            // Somebody else has started it meanwhile.
            if !now.has_ended() {
                return Ok(now);
            }
            inner.start_another().await
        });
        started.await.map_err(|error| CannotStart::System(error.to_string()))?
    }

    /// Only while `starting` is held.
    async fn start_another(self: &Arc<Self>) -> Result<Arc<Program>, CannotStart> {
        let started = self.host.program(&self.which).await;
        if let Err(why) = &started {
            tracing::warn!(plugin = self.which.name, %why, "a plugin's program can't be started");
            // Trouble with the system isn't the plugin's.
            if !matches!(why, CannotStart::System(_)) {
                self.count(false);
            }
        }
        let program = Arc::new(started?);
        let old = std::mem::replace(&mut *lock(&self.now), Arc::clone(&program));
        old.retire();
        // Somebody has ended it meanwhile.
        if self.has_ended.load(Ordering::Relaxed) {
            program.retire();
        }
        self.replace_in_time(&program);
        Ok(program)
    }

    /// Start a new program beside this one, which finishes what it has. Nobody waits for it.
    fn replace(self: &Arc<Self>, old: &Arc<Program>) {
        if self.is_replacing.swap(true, Ordering::Relaxed) {
            return;
        }
        let (inner, old) = (Arc::clone(self), Arc::clone(old));
        tokio::spawn(async move {
            let alone = inner.starting.lock().await;
            // It may have ended, and have been replaced, while this waited.
            let is_the_one = Arc::ptr_eq(&lock(&inner.now), &old) && !old.has_ended();
            let is_the_one = is_the_one && !inner.has_ended.load(Ordering::Relaxed);
            let went_well = !is_the_one || inner.start_another().await.is_ok();
            drop(alone);
            if !went_well {
                sleep(TRY_AGAIN).await;
            }
            inner.is_replacing.store(false, Ordering::Relaxed);
        });
    }

    /// Replace this program when its time is over. One that nobody has called has nothing in it, and stays.
    fn replace_in_time(self: &Arc<Self>, program: &Arc<Program>) {
        let after = self.host.settings().replaced_after;
        let (inner, program): (Weak<Self>, Weak<Program>) = (Arc::downgrade(self), Arc::downgrade(program));
        tokio::spawn(async move {
            loop {
                sleep(after).await;
                let (Some(inner), Some(program)) = (inner.upgrade(), program.upgrade()) else {
                    return;
                };
                if program.has_ended() {
                    return;
                }
                if program.count() > 0 {
                    inner.replace(&program);
                }
            }
        });
    }
}

#[allow(clippy::needless_pass_by_value)] // For `map_err`.
fn cannot(error: std::io::Error) -> Failed {
    Failed::CannotStart(CannotStart::System(error.to_string()))
}
