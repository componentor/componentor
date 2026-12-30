//! What the server and a plugin's programs say to each other, through two pipes.
//!
//! Every message begins with its length, what it is, and the numbers of the call and the question. Those are outside the
//! JSON, so that the thread that passes messages on never reads what a plugin wrote.

use std::io::{self, Read, Write};

use serde::{Deserialize, Serialize};

use crate::limits::{LONGEST, Limits};

/// Before the content: its length (4 bytes), the kind (1), the call (8) and the question (4).
pub const BEFORE: usize = 17;
/// More than the finished code of any plugin of 8 MB.
pub const LONGEST_CODE: usize = 100_000_000;
/// What stands around a plugin's own JSON.
pub const AROUND: usize = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    /// To a program, first: [`Start`].
    Start = 1,
    /// To a program: a plugin to compile, or its finished code. From the one that compiles: the finished code.
    Code = 2,
    /// From a program: [`Walls`]. Nothing of the plugin is sent before.
    Walls = 3,
    /// From a program: it can be called. The content is another [`Wall`].
    Ready = 4,
    /// From a program: this plugin can't be used. The content is [`Unusable`].
    Unusable = 5,
    /// To a plugin. The content is the [`Limits`] and then the request.
    Call = 6,
    /// From a plugin.
    Ask = 7,
    /// To a plugin.
    Answer = 8,
    /// From a plugin.
    Done = 9,
    /// From a program: the call failed. The content is [`Why`].
    Failed = 10,
    /// To a program: nobody waits for this call any more.
    Stop = 11,
}

impl Kind {
    const ALL: [Self; 11] = [
        Self::Start,
        Self::Code,
        Self::Walls,
        Self::Ready,
        Self::Unusable,
        Self::Call,
        Self::Ask,
        Self::Answer,
        Self::Done,
        Self::Failed,
        Self::Stop,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub kind: Kind,
    pub call: u64,
    pub question: u32,
    pub content: Vec<u8>,
}

/// What comes before the content, as numbers.
#[derive(Debug, Clone, Copy)]
pub struct Head {
    pub kind: Kind,
    pub call: u64,
    pub question: u32,
    pub length: usize,
}

fn wrong(what: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.into())
}

impl Head {
    pub fn read(bytes: &[u8; BEFORE], longest: usize) -> io::Result<Self> {
        let [l0, l1, l2, l3, kind, c0, c1, c2, c3, c4, c5, c6, c7, q0, q1, q2, q3] = *bytes;
        let length = u32::from_le_bytes([l0, l1, l2, l3]) as usize;
        if length > longest {
            return Err(wrong(format!("it says that {length} bytes come")));
        }
        Ok(Self {
            kind: *Kind::ALL
                .iter()
                .find(|known| **known as u8 == kind)
                .ok_or_else(|| wrong(format!("{kind} is no kind of message")))?,
            call: u64::from_le_bytes([c0, c1, c2, c3, c4, c5, c6, c7]),
            question: u32::from_le_bytes([q0, q1, q2, q3]),
            length,
        })
    }

    pub fn with(self, content: Vec<u8>) -> Frame {
        Frame {
            kind: self.kind,
            call: self.call,
            question: self.question,
            content,
        }
    }
}

impl Frame {
    #[must_use]
    pub const fn new(kind: Kind, call: u64, question: u32, content: Vec<u8>) -> Self {
        Self {
            kind,
            call,
            question,
            content,
        }
    }

    pub fn json(kind: Kind, call: u64, content: &impl Serialize) -> io::Result<Self> {
        Ok(Self::new(kind, call, 0, serde_json::to_vec(content)?))
    }

    /// In one piece, so that it's one question to the system.
    pub fn bytes(&self) -> io::Result<Vec<u8>> {
        let length = u32::try_from(self.content.len()).map_err(|_| wrong("too long"))?;
        let mut all = Vec::with_capacity(BEFORE + self.content.len());
        all.extend(length.to_le_bytes());
        all.push(self.kind as u8);
        all.extend(self.call.to_le_bytes());
        all.extend(self.question.to_le_bytes());
        all.extend(&self.content);
        Ok(all)
    }

