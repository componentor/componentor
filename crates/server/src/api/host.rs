//! The server's clock and random source, and the elements that pages are made of, as the core's operations need them.

use std::sync::{Mutex, PoisonError, RwLock};

#[cfg(unix)]
use componentor_core::Error;
#[cfg(unix)]
use componentor_core::changeset::Beside;
use componentor_core::operations::Host;
#[cfg(unix)]
use componentor_core::operations::{Live, Objection, Proposal};
use componentor_core::page::Elements;
use componentor_core::ports::{Clock, Rng};
use componentor_core::{Hlc, HlcClock, NodeId, Result, Timestamp};

use crate::changes::{SystemClock, SystemRandom};

/// One for the whole server, so that its clock never gives the same value twice.
#[derive(Debug)]
pub struct ServerHost {
    clock: Mutex<HlcClock>,
    elements: RwLock<Elements>,
}

impl ServerHost {
    /// A host with a node number of its own. Each start of the server is a new node, which is enough to tell
    /// apart what two servers do in the same millisecond.
    ///
    /// # Errors
    ///
    /// Returns an error when the operating system gives no random bytes.
    pub fn start() -> Result<Self> {
        let mut node = [0; 8];
        SystemRandom.fill_bytes(&mut node)?;
        // The clocks it takes in are the site's own, from its database. A row that was written while a clock
        // was wrong must not make its entry impossible to edit.
        let clock = HlcClock::new(NodeId(u64::from_be_bytes(node))).with_max_drift(i64::MAX);
        Ok(Self {
            clock: Mutex::new(clock),
            elements: RwLock::new(Elements::built_in()),
        })
    }

    /// From now on, pages are made with these elements (record 0001, decision 86). It's one step: whoever has begun
    /// with the ones from before goes on with them to the end, and nobody waits.
    pub fn replace_elements(&self, elements: Elements) {
        *self.elements.write().unwrap_or_else(PoisonError::into_inner) = elements;
    }
}

impl Clock for ServerHost {
    fn now(&self) -> Timestamp {
        SystemClock.now()
    }
}

impl Rng for ServerHost {
    fn fill_bytes(&self, buffer: &mut [u8]) -> Result<()> {
        SystemRandom.fill_bytes(buffer)
    }
}

impl Host for ServerHost {
    fn tick(&self, after: Option<Hlc>) -> Result<Hlc> {
        // The clock is whole after every step, so one that panicked did no harm.
        let mut clock = self.clock.lock().unwrap_or_else(PoisonError::into_inner);
        match after {
            Some(after) => clock.observe(after, self.now()),
            None => clock.tick(self.now()),
        }
    }

    fn elements(&self) -> Elements {
        // A request keeps those that it began with, also when a plugin changes meanwhile.
        #[cfg(unix)]
        if let Some(elements) = crate::plugins::elements_here() {
            return elements;
        }
        // A set is whole before it gets here, so nobody can have left half of one behind.
        self.elements.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn origin(&self) -> &'static str {
        "server"
    }

    /// The plugins that have a say in it.
    #[cfg(unix)]
    async fn objections(&self, proposal: &Proposal<'_>) -> Result<Vec<Objection>> {
        crate::plugins::hooks::objections(proposal)
            .await
            .map_err(|error| failed(&error))
    }

    #[cfg(unix)]
    async fn is_kept_beside(&self, post_type: &str) -> Result<bool> {
        crate::plugins::types::is_kept_beside(post_type)
            .await
            .map_err(|error| failed(&error))
    }

    #[cfg(unix)]
    async fn beside(&self, live: &Live<'_>) -> Result<Vec<Beside>> {
        let answer = crate::plugins::types::beside(live).await;
        answer
            .map_err(|error| failed(&error))?
            .map_err(|no| Error::Stopped(vec![no]))
    }
}

#[cfg(unix)]
fn failed(error: &laravel::Error) -> Error {
    Error::Port {
        port: "plugins",
        message: error.to_string(),
    }
}
