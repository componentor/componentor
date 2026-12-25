use laravel::config::Section;

/// Whether visitors' browsers are told to use only HTTPS for this site from now on. They remember that for a year,
/// so an owner who may have to go back to plain HTTP turns it off. It's only ever said in production, at an
/// `https://` address.
#[derive(Debug, Section)]
pub struct Https {
    #[env("STRICT_TRANSPORT_SECURITY", default = true)]
    pub always: bool,
}
