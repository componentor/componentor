//! Sign in with Apple (record 0003, Decisions 39 and 40). Laravel doesn't know Apple.
//!
//! Apple sends the browser back with a form of its own, and then the browser leaves our session cookie out. So
//! nobody is signed in there: `waiting.rs` keeps what Apple sent, and the browser goes on to a normal page of ours,
//! where the cookie is. That one uses the answer once, and finishes like for every other provider.
//!
//! - this file is the provider: where people are sent, and who they turn out to be;
//! - `client.rs` is us at Apple: our signature, and the two addresses that need it;
//! - `waiting.rs` keeps what Apple sent until the browser is back;
//! - `keys.rs` checks Apple's signature;
//! - `notices.rs` is what Apple tells us by itself.
//!
//! What Apple's documentation said on 28 December 2026 is in the record.

mod client;
mod keys;
mod notices;
mod waiting;

use std::sync::Arc;

use laravel::auth::social::Email;
use laravel::config::{Config, config};
use laravel::http::Redirect;
use laravel::resolve;
use serde_json::Value;

pub use client::{Client, Setup, setup};
pub use keys::Keys;
pub use notices::{Heard, clean_up as clean_up_notices, delete as delete_notices, hear};
pub use waiting::{LONGEST_REPLY, clean_up as clean_up_waiting, keep};

use super::provider::{Answer, Identity, Permission, Proved, Provider, Refused, Secrets};
use crate::legal;
use waiting::Reply;

pub const KEY: &str = "apple";

/// Who Apple says it is, in everything it signs.
const ISSUER: &str = "https://appleid.apple.com";

/// Where people take away a permission themselves.
pub const THEIR_PAGE: &str = "https://account.apple.com";

/// Where Apple is. Only the tests have it anywhere else, and no setting changes it.
#[derive(Debug, Clone)]
pub struct Addresses {
    pub authorize: String,
    pub token: String,
    pub revoke: String,
    pub keys: String,
}

impl Default for Addresses {
    fn default() -> Self {
        Self::at(&format!("{ISSUER}/auth"))
    }
}

impl Addresses {
    /// All of them under one address.
    #[must_use]
    pub fn at(base: &str) -> Self {
        Self {
            authorize: format!("{base}/authorize"),
            token: format!("{base}/token"),
            revoke: format!("{base}/revoke"),
            keys: format!("{base}/keys"),
        }
    }
}

/// Us at Apple, if people can sign in with it: everything is set, and the terms and the privacy policy name Apple.
#[must_use]
pub fn configured(config: &Config) -> Option<Apple> {
    let Setup::Ready(client) = setup(config) else {
        return None;
    };
    legal::is_apples_day(config).then(|| Apple {
        client: Arc::new(client),
    })
}

/// Whether all four settings are there, and the key can be read.
#[must_use]
pub fn is_set(config: &Config) -> bool {
    matches!(setup(config), Setup::Ready(_))
}

/// Why Apple is off although somebody has begun to set it up. It names settings, and never what is in them.
#[must_use]
pub fn trouble(config: &Config) -> Option<String> {
    let mut wrong = match setup(config) {
        Setup::Off => return None,
        Setup::Missing(names) => names.iter().map(|name| format!("{name} is missing")).collect(),
        Setup::BadKey => vec!["APPLE_PRIVATE_KEY can't be read as the key in Apple's .p8 file".to_owned()],
        Setup::Ready(_) => Vec::new(),
    };
    if !legal::is_apples_day(config) {
        wrong.push("APPLE_WORDS_FROM has no day that has come, after the one in UPDATE_WORDS_FROM".to_owned());
    }
    (!wrong.is_empty()).then(|| format!("nobody can sign in with Apple: {}", wrong.join(", ")))
}

#[derive(Debug)]
pub struct Apple {
    client: Arc<Client>,
}

impl Provider for Apple {
    fn key(&self) -> &'static str {
        KEY
    }

    fn name(&self) -> &'static str {
        "Apple"
    }

    fn posts_back(&self) -> bool {
        true
    }

    fn wants_permission_back(&self) -> Option<&'static str> {
        Some(THEIR_PAGE)
    }

    fn start<'a>(&'a self, secrets: &'a Secrets) -> Answer<'a, laravel::Result<Redirect>> {
        Box::pin(async move {
            waiting::expect(&secrets.state).await?;
            let mut address = url::Url::parse(&resolve::<Addresses>().await?.authorize)?;
            address
                .query_pairs_mut()
                .append_pair("client_id", self.client.id())
                .append_pair("redirect_uri", &return_address())
                .append_pair("response_type", "code")
                .append_pair("response_mode", "form_post")
                .append_pair("scope", "name email")
                .append_pair("state", &secrets.state)
                .append_pair("nonce", &secrets.nonce);
            // Apple wants `%20` for a space. A real plus sign is `%2B` in there.
            Ok(Redirect::to(address.as_str().replace('+', "%20")))
        })
    }

    fn finish<'a>(&'a self, secrets: &'a Secrets) -> Answer<'a, Result<Proved, Refused>> {
        Box::pin(async move {
            let reply = waiting::take(&secrets.state)
                .await
                .map_err(|error| Refused::Failed(format!("what it sent couldn't be read: {error}")))?;
            let Reply { code, user, error } = reply.ok_or(Refused::Expired)?;
            let code = match (error, code) {
                (Some(error), _) if error == "user_cancelled_authorize" => return Err(Refused::Cancelled),
                (None, Some(code)) => code,
                _ => return Err(Refused::Failed("it sent an error instead of a code".to_owned())),
            };
            let granted = self.client.exchange(&code, &return_address()).await?;
            let now = laravel::now().timestamp().as_second();
            check(&granted.claims, self.client.id(), &secrets.nonce, now)?;
            Ok(Proved {
                identity: identity(&granted.claims, user.as_deref())?,
                permission: Some(granted.permission),
            })
        })
    }

    fn give_back<'a>(&'a self, permission: Permission) -> Answer<'a, Result<(), Refused>> {
        Box::pin(self.client.revoke(permission))
    }
}

