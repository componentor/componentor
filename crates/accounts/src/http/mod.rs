//! What every page with a session needs (record 0003, Decision 20).

mod cookies;
mod messages;
mod pages;
mod return_path;
mod session;
mod transport_security;

pub(crate) use cookies::short_cookies;
pub use messages::{said, saying};
pub use pages::account_page;
pub use return_path::return_path;
pub use session::{is_by_itself, is_from_our_pages, with_session, with_session_behind, with_session_for_api};
pub use transport_security::{promises_https, strict_transport_security};

/// Asks a device for a passkey, for forms with `data-passkey`. See the top of the file.
pub const PASSKEY_SCRIPT: &[u8] = include_bytes!("../../resources/passkeys.js");
