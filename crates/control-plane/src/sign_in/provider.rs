use std::fmt::{self, Debug};
use std::pin::Pin;
use std::sync::Arc;

use laravel::auth::social::{self, Email};
use laravel::config::Config;
use laravel::http::Redirect;
use serde::{Deserialize, Serialize};

use super::apple;
use super::providers::{GitHub, Google};

pub type Answer<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// One way to prove who you are, with an account somewhere else.
///
/// A provider that can put the `nonce` in its signed reply must do so, and refuse a reply with another one.
///
/// The person comes back with a `GET` to `/auth/{key}/callback`. A provider that answers in another
/// way, as Apple does with a `POST`, keeps the answer there and then sends the browser to
/// `/auth/{key}/return`. It says so with [`posts_back`](Provider::posts_back).
pub trait Provider: Debug + Send + Sync + 'static {
    /// Names it in addresses, settings and the database: at most 32 lower-case letters. It must never
    /// change.
    fn key(&self) -> &'static str;

    /// What people call it.
    fn name(&self) -> &'static str;

    /// Whether its answer comes with a `POST` from its own site, where the browser leaves our session out.
    fn posts_back(&self) -> bool {
        false
    }

    /// Its page for taking away a permission, if it expects us to give the permission back when somebody leaves
    /// (Decision 40). They must come to it once more for that, because we keep none of its tokens.
    fn wants_permission_back(&self) -> Option<&'static str> {
        None
    }

    /// Send the browser to the provider.
    fn start<'a>(&'a self, secrets: &'a Secrets) -> Answer<'a, laravel::Result<Redirect>>;

    /// The browser is back. Check everything the provider says before believing any of it.
    fn finish<'a>(&'a self, secrets: &'a Secrets) -> Answer<'a, Result<Proved, Refused>>;

    /// Cancel what somebody allowed us, right after they came back for it.
    fn give_back<'a>(&'a self, _permission: Permission) -> Answer<'a, Result<(), Refused>> {
        Box::pin(async { Ok(()) })
    }
}

/// Two random values that belong to one attempt in one browser. Laravel's social login has a `state` of its own.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Secrets {
    pub nonce: String,
    pub state: String,
}

/// Who came back from a provider.
#[derive(Debug)]
pub struct Proved {
    pub identity: Identity,
    /// From a provider that wants it back one day.
    pub permission: Option<Permission>,
}

impl From<Identity> for Proved {
    fn from(identity: Identity) -> Self {
        Self {
            identity,
            permission: None,
        }
    }
}

/// A token that can do nothing here but cancel itself. It's never saved, and never shows in a log.
pub struct Permission {
    pub(super) kind: &'static str,
    pub(super) token: String,
}

impl Debug for Permission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Permission(…)")
    }
}

/// Who a provider says someone is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    pub provider: String,
    /// The provider's own permanent ID for the person. Nothing else decides who it is.
    pub user_id: String,
    pub name: String,
    /// In lower case.
    pub email: Option<String>,
    pub email_verified: bool,
}

impl Identity {
    /// Takes what a provider said, whatever it was. A name or an address that can't be used counts as
    /// missing, but without a usable ID there's nobody.
    pub fn new(
        provider: &str,
        user_id: &str,
        names: impl IntoIterator<Item = Option<String>>,
        email: Option<Email>,
    ) -> Result<Self, Refused> {
        // MySQL ignores spaces at the end when it compares, so an ID with a space could be someone else's.
        if user_id.is_empty() || user_id.len() > 255 || !user_id.bytes().all(|byte| byte.is_ascii_graphic()) {
            return Err(Refused::Failed("its ID for the person can't be used".to_owned()));
        }
        let email = email.filter(|email| is_address(&email.address));
        let email_verified = email.as_ref().is_some_and(|email| email.verified);
        let email = email.map(|email| email.address.to_lowercase());
        let before_the_at = email
            .as_deref()
            .and_then(|email| email.split('@').next())
            .map(str::to_owned);
        let name = names
            .into_iter()
            .chain([before_the_at])
            .flatten()
            .map(|name| readable(&name))
            .find(|name| !name.is_empty())
            .unwrap_or_else(|| "You".to_owned());

        Ok(Self {
            provider: provider.to_owned(),
            user_id: user_id.to_owned(),
            name,
            email,
            email_verified,
        })
    }

