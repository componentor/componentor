//! How one thread talks with the server about one call, while others do the same.

use std::io;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::limits::Limits;
use crate::wire::{Frame, Kind, Why};

/// What the thread that reads gives to one that works.
pub enum Mail {
    Call {
        call: u64,
        limits: Limits,
        request: Vec<u8>,
    },
    Answer {
        call: u64,
        question: u32,
        answer: Vec<u8>,
    },
    /// Nobody waits for this call any more.
    Stop {
        call: u64,
    },
}

/// The way out, one message at a time.
#[derive(Clone, Default)]
pub struct Out(Arc<Mutex<()>>);

impl Out {
    pub fn write(&self, frame: &Frame) -> io::Result<()> {
        let bytes = frame.bytes()?;
        let _alone = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        io::Write::write_all(&mut *super::output(), &bytes)
    }
}

pub struct Conversation {
    pub mail: Receiver<Mail>,
    pub out: Out,
    pub call: u64,
}

impl Conversation {
    /// Ask the site, and wait for so long.
    pub fn ask(&self, question: u32, content: Vec<u8>, left: Duration) -> Result<Vec<u8>, Why> {
        let until = Instant::now() + left;
        // Without a server there is no answer either, and the program ends soon.
        let _ = self.out.write(&Frame::new(Kind::Ask, self.call, question, content));
        loop {
            match self.mail.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(Mail::Answer {
                    call,
                    question: to,
                    answer,
                }) if call == self.call && to == question => return Ok(answer),
                Ok(Mail::Stop { call }) if call == self.call => return Err(Why::Stopped),
                // An answer that came too late for an earlier call.
                Ok(_) => {}
                Err(_) => return Err(Why::AllTime),
            }
        }
    }
}
