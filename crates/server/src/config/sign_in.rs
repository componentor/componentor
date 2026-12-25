use laravel::config::Section;
use laravel::str::Uuid;

/// Signing in with an account at componentor.com (record 0011, Decision 2). It takes both the address and the ID of this
/// site there. Without them no page says anything about it, and its addresses don't exist.
#[derive(Debug, Section)]
pub struct SignIn {
    /// Where the browser goes to sign in, such as `https://componentor.com`.
    #[env("SIGN_IN_FROM")]
    pub from: Option<String>,
    /// Where this server asks who came, if that's another address than the browser's.
    #[env("SIGN_IN_ASKS")]
    pub asks: Option<String>,
    /// This site, as it's called there.
    #[env("SIGN_IN_SITE")]
    pub site: Option<Uuid>,
}