    /// The only address that counts (Decision 17).
    #[must_use]
    pub fn verified_email(&self) -> Option<&str> {
        self.email.as_deref().filter(|_| self.email_verified)
    }
}

fn is_address(email: &str) -> bool {
    email.len() <= 254
        && email.split_once('@').is_some_and(|(name, domain)| {
            !name.is_empty() && !domain.is_empty() && !domain.contains('@')
        })
        && !email.chars().any(|c| c.is_whitespace() || c.is_control())
        // Some letters grow when they become lower case.
        && email.to_lowercase().chars().count() <= 254
}

/// How long a person's name can be, in characters.
pub(crate) const LONGEST_NAME: usize = 200;

/// A name on one line, without characters that can't be seen, such as those that turn text around, and
/// not longer than it can be.
pub(crate) fn readable(name: &str) -> String {
    let shortened: String = one_line(name).chars().take(LONGEST_NAME).collect();
    shortened.trim_end().to_owned()
}

/// [`readable`], however long it is.
pub(crate) fn one_line(name: &str) -> String {
    let visible: String = name
        .chars()
        .filter(|c| !c.is_control() || c.is_whitespace())
        .filter(|c| !is_invisible(*c))
        .collect();
    let words: Vec<_> = visible.split_whitespace().collect();
    words.join(" ")
}

/// [`one_line`] for each line, for a longer text. At most one line in a row is empty.
pub(crate) fn many_lines(text: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(one_line).collect();
    lines.dedup_by(|line, before| line.is_empty() && before.is_empty());
    lines.join("\n").trim().to_owned()
}

/// Such as the characters that turn text around.
const fn is_invisible(c: char) -> bool {
    matches!(c, '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
}

/// Why nobody was signed in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// They said no at the provider.
    Cancelled,
    /// The reply doesn't belong to an attempt in this browser: too old, used before, or forged.
    Expired,
    /// The provider couldn't be reached, or its reply can't be trusted. The text goes to our log, so it
    /// must not hold anything that the provider or the browser sent.
    Failed(String),
}

impl From<social::Error> for Refused {
    fn from(error: social::Error) -> Self {
        match error {
            social::Error::Denied => Self::Cancelled,
            social::Error::InvalidState => Self::Expired,
            // Laravel ends its own words with one of these, and then quotes what the provider sent.
            // That can be a whole reply, with tokens in it.
            social::Error::Provider(text) => {
                Self::Failed(text.split([':', '`']).next().unwrap_or_default().trim().to_owned())
            }
            social::Error::NotConfigured(_) | social::Error::UnknownProvider(_) => {
                Self::Failed("it isn't set up".to_owned())
            }
        }
    }
}

/// The providers that are on, in the order people see them.
#[derive(Debug, Clone, Default)]
pub struct Providers(Vec<Arc<dyn Provider>>);

impl Providers {
    /// The built-in ones that have everything they need in the settings. The others don't exist for visitors.
    #[must_use]
    pub fn configured(config: &Config) -> Self {
        let mut on = Self::default();
        if let Some(client) = config.social.client("google") {
            on = on.with(Google::new(client));
        }
        if config.social.client("github").is_some() {
            on = on.with(GitHub);
        }
        if let Some(apple) = apple::configured(config) {
            on = on.with(apple);
        }
        on
    }

    #[must_use]
    pub fn with(mut self, provider: impl Provider) -> Self {
        self.0.push(Arc::new(provider));
        self
    }

