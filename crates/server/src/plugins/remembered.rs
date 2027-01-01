//! Visitors whom a plugin knows again (record 0019, step 3). The site gives somebody a cookie when they have done something with
//! the plugin, such as put something in a cart, and never for looking at a page.
//!
//! The plugin gets only a [key](Known::key) that is made from what the cookie says. So whoever sees its tables can't make
//! themselves a cookie from them, and no plugin can find somebody whom another one knows.

use componentor_accounts::session::hex;
use componentor_core::ports::Rng as _;
use componentor_plugin_package::Permission;
use laravel::config::config;
use laravel::http::HeaderMap;
use sha2::{Digest as _, Sha256};

use super::set::Ready;
use crate::changes::SystemRandom;

/// How long they are known after the last time that they did something. No cookie of the site lives longer than a session may
/// (record 0003, Decision 18), and another one isn't even sent.
const FOR_SECONDS: u64 = componentor_accounts::session::AT_MOST.as_secs();

/// Where a program that isn't a browser says who it's for.
pub const HEADER: &str = "visitor-token";

/// What the cookie of a visitor says.
#[derive(Clone, PartialEq, Eq)]
pub struct Known {
    slug: String,
    token: String,
}

/// Nothing that is written down says whose it is.
impl std::fmt::Debug for Known {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Known")
            .field("slug", &self.slug)
            .finish_non_exhaustive()
    }
}

fn is_secure() -> bool {
    config().session.secure == Some(true)
}

/// The prefix means that no neighbour under the same domain can put its own here.
fn name(slug: &str) -> String {
    let prefix = if is_secure() { "__Host-" } else { "" };
    format!("{prefix}visitor-{slug}")
}

fn is_token(token: &str) -> bool {
    token.len() == 64
        && token
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
}

impl Known {
    /// Who asks, when this plugin may know that and has seen them before.
    #[must_use]
    pub fn read(plugin: &Ready, headers: &HeaderMap) -> Option<Self> {
        let slug = &plugin.entry.slug;
        if !plugin.may(&Permission::RememberVisitors) {
            return None;
        }
        let name = name(slug);
        let cookies = headers.get_all("cookie").iter().filter_map(|one| one.to_str().ok());
        let mut all = cookies
            .flat_map(|one| one.split(';'))
            .filter_map(|one| one.trim().split_once('='));
        let (_, token) = all.find(|(one, _)| *one == name)?;
        is_token(token).then(|| Self {
            slug: slug.clone(),
            token: token.to_owned(),
        })
    }

    /// The program that a visitor uses, by the token that it got the last time. For the parts of the API that are for everybody.
    #[must_use]
    pub fn of_program(plugin: &Ready, headers: &HeaderMap) -> Option<Self> {
        let token = headers.get(HEADER)?.to_str().ok()?;
        plugin.may(&Permission::RememberVisitors).then_some(())?;
        is_token(token).then(|| Self {
            slug: plugin.entry.slug.clone(),
            token: token.to_owned(),
        })
    }

    /// What such a program sends the next time.
    #[must_use]
    pub fn token(&self) -> &str {
        &self.token
    }

    /// Somebody whom it hasn't seen.
    pub fn new(plugin: &Ready) -> laravel::Result<Self> {
        let mut token = [0; 32];
        SystemRandom.fill_bytes(&mut token)?;
        Ok(Self {
            slug: plugin.entry.slug.clone(),
            token: hex(&token),
        })
    }

    /// What the plugin calls them.
    #[must_use]
    pub fn key(&self) -> String {
        hex(&Sha256::digest(format!("a visitor of {}: {}", self.slug, self.token)))
    }

    /// `Set-Cookie`, for the next time.
    #[must_use]
    pub fn cookie(&self) -> String {
        let secure = if is_secure() { "; Secure" } else { "" };
        let (name, token) = (name(&self.slug), &self.token);
        format!("{name}={token}; Path=/; Max-Age={FOR_SECONDS}; HttpOnly; SameSite=Lax{secure}")
    }
}
