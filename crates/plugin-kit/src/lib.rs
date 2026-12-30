//! What `componentor-plugin` does for people who make plugins (record 0018, step 7). `docs/plugins/` says how to use it.
//!
//! | Module | What it does |
//! |---|---|
//! | `new` | writes the folder of a new plugin, which works at once |
//! | `source` | reads such a folder, builds it and makes a package of it |
//! | `key` | the key that its maker signs with |
//!
//! It's a program of its own, so that nothing that signs is in the one that people run their site with.

pub mod key;
pub mod new;
pub mod source;

/// What went wrong, for the person at the terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

pub type Result<T> = std::result::Result<T, Error>;

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

fn no<T>(why: impl Into<String>) -> Result<T> {
    Err(Error(why.into()))
}

/// Say what it was about.
trait About<T> {
    fn about(self, what: impl std::fmt::Display) -> Result<T>;
}

impl<T, E: std::fmt::Display> About<T> for std::result::Result<T, E> {
    fn about(self, what: impl std::fmt::Display) -> Result<T> {
        self.map_err(|error| Error(format!("{what}: {error}")))
    }
}
