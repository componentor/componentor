//! What others do, as it happens, for whoever has the dashboard open (record 0006, decision 10).
//!
//! The change log is what everyone follows. Its positions become visible in order, so "everything after N" misses
//! nothing and repeats nothing, also after a lost connection.
//!
//! | Module | What it does |
//! |---|---|
//! | `watch` | reads the log once for everyone who listens on this copy of the server |
//! | `listener` | one open page: what it has heard, who it belongs to and what they may know |

mod listener;
mod watch;

use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

pub use listener::{Listener, Next, NotNow, Why};
pub use watch::{AT_ONCE, MOST_AT_ONCE, Watch, head};

/// Registers the one watch of this copy of the server.
#[derive(Debug)]
pub struct LiveServiceProvider;

impl ServiceProvider for LiveServiceProvider {
    fn register(&self, app: &mut Registrar) {
        app.singleton(async |_| Ok(Watch::default()));
    }
}
