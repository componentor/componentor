//! GitHub for Laravel's social login, in place of Laravel's own driver. That one always asks to read the
//! whole profile (`read:user`), and its permissions can only be added to. We need less: without that
//! permission GitHub still gives the public profile, which has the ID and the name.
//! <https://docs.github.com/en/rest/users/users#get-the-authenticated-user>

use std::sync::LazyLock;

use laravel::auth::social::{Driver, Email, Error, Profile, Tokens};
use laravel::http::client::Client;
use serde::Deserialize;
use serde_json::Value;

/// Follows no redirects, like the client that Laravel uses for providers.
static CLIENT: LazyLock<Client> = LazyLock::new(Client::for_provider);

/// Where GitHub is. Only the tests have it anywhere else, and no setting changes it.
#[derive(Debug, Clone)]
pub struct GitHubDriver {
    pub authorize_url: String,
    pub token_url: String,
    pub api_url: String,
}

impl Default for GitHubDriver {
    fn default() -> Self {
        Self {
            authorize_url: "https://github.com/login/oauth/authorize".to_owned(),
            token_url: "https://github.com/login/oauth/access_token".to_owned(),
            api_url: "https://api.github.com".to_owned(),
        }
    }
}

impl GitHubDriver {
    async fn get(&self, tokens: &Tokens<'_>, path: &str) -> laravel::Result<Value> {
        let answer = CLIENT
            .get(format!("{}{path}", self.api_url))
            .token(tokens.access_token())
            .accept("application/vnd.github+json")
            // GitHub refuses requests without one.
            .user_agent("Componentor")
            .ensure_successful()
            .send()
            .await?;
        Ok(answer.json()?)
    }
}

/// One of the addresses in someone's GitHub account.
#[derive(Deserialize)]
struct Address {
    email: String,
    primary: bool,
    verified: bool,
}

impl Driver for GitHubDriver {
    fn authorize_url(&self) -> String {
        self.authorize_url.clone()
    }

    fn token_url(&self) -> String {
        self.token_url.clone()
    }

    fn scopes(&self) -> &[&str] {
        &["user:email"]
    }

    async fn user(&self, tokens: &Tokens<'_>) -> Result<Profile, Error> {
        // What went wrong isn't repeated: it can hold what GitHub sent.
        let profile = self
            .get(tokens, "/user")
            .await
            .map_err(|_| Error::Provider("couldn't fetch the GitHub profile".to_owned()))?;
        let id = profile["id"]
            .as_u64()
            .ok_or_else(|| Error::Provider("GitHub's profile has no ID".to_owned()))?;
        let text = |name: &str| profile[name].as_str().map(str::to_owned);

        // People can take this permission away while they sign in. Then there may be the address on their
        // public profile, which doesn't count as verified here.
        let addresses: Vec<Address> = match self.get(tokens, "/user/emails").await {
            Ok(addresses) => serde_json::from_value(addresses).unwrap_or_default(),
            Err(_) => Vec::new(),
        };
        let email = addresses
            .into_iter()
            .find(|address| address.primary)
            .map(|address| Email {
                address: address.email,
                verified: address.verified,
            })
            .or_else(|| {
                text("email").map(|address| Email {
                    address,
                    verified: false,
                })
            });

        Ok(Profile {
            id: id.to_string(),
            name: text("name"),
            nickname: text("login"),
            email,
            ..Profile::default()
        })
    }
}