    #[must_use]
    pub fn get(&self, key: &str) -> Option<&dyn Provider> {
        self.iter().find(|provider| provider.key() == key)
    }

    pub fn iter(&self) -> impl Iterator<Item = &dyn Provider> {
        self.0.iter().map(|provider| &**provider)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[must_use]
    pub fn keys(&self) -> Vec<&'static str> {
        self.iter().map(Provider::key).collect()
    }

    /// Whether a provider is on.
    #[must_use]
    pub fn has(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// What people call a provider, also one that has been turned off since.
    #[must_use]
    pub fn name(&self, key: &str) -> String {
        self.get(key)
            .map_or_else(|| key.to_owned(), |provider| provider.name().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn email(address: &str, verified: bool) -> Option<Email> {
        Some(Email {
            address: address.to_owned(),
            verified,
        })
    }

    fn identity(names: &[&str], email: Option<Email>) -> Identity {
        let names: Vec<_> = names.iter().map(|name| Some((*name).to_owned())).collect();
        Identity::new("google", "1", names, email).unwrap()
    }

    #[test]
    fn an_id_that_could_be_mixed_up_is_refused() {
        for bad in ["", " ", "1 ", " 1", "1\n", "1\0", "é", &"1".repeat(256)] {
            assert!(Identity::new("google", bad, [], None).is_err(), "{bad:?}");
        }
        for good in ["1", "110169484474386276334", "000123.abc-DEF_x", &"1".repeat(255)] {
            assert_eq!(Identity::new("google", good, [], None).unwrap().user_id, good);
        }
    }

    #[test]
    fn an_address_counts_only_when_it_is_usable_and_verified() {
        assert_eq!(
            identity(&[], email("Ann@Example.COM", true)).verified_email(),
            Some("ann@example.com")
        );
        let unverified = identity(&[], email("ann@example.com", false));
        assert_eq!((unverified.verified_email(), unverified.email.is_some()), (None, true));
        let long = format!("{}@example.com", "a".repeat(250));
        for bad in [
            "",
            "ann",
            "@",
            "ann@",
            "@example.com",
            "a@b@c",
            "ann@example.com ",
            "a b@c",
            "a\n@b",
            &long,
        ] {
            let nobody = identity(&[], email(bad, true));
            assert_eq!((nobody.email, nobody.email_verified), (None, false), "{bad:?}");
        }
    }

    #[test]
    fn the_name_is_the_first_that_can_be_shown() {
        assert_eq!(identity(&["  Ann \t of\nArc "], None).name, "Ann of Arc");
        assert_eq!(identity(&["\u{202e}\u{200b}", "ann"], None).name, "ann");
        assert_eq!(identity(&[" "], email("bo@example.com", false)).name, "bo");
        assert_eq!(identity(&[], None).name, "You");
        assert_eq!(identity(&[&"å".repeat(300)], None).name.chars().count(), 200);
    }

    #[test]
    fn what_a_provider_sent_never_reaches_the_log() {
        for (text, logged) in [
            (
                "GitHub refused the token exchange with HTTP 500: {\"access_token\":\"gho_1\"}",
                "GitHub refused the token exchange with HTTP 500",
            ),
            (
                "Google refused the token exchange with HTTP 400 and `gho_1`: gho_1",
                "Google refused the token exchange with HTTP 400 and",
            ),
            ("Google returned `gho_1` to the callback", "Google returned"),
            (
                "Google's ID token has an unexpected `aud`: gho_1",
                "Google's ID token has an unexpected",
            ),
        ] {
            let refused = Refused::from(social::Error::Provider(text.to_owned()));
            assert_eq!(refused, Refused::Failed(logged.to_owned()));
        }
        assert_eq!(Refused::from(social::Error::Denied), Refused::Cancelled);
        assert_eq!(Refused::from(social::Error::InvalidState), Refused::Expired);
    }
}
