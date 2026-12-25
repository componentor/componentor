use laravel::config::Section;

/// Where this server hears about new versions (record 0012, Decisions 1 and 2). Each site decides for itself too.
#[derive(Debug, Section)]
pub struct Updates {
    /// Off for the whole server, whatever the site says.
    #[env("COMPONENTOR_UPDATES", default = true)]
    pub allowed: bool,
    /// Another place with the same files. It can be anybody's: only what our key has signed is installed.
    #[env("UPDATES_FROM", default = "https://github.com/componentor/componentor/releases/download".to_owned())]
    pub from: String,
}
