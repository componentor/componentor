//! The built-in providers. Laravel's social login does the exchange, with `state` and PKCE. It must
//! have the same provider under the same key. For GitHub that is our own `GitHubDriver`. Apple isn't here but in
//! `apple/`, because Laravel doesn't know it.

use laravel::auth::social::{self, PendingRedirect, User};
use laravel::config::social::Credentials;
use laravel::http::Redirect;
use serde_json::Value;

use super::provider::{Answer, Identity, Proved, Provider, Refused, Secrets};

/// Always ask which account to use. Otherwise a provider that remembers the browser sends it straight
/// back, and "sign in again" would prove nothing.
const ASK: (&str, &str) = ("prompt", "select_account");

#[derive(Debug)]
pub struct Google {
    client_id: String,
}

impl Google {
    pub fn new(client: &Credentials) -> Self {
        Self {
            client_id: client.client_id.clone(),
        }
    }
}

impl Provider for Google {
    fn key(&self) -> &'static str {
        "google"
    }

    fn name(&self) -> &'static str {
        "Google"
    }

    fn start<'a>(&'a self, secrets: &'a Secrets) -> Answer<'a, laravel::Result<Redirect>> {
        Box::pin(async move { to(self).with([ASK, ("nonce", &secrets.nonce)]).redirect() })
    }

    /// The token comes straight from Google over TLS, never through the browser, so its signature isn't
    /// checked (Decision 16).
    fn finish<'a>(&'a self, secrets: &'a Secrets) -> Answer<'a, Result<Proved, Refused>> {
        Box::pin(async move {
            let user = to(self).user().await?;
            check(
                &user.raw,
                &self.client_id,
                &secrets.nonce,
                laravel::now().timestamp().as_second(),
            )?;
            Ok(identity(self, user)?.into())
        })
    }
}

/// GitHub has no ID token, so nothing can carry the nonce. `state` and PKCE tie the reply to the
/// browser (Decision 16).
#[derive(Debug)]
pub struct GitHub;

impl Provider for GitHub {
    fn key(&self) -> &'static str {
        "github"
    }

    fn name(&self) -> &'static str {
        "GitHub"
    }

    fn start<'a>(&'a self, _secrets: &'a Secrets) -> Answer<'a, laravel::Result<Redirect>> {
        Box::pin(async move { to(self).with([ASK]).redirect() })
    }

    fn finish<'a>(&'a self, _secrets: &'a Secrets) -> Answer<'a, Result<Proved, Refused>> {
        Box::pin(async move { Ok(identity(self, to(self).user().await?)?.into()) })
    }
}

fn to(provider: &impl Provider) -> PendingRedirect {
    social::provider(provider.key())
}

/// Keeps who it is. The provider's tokens and the rest of the profile end here (Decision 12).
fn identity(provider: &impl Provider, user: User) -> Result<Identity, Refused> {
    Identity::new(provider.key(), &user.id, [user.name, user.nickname], user.email)
}

/// Whether an ID token was made by Google, for us, for this attempt, and hasn't expired. Laravel checks
/// the first two as well, but accepts a token that is also meant for someone else.
fn check(claims: &Value, client_id: &str, nonce: &str, now: i64) -> Result<(), Refused> {
    let only_for_us = match &claims["aud"] {
        Value::Array(all) => all.iter().all(|one| one == client_id) && !all.is_empty(),
        one => one == client_id,
    };
    let requested_by_us = claims.get("azp").is_none_or(|azp| azp == client_id);
    let from_google = ["https://accounts.google.com", "accounts.google.com"]
        .iter()
        .any(|issuer| claims["iss"] == *issuer);

    for (holds, what) in [
        (from_google, "another issuer"),
        (only_for_us && requested_by_us, "another recipient"),
        (claims["exp"].as_i64().is_some_and(|end| end > now), "expired"),
        (claims["nonce"] == nonce, "another nonce"),
    ] {
        if !holds {
            return Err(Refused::Failed(format!("its ID token can't be used: {what}")));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn an_id_token_must_be_from_google_for_us_for_this_attempt_and_in_time() {
        let good = json!({ "iss": "https://accounts.google.com", "aud": "us", "azp": "us", "exp": 101, "nonce": "n" });
        let with = |name: &str, value: Value| {
            let mut claims = good.clone();
            claims[name] = value;
            check(&claims, "us", "n", 100).is_ok()
        };
        assert!(check(&good, "us", "n", 100).is_ok());
        assert!(with("iss", json!("accounts.google.com")));
        assert!(with("aud", json!(["us"])));

        for (name, value) in [
            ("iss", json!("https://accounts.google.com.example.com")),
            ("iss", Value::Null),
            ("aud", json!("them")),
            ("aud", json!(["us", "them"])),
            ("aud", json!([])),
            ("aud", Value::Null),
            ("azp", json!("them")),
            ("exp", json!(100)),
            ("exp", json!("101")),
            ("exp", Value::Null),
            ("nonce", json!("m")),
            ("nonce", json!("")),
            ("nonce", Value::Null),
        ] {
            assert!(!with(name, value.clone()), "{name}: {value}");
        }
        for name in ["iss", "aud", "exp", "nonce"] {
            let mut claims = good.clone();
            claims.as_object_mut().unwrap().remove(name);
            assert!(check(&claims, "us", "n", 100).is_err(), "without {name}");
        }
    }
}
