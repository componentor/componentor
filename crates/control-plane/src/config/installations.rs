use componentor_migrations::Release;
use laravel::config::Section;

/// Counting the installations of Componentor (record 0008, Decision 17).
#[derive(Debug, Section)]
pub struct Installations {
    /// Without this, the address that they call is like any other that doesn't exist. It also stays closed until the
    /// policy says how they are counted: see `COUNTING_WORDS_FROM`.
    #[env("INSTALLATIONS_OPEN", default = false)]
    pub is_open: bool,
    /// What they hear in return, such as `0.1.0`. Without it they hear nothing. Set it after a version can be
    /// downloaded, never before.
    #[env("NEWEST_VERSION")]
    pub newest: Option<Release>,
}
