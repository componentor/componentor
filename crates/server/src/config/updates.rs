use laravel::config::Section;

/// Where this server hears about new versions (record 0012, Decisions 1 and 2). Each site decides for itself too.
#[derive(Debug, Section)]
pub struct Updates {
    /// Off for the whole server, whatever the site says.
    #[env("COMPONENTOR_UPDATES", default = true)]
    pub allowed: bool,
    /// Whoever runs this server for the site changes its version, and makes a backup first (record 0011, Decision 11). The
    /// site then offers none and asks nobody.
    #[env("COMPONENTOR_UPDATES_BY_HOST", default = false)]
    pub by_host: bool,
    /// Another place with the same files. It can be anybody's: only what our key has signed is installed.
    #[env("UPDATES_FROM", default = "https://github.com/componentor/componentor/releases/download".to_owned())]
    pub from: String,
}
