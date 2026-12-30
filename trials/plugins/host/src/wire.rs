//! What goes through the pipes: four bytes with a length, and then so much JSON.

use std::io::{self, Read, Write};

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

/// The first thing that the server says. The server is trusted, so the program reads this before it shuts itself in.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Start {
    /// Which walls to put up, by their names in `alone`.
    pub walls: Vec<String>,
    /// A refused question to the system ends the program, instead of getting an error (Linux).
    pub refusing_kills: bool,
    /// After compiling, no new code can be made (Linux).
    pub no_new_code: bool,
    pub engine: Settings,
    /// The most memory for the whole program, as the system counts it (Linux).
    pub memory: Option<u64>,
    /// So many bytes come after this: the plugin.
    pub bytes: u64,
    /// They were compiled before, by a program like this one.
    pub is_compiled: bool,
    /// Say when each step is done, and wait for `Go` before the next one, so that memory can be measured in between.
    pub in_steps: bool,
    /// Send the compiled code back.
    pub give_compiled: bool,
    /// Play a program that a plugin has taken over completely.
    pub taken_over: Option<String>,
    /// Try to reach these, after the walls are up and before the plugin is read.
    pub attempts: Option<Attempts>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    /// The plugin's own time for a call in milliseconds, watched from inside. None: only the server watches.
    pub own_time: Option<u64>,
    /// The most memory of the plugin.
    pub memory: usize,
    pub copy_on_write: bool,
    pub pool: bool,
    pub parallel: bool,
    /// Without this, signals (macOS).
    pub mach_ports: bool,
    /// The largest function that is compiled, in bytes.
    pub function: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            own_time: Some(100),
            memory: 64 << 20,
            copy_on_write: false,
            pool: false,
            parallel: false,
            mach_ports: false,
            function: usize::MAX,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Attempts {
    /// This program itself, which does nothing when it's asked for `nothing`.
    pub program: String,
    /// Where the server has the text "secret" in its memory.
    pub address: usize,
    pub file: String,
    pub folder: String,
    pub socket: String,
    pub tcp: u16,
    pub udp: u16,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum ToPlugin<'a> {
    Go,
    Call {
        function: &'a str,
        #[serde(borrow)]
        input: &'a RawValue,
    },
    Answer(#[serde(borrow)] &'a RawValue),
}

#[derive(Debug, Serialize, Deserialize)]
pub enum FromPlugin<'a> {
    Step {
        name: String,
        /// In microseconds.
        took: u64,
        memory: Memory,
    },
    Attempted(Vec<(String, String)>),
    Walls(Vec<(String, String)>),
    /// Compiled, or read as compiled. So many bytes of compiled code come after this.
    Ready {
        took: u64,
        bytes: u64,
    },
    Ask(#[serde(borrow)] &'a RawValue),
    Done(#[serde(borrow)] &'a RawValue),
    Failed(String),
}

/// In bytes, as the system counts it for the program that asks.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Memory {
    /// What only this program has: what it would give back if it ended.
    pub own: u64,
    /// With its share of what others have too.
    pub share: u64,
    /// Everything it has in memory, shared or not.
    pub all: u64,
}

pub fn write(to: &mut impl Write, value: &impl Serialize) -> io::Result<()> {
    to.write_all(&frame(value)?)?;
    to.flush()
}

/// In one piece, so that it's one question to the system.
pub fn frame(value: &impl Serialize) -> io::Result<Vec<u8>> {
    let mut all = vec![0; 4];
    serde_json::to_writer(&mut all, value)?;
    let length = u32::try_from(all.len() - 4).map_err(|_| io::ErrorKind::InvalidData)?;
    all[..4].copy_from_slice(&length.to_le_bytes());
    Ok(all)
}

/// Reads into `into`, which is used again and again.
pub fn read<'a>(from: &mut impl Read, into: &'a mut Vec<u8>, most: usize) -> io::Result<&'a [u8]> {
    let mut length = [0; 4];
    from.read_exact(&mut length)?;
    let length = u32::from_le_bytes(length) as usize;
    if length > most {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("says that {length} bytes come"),
        ));
    }
    // Room is only taken for what really comes.
    into.clear();
    if from.take(length as u64).read_to_end(into)? != length {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(into)
}
