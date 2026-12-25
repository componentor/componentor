use laravel::config::Section;

/// Whether this server may tell componentor.com once a day that it's there (record 0008, Decision 17). Each site
/// decides for itself too.
#[derive(Debug, Section)]
pub struct Contact {
    #[env("COMPONENTOR_CONTACT", default = true)]
    pub allowed: bool,
}
