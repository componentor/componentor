//! What one call may take (record 0018, Decision 7).

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// The longest question or answer, in bytes of JSON.
pub const LONGEST: usize = 1_000_000;
/// The most code that a plugin has, in bytes of WebAssembly.
pub const MOST_CODE: usize = 8_000_000;
/// So many calls of one plugin run at the same time. More of them wait.
pub const AT_ONCE: usize = 16;
/// Of these, so many can be for calls that anybody on the internet sets off. The others always get through, such as a check
/// before something is published.
pub const FOR_ANYBODY: usize = 12;

/// Who waits for a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Purpose {
    /// A visitor who opens a page.
    Visitor,
    /// A person who saves something.
    Saving,
    /// Nobody.
    Background,
}

/// What a call may take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    /// The plugin's own time: what it uses of the processor. So a busy server doesn't end honest calls.
    pub own: Duration,
    /// With everything it waits for, by the clock.
    pub all: Duration,
    /// Its memory in bytes.
    pub memory: usize,
    /// How often it may ask the site.
    pub questions: u32,
}

impl Purpose {
    #[must_use]
    pub const fn limits(self) -> Limits {
        match self {
            Self::Visitor => Limits {
                own: Duration::from_millis(100),
                all: Duration::from_secs(2),
                memory: 64 << 20,
                questions: 100,
            },
            Self::Saving => Limits {
                own: Duration::from_secs(1),
                all: Duration::from_secs(10),
                memory: 64 << 20,
                questions: 500,
            },
            Self::Background => Limits {
                own: Duration::from_secs(60),
                all: Duration::from_secs(600),
                memory: 256 << 20,
                questions: 10_000,
            },
        }
    }
}