/// Exactly what is entered at Apple.
fn return_address() -> String {
    format!("{}/auth/{KEY}/callback", config().app.url.trim_end_matches('/'))
}

/// Whether an ID token was made by Apple, for us, for this attempt, and hasn't expired. It comes straight from Apple over
/// TLS, so its signature isn't checked (Decision 16).
fn check(claims: &Value, client_id: &str, nonce: &str, now: i64) -> Result<(), Refused> {
    for (holds, what) in [
        (claims["iss"] == ISSUER, "another issuer"),
        (is_for(claims, client_id), "another recipient"),
        (claims["exp"].as_i64().is_some_and(|end| end > now), "expired"),
        (claims["nonce"] == nonce, "another nonce"),
    ] {
        if !holds {
            return Err(Refused::Failed(format!("its ID token can't be used: {what}")));
        }
    }
    Ok(())
}

/// Whether something that Apple signed is for us, and for nobody else.
fn is_for(claims: &Value, client_id: &str) -> bool {
    match &claims["aud"] {
        Value::Array(all) => all.iter().all(|one| one == client_id) && !all.is_empty(),
        one => one == client_id,
    }
}

/// Apple's documentation has these as true or false in one place and as text in another.
fn is_true(value: &Value) -> bool {
    *value == true || *value == "true"
}

/// Everything but the name comes from Apple itself. The name came through the browser, the first time only, so it's worth
/// what somebody types (Decision 39). An address in the same place isn't looked at.
fn identity(claims: &Value, user: Option<&str>) -> Result<Identity, Refused> {
    let user: Value = user
        .and_then(|json| serde_json::from_str(json).ok())
        .unwrap_or_default();
    let part = |name: &str| user["name"][name].as_str().unwrap_or_default();
    let name = format!("{} {}", part("firstName"), part("lastName"));
    let email = claims["email"].as_str().map(|address| Email {
        address: address.to_owned(),
        verified: is_true(&claims["email_verified"]),
    });
    // The first part of a hidden address is nothing that anyone is called.
    let instead = is_true(&claims["is_private_email"]).then(|| "You".to_owned());
    let id = claims["sub"].as_str().unwrap_or_default();
    Identity::new(KEY, id, [Some(name), instead], email)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn an_id_token_must_be_from_apple_for_us_for_this_attempt_and_in_time() {
        let good = json!({ "iss": ISSUER, "aud": "us", "exp": 101, "nonce": "n" });
        assert!(check(&good, "us", "n", 100).is_ok());
        for (name, value) in [
            ("iss", json!("https://appleid.apple.com.example.com")),
            ("iss", json!("https://accounts.google.com")),
            ("iss", Value::Null),
            ("aud", json!("them")),
            ("aud", json!(["us", "them"])),
            ("aud", json!([])),
            ("aud", Value::Null),
            ("exp", json!(100)),
            ("exp", json!("101")),
            ("exp", Value::Null),
            ("nonce", json!("m")),
            ("nonce", json!("")),
            ("nonce", Value::Null),
        ] {
            let mut claims = good.clone();
            claims[name] = value.clone();
            assert!(check(&claims, "us", "n", 100).is_err(), "{name}: {value}");
        }
    }

    #[test]
    fn a_name_is_what_somebody_typed_and_an_address_only_what_apple_signed() {
        let claims =
            |verified: Value| json!({ "sub": "001.a", "email": "Ann@Example.com", "email_verified": verified });
        let user = r#"{"name":{"firstName":" Ann","lastName":"\u202eExample"},"email":"boss@example.com"}"#;
        let ann = identity(&claims(json!("true")), Some(user)).unwrap();
        assert_eq!(
            (ann.name.as_str(), ann.verified_email()),
            ("Ann Example", Some("ann@example.com"))
        );
        assert_eq!(ann.user_id, "001.a");
        assert!(identity(&claims(json!(true)), None).unwrap().email_verified);
        for no in [json!("false"), json!(false), json!(1), json!("yes"), Value::Null] {
            assert!(!identity(&claims(no.clone()), None).unwrap().email_verified, "{no}");
        }
        for odd in ["", "[]", "{", r#"{"name":"Ann"}"#, r#"{"name":{"firstName":1}}"#] {
            assert_eq!(identity(&claims(json!(true)), Some(odd)).unwrap().name, "ann", "{odd}");
        }
        assert!(identity(&json!({ "email": "ann@example.com" }), None).is_err());
    }

    #[test]
    fn a_hidden_address_is_nobodys_name() {
        for hidden in [json!(true), json!("true")] {
            let claims = json!({ "sub": "1", "email": "dpdcnf87nu@privaterelay.appleid.com", "email_verified": "true", "is_private_email": hidden });
            let someone = identity(&claims, None).unwrap();
            assert_eq!(someone.name, "You");
            assert_eq!(someone.verified_email(), Some("dpdcnf87nu@privaterelay.appleid.com"));
            let typed = r#"{"name":{"firstName":"Ann"}}"#;
            assert_eq!(identity(&claims, Some(typed)).unwrap().name, "Ann");
        }
        // An account at a company or a school can have no address at all.
        assert_eq!(identity(&json!({ "sub": "1", "email": "" }), None).unwrap().email, None);
    }
}
