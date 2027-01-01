//! The addresses that AI tools use, and whether a request came to them the right way.
//!
//! They all follow from `APP_URL`, never from the request, so nobody can make this site give out tokens in
//! another one's name.

use laravel::config::config;
use laravel::http::Request;
use laravel::http::client::reqwest::Url;

use super::redirects::is_this_computer;

/// Where the MCP server is.
pub const MCP: &str = "/mcp";
/// Where the API is.
pub const API: &str = "/api/v1";
pub const AUTHORIZE: &str = "/oauth/authorize";
pub const TOKEN: &str = "/oauth/token";
pub const REGISTER: &str = "/oauth/register";
pub const REVOKE: &str = "/oauth/revoke";
/// What there is to know about the MCP server and the API: how to sign in to them.
pub const RESOURCE_METADATA: &str = "/.well-known/oauth-protected-resource";
/// The one permission there is. What a tool may do is chosen by a person, on the page where they connect it.
pub const SCOPE: &str = "site";
/// What there is to know about signing in.
pub const SERVER_METADATA: &str = "/.well-known/oauth-authorization-server";

/// What a token opens. It's for one of these and never for the other (RFC 8707): whoever let an AI tool work with their texts has
/// let nobody into the API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Door {
    Mcp,
    Api,
}

impl Door {
    /// Where it is.
    #[must_use]
    pub const fn path(self) -> &'static str {
        match self {
            Self::Mcp => MCP,
            Self::Api => API,
        }
    }
}

/// A site that AI tools can connect to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    url: Url,
}

impl Site {
    /// This site. `None` when tools can't connect to it, because its address has no HTTPS, or isn't the start
    /// of a site. On the same computer, HTTPS adds nothing.
    #[must_use]
    pub fn current() -> Option<Self> {
        Self::at(&config().app.url)
    }

    fn at(address: &str) -> Option<Self> {
        let url = Url::parse(address).ok()?;
        let plain = url.path() == "/" && url.query().is_none() && url.fragment().is_none() && url.username().is_empty();
        let safe = match url.scheme() {
            "https" => url.host_str().is_some(),
            "http" => is_this_computer(&url),
            _ => false,
        };
        (plain && safe).then_some(Self { url })
    }

    /// The site itself, which is also the name of its sign-in (the issuer), without a `/` at the end.
    #[must_use]
    pub fn name(&self) -> &str {
        self.url.as_str().trim_end_matches('/')
    }

    /// The full address of one of the paths above.
    #[must_use]
    pub fn address(&self, path: &str) -> String {
        format!("{}{path}", self.name())
    }

    /// The address to paste into an AI tool.
    #[must_use]
    pub fn mcp(&self) -> String {
        self.address(MCP)
    }

    /// What makes a refused program send its person here to sign in (RFC 6750 and RFC 9728).
    #[must_use]
    pub fn challenge(&self, door: Door, had_a_token: bool) -> String {
        let metadata = self.address(&format!("{RESOURCE_METADATA}{}", door.path()));
        let mut challenge = format!("Bearer resource_metadata=\"{metadata}\", scope=\"{SCOPE}\"");
        if had_a_token {
            challenge
                .push_str(", error=\"invalid_token\", error_description=\"the token has expired or was taken back\"");
        }
        challenge
    }

    /// Whether only programs on this computer reach the site.
    #[must_use]
    pub fn is_on_this_computer(&self) -> bool {
        is_this_computer(&self.url)
    }

    /// What this names, as a tool says it when it asks for tokens (RFC 8707).
    #[must_use]
    pub fn door(&self, resource: &str) -> Option<Door> {
        // Reading it as an address makes the scheme and host lowercase, as the MCP specification asks for.
        let url = Url::parse(resource).ok()?;
        let named = url.as_str().trim_end_matches('/');
        [Door::Mcp, Door::Api]
            .into_iter()
            .find(|door| named == self.address(door.path()))
    }

    /// Whether a request was made to this site's own address, and not from a page of another site.
    ///
    /// A page on the internet can give its own name the address of this computer, and then call a server here
    /// (DNS rebinding). The browser still says which name it called, and which page did.
    #[must_use]
    pub fn is_asked_by(&self, request: &Request) -> bool {
        let host = Url::parse(&request.origin()).is_ok_and(|asked| {
            // Behind a proxy, the server may not know that the visitor used HTTPS.
            asked.host_str() == self.url.host_str() && asked.port() == self.url.port()
        });
        let mut origins = request.headers().get_all("origin").iter();
        host && origins.all(|origin| origin.as_bytes() == self.name().as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::{Door, Site};

    #[test]
    fn a_site_needs_https_or_this_computer() {
        for good in [
            "https://example.com",
            "https://example.com/",
            "http://localhost:8000",
            "http://127.0.0.1:8000",
        ] {
            assert!(Site::at(good).is_some(), "{good}");
        }
        for bad in [
            "http://example.com",
            "https://example.com/blog",
            "https://ann@example.com",
            "http://localhost.example.com",
            "ftp://example.com",
            "example.com",
            "",
        ] {
            assert!(Site::at(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn a_token_is_for_one_thing_on_this_site_only() {
        let site = Site::at("https://example.com").unwrap();
        for ours in [
            "https://example.com/mcp",
            "HTTPS://Example.COM/mcp",
            "https://example.com/mcp/",
        ] {
            assert_eq!(site.door(ours), Some(Door::Mcp), "{ours}");
        }
        assert_eq!(site.door("https://example.com/api/v1/"), Some(Door::Api));
        for other in [
            "",
            "https://example.com",
            "https://example.com/api",
            "https://example.com/api/v1/content",
            "https://example.com/mcp?x=1",
            "https://example.com/mcp#x",
            "https://example.com/MCP",
            "https://example.com:444/mcp",
            "https://example.com.evil.example/mcp",
            "https://example.com@evil.example/mcp",
            "http://example.com/mcp",
        ] {
            assert_eq!(site.door(other), None, "{other}");
        }
    }
}