    pub fn write(&self, to: &mut impl Write) -> io::Result<()> {
        to.write_all(&self.bytes()?)
    }

    pub fn read(from: &mut impl Read, longest: usize) -> io::Result<Self> {
        let mut before = [0; BEFORE];
        from.read_exact(&mut before)?;
        let head = Head::read(&before, longest)?;
        // Room is only taken for what really comes.
        let mut content = Vec::new();
        if from.take(head.length as u64).read_to_end(&mut content)? != head.length {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(head.with(content))
    }
}

/// How a program is started.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Start {
    /// The most memory for the whole program, in bytes. Linux watches over it, and elsewhere the server does.
    pub memory: u64,
    /// The most memory for all calls together that run at the same time.
    pub plugin_memory: usize,
    /// The most time of the processor for the whole program, in seconds. For the one that compiles.
    pub processor: Option<u64>,
}

/// Something that keeps a plugin in, besides the engine (Decision 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WallName {
    /// Linux: a short list of what the program may ask the system.
    Seccomp,
    /// Linux: no files, connections or signals.
    Landlock,
    /// Linux: no new code after the plugin is in place.
    NoNewCode,
    /// macOS: `sandbox_init`.
    Sandbox,
    /// No new files, connections or programs, by the oldest limits of Unix.
    Limits,
}

/// Whether one of them is up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wall {
    pub name: WallName,
    pub is_up: bool,
    /// What the system said, such as a version or the reason.
    pub said: String,
}

impl Wall {
    #[must_use]
    pub fn new(name: WallName, result: Result<String, String>) -> Self {
        let is_up = result.is_ok();
        let (Ok(said) | Err(said)) = result;
        Self { name, is_up, said }
    }
}

/// Why a plugin can't be used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unusable {
    /// The finished code is of another engine or computer. It must be compiled again.
    OtherCode(String),
    /// The plugin itself isn't right.
    Plugin(String),
}

/// Why a call failed, as the plugin's program says it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Why {
    OwnTime,
    AllTime,
    Memory,
    Questions,
    TooLong,
    Interface(String),
    Trap(String),
    /// Nobody waited any more.
    Stopped,
}

/// A call's limits and request in one content.
pub fn call(limits: &Limits, request: &[u8]) -> io::Result<Vec<u8>> {
    let limits = serde_json::to_vec(limits)?;
    let mut all = u32::try_from(limits.len())
        .map_err(|_| wrong("too long"))?
        .to_le_bytes()
        .to_vec();
    all.extend(limits);
    all.extend(request);
    Ok(all)
}

pub fn split_call(content: &[u8]) -> io::Result<(Limits, &[u8])> {
    let (length, rest) = content.split_first_chunk::<4>().ok_or_else(|| wrong("no limits"))?;
    let (limits, request) = rest
        .split_at_checked(u32::from_le_bytes(*length) as usize)
        .ok_or_else(|| wrong("no limits"))?;
    Ok((serde_json::from_slice(limits)?, request))
}

/// The most that a plugin's program may send in one message.
pub const LONGEST_MESSAGE: usize = LONGEST + AROUND;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::Purpose;

    #[test]
    fn a_message_comes_back_as_it_was() {
        for kind in Kind::ALL {
            let frame = Frame::new(kind, u64::MAX - 1, 7, b"content".to_vec());
            let bytes = frame.bytes().unwrap();
            assert_eq!(Frame::read(&mut &bytes[..], 7).unwrap(), frame);
            // A longer one than allowed, and one that ends too early.
            assert!(Frame::read(&mut &bytes[..], 6).is_err());
            assert!(Frame::read(&mut &bytes[..bytes.len() - 1], 7).is_err());
        }
        let mut other = Frame::new(Kind::Done, 0, 0, Vec::new()).bytes().unwrap();
        other[4] = 99;
        assert!(Frame::read(&mut &other[..], 0).is_err());
    }

    #[test]
    fn a_call_has_its_limits_with_it() {
        let limits = Purpose::Saving.limits();
        let content = call(&limits, b"{}").unwrap();
        assert_eq!(split_call(&content).unwrap(), (limits, &b"{}"[..]));
        for part in [&content[..0], &content[..3], &content[..20]] {
            assert!(split_call(part).is_err());
        }
    }
}
