//! The server's side: it starts the programs, calls plugins, and answers what they ask.

mod file;
mod host;
mod kept;
mod plugin;
mod process;
mod watch;

use std::io;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;
use tokio::process::{Child, Command};

pub use file::program;
pub use host::Host;
pub use kept::Sum;
pub use plugin::Plugin;

use crate::health::Paused;
use crate::wire::Why;

/// Answers what plugins ask. The site is behind it, and tests use a stand-in.
#[async_trait]
pub trait Site: Send + Sync + 'static {
    /// `plugin` is the name of the one that asks. It comes from the program that asks, never from what it says.
    ///
    /// # Errors
    ///
    /// The plugin reads the text.
    async fn answer(&self, plugin: &str, question: Value) -> Result<Value, String>;

    /// Whether it says something about the plugin that this call went well or didn't. It doesn't when anybody on the
    /// internet can make it fail.
    fn counts(&self) -> bool {
        true
    }

    /// How long the plugin has waited in this call for something that others held up, and not for what it asked.
    fn has_held_up(&self) -> Duration {
        Duration::ZERO
    }
}

/// Starts a program. The server has rules of its own for that, such as which signals it hears.
#[async_trait]
pub trait Launch: Send + Sync + 'static {
    /// # Errors
    ///
    /// When the program can't be started.
    async fn launch(&self, mut command: Command) -> io::Result<Child> {
        command.spawn()
    }
}

/// What a site may change, and tests make shorter.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The most that compiling takes of the processor and of memory.
    pub compiling_time: Duration,
    pub compiling_memory: u64,
    /// The most memory of a plugin's program. Its calls get all but [`Settings::BESIDES`].
    pub memory: u64,
    /// A plugin's program is replaced after so long, and after so many calls.
    pub replaced_after: Duration,
    pub replaced_after_calls: u64,
}

impl Settings {
    /// What a plugin's program needs besides the memory of its calls: finished code, messages and itself.
    pub const BESIDES: u64 = 192 << 20;
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            compiling_time: Duration::from_secs(60),
            compiling_memory: 512 << 20,
            memory: (512 << 20) + Self::BESIDES,
            replaced_after: Duration::from_secs(600),
            replaced_after_calls: 10_000,
        }
    }
}

/// Why a plugin can't be started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CannotStart {
    /// A name has small letters, digits and hyphens.
    Name,
    /// The plugin has more code than [`crate::limits::MOST_CODE`].
    TooLarge,
    /// The plugin's file changed after it was started the first time.
    Changed,
    /// The plugin itself isn't right.
    Plugin(String),
    /// Compiling it took too much time or memory, or ended the program that did it.
    Compiling(String),
    /// Our own trouble: a file that can't be read, or a program that doesn't start.
    System(String),
}

/// Why a call has no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failed {
    Paused(Paused),
    /// All threads were taken for as long as the call may take.
    Busy,
    /// What the site gave is longer than [`crate::limits::LONGEST`].
    TooLong,
    CannotStart(CannotStart),
    /// The plugin took too much, broke down or went outside the interface.
    Plugin(Why),
    /// It answered with an error of its own.
    Said(String),
    /// Its answer isn't one.
    Answer(String),
    /// Its program ended, or was ended.
    Ended(Arc<str>),
}

impl std::fmt::Display for CannotStart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Name => f.write_str("a plugin's name has only small letters, digits and hyphens"),
            Self::TooLarge => f.write_str("the plugin has too much code"),
            Self::Changed => f.write_str("the plugin's file has changed"),
            Self::Plugin(why) => write!(f, "the plugin can't be used: {why}"),
            Self::Compiling(why) => write!(f, "the plugin can't be compiled: {why}"),
            Self::System(why) => write!(f, "the plugin's program can't be started: {why}"),
        }
    }
}

impl std::error::Error for CannotStart {}

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Paused(_) => f.write_str("the plugin is paused"),
            Self::Busy => f.write_str("the plugin has too much to do"),
            Self::TooLong => f.write_str("the request is too long"),
            Self::CannotStart(why) => why.fmt(f),
            Self::Plugin(Why::OwnTime) => f.write_str("the plugin used too much of the processor"),
            Self::Plugin(Why::AllTime | Why::Stopped) => f.write_str("the plugin took too long"),
            Self::Plugin(Why::Memory) => f.write_str("the plugin wanted too much memory"),
            Self::Plugin(Why::Questions) => f.write_str("the plugin asked too often"),
            Self::Plugin(Why::TooLong) => f.write_str("the plugin wrote too much"),
            Self::Plugin(Why::Interface(why) | Why::Trap(why)) => write!(f, "the plugin broke down: {why}"),
            Self::Said(why) => write!(f, "the plugin says: {why}"),
            Self::Answer(why) => write!(f, "the plugin's answer can't be read: {why}"),
            Self::Ended(why) => write!(f, "the plugin's program ended: {why}"),
        }
    }
}

impl std::error::Error for Failed {}
