//! Us at Apple: the signature that stands for a client secret, and the two addresses that want it.

use std::fmt;
use std::sync::LazyLock;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair};
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use laravel::config::Config;
use laravel::http::client::{Client as Http, Response};
use laravel::resolve;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Addresses, ISSUER};
use crate::config::apple::{Apple as Settings, PrivateKey};
use crate::sign_in::provider::{Permission, Refused};

/// Follows no redirects, like the client that Laravel uses for providers.
pub(super) static HTTP: LazyLock<Http> = LazyLock::new(Http::for_provider);

/// How long one of our signatures counts. Apple would take six months. Each is made for one use.
const SECRET_FOR: i64 = 5 * 60;

/// What the settings say.
#[derive(Debug)]
pub enum Setup {
    /// Nothing is set.
    Off,
    /// The names of those that are missing.
    Missing(Vec<&'static str>),
    BadKey,
    Ready(Client),
}

#[must_use]
pub fn setup(config: &Config) -> Setup {
    let settings = config.section::<Settings>();
    let given = |value: &Option<String>| value.as_deref().map(str::trim).unwrap_or_default().to_owned();
    let key = given(&settings.private_key.as_ref().map(|PrivateKey(text)| text.clone()));
    let all = [
        ("APPLE_TEAM_ID", given(&settings.team_id)),
        ("APPLE_CLIENT_ID", given(&settings.client_id)),
        ("APPLE_KEY_ID", given(&settings.key_id)),
        ("APPLE_PRIVATE_KEY", key),
    ];
    let missing: Vec<_> = all
        .iter()
        .filter(|(_, value)| value.is_empty())
        .map(|(name, _)| *name)
        .collect();
    if missing.len() == all.len() {
        return Setup::Off;
    }
    if !missing.is_empty() {
        return Setup::Missing(missing);
    }
    let [(_, team_id), (_, id), (_, key_id), (_, key)] = all;
    match read_key(&key) {
        Some(key) => Setup::Ready(Client {
            team_id,
            id,
            key_id,
            key,
        }),
        None => Setup::BadKey,
    }
}

/// The key in a `.p8` file, or in the base64 of one. Settings often can't hold line breaks, so `\n` stands for one too.
fn read_key(text: &str) -> Option<EcdsaKeyPair> {
    let text = text.replace("\\n", "\n");
    let der = if text.contains("-----") {
        unwrap(&text)?
    } else {
        let decoded = STANDARD.decode(without_spaces(&text)).ok()?;
        match std::str::from_utf8(&decoded) {
            Ok(file) => unwrap(file)?,
            Err(_) => decoded,
        }
    };
    EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &der).ok()
}

fn unwrap(pem: &str) -> Option<Vec<u8>> {
    let (_, rest) = pem.split_once("-----BEGIN PRIVATE KEY-----")?;
    let (body, _) = rest.split_once("-----END PRIVATE KEY-----")?;
    STANDARD.decode(without_spaces(body)).ok()
}

fn without_spaces(text: &str) -> String {
    text.split_whitespace().collect()
}

pub struct Client {
    team_id: String,
    id: String,
    key_id: String,
    key: EcdsaKeyPair,
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Client").field("id", &self.id).finish_non_exhaustive()
    }
}

/// What Apple gives for a code.
pub(super) struct Granted {
    /// Those of the ID token.
    pub claims: Value,
    pub permission: Permission,
}

impl Client {
    /// The identifier of our Services ID.
    pub(super) fn id(&self) -> &str {
        &self.id
    }

    /// A new one for each use (Decision 39).
    fn secret(&self) -> Result<String, Refused> {
        let now = laravel::now().timestamp().as_second();
        let part = |value: Value| URL_SAFE_NO_PAD.encode(value.to_string());
        let header = part(json!({ "alg": "ES256", "kid": self.key_id }));
        let claims = part(json!({
            "iss": self.team_id,
            "iat": now,
            "exp": now + SECRET_FOR,
            "aud": ISSUER,
            "sub": self.id,
        }));
        let text = format!("{header}.{claims}");
        let signature = self
            .key
            .sign(&SystemRandom::new(), text.as_bytes())
            .map_err(|_| Refused::Failed("our own signature couldn't be made".to_owned()))?;
        Ok(format!("{text}.{}", URL_SAFE_NO_PAD.encode(signature)))
    }

    /// Exchange the code from the browser for who it is.
    pub(super) async fn exchange(&self, code: &str, return_address: &str) -> Result<Granted, Refused> {
        #[derive(Deserialize)]
        struct Tokens {
            id_token: String,
            refresh_token: Option<String>,
            access_token: Option<String>,
        }
        let address = addresses().await?.token.clone();
        let answer = self
            .post(
                address,
                &[
                    ("code", code),
                    ("grant_type", "authorization_code"),
                    ("redirect_uri", return_address),
                ],
            )
            .await?;
        if !answer.successful() {
            return Err(refusal("the code", &answer));
        }
        let unreadable = || Refused::Failed("its answer to the code can't be read".to_owned());
        let tokens: Tokens = answer.json().map_err(|_| unreadable())?;
        let claims = claims_of(&tokens.id_token).ok_or_else(unreadable)?;
        // Either is enough to give the permission back. The first ends all of it for sure.
        let (kind, token) = match (tokens.refresh_token, tokens.access_token) {
            (Some(token), _) => ("refresh_token", token),
            (None, Some(token)) => ("access_token", token),
            (None, None) => return Err(unreadable()),
        };
        Ok(Granted {
            claims,
            permission: Permission { kind, token },
        })
    }

    /// Cancel a permission (Decision 40).
    pub(super) async fn revoke(&self, permission: Permission) -> Result<(), Refused> {
        let address = addresses().await?.revoke.clone();
        let form = [("token", &*permission.token), ("token_type_hint", permission.kind)];
        let answer = self.post(address, &form).await?;
        if answer.successful() {
            Ok(())
        } else {
            Err(refusal("to cancel a permission", &answer))
        }
    }

    async fn post(&self, address: String, form: &[(&str, &str)]) -> Result<Response, Refused> {
        let secret = self.secret()?;
        let mut all = vec![("client_id", &*self.id), ("client_secret", &*secret)];
        all.extend(form);
        HTTP.post(address)
            .accept_json()
            .form(all)
            .send()
            .await
            // What went wrong isn't repeated: it could hold what was sent.
            .map_err(|_| Refused::Failed("it couldn't be reached".to_owned()))
    }
}

async fn addresses() -> Result<laravel::container::Inject<Addresses>, Refused> {
    resolve::<Addresses>()
        .await
        .map_err(|_| Refused::Failed("it isn't set up".to_owned()))
}

/// The errors that Apple's documentation lists. Anything else it says stays out of the log.
const ERRORS: [&str; 6] = [
    "invalid_request",
    "invalid_client",
    "invalid_grant",
    "unauthorized_client",
    "unsupported_grant_type",
    "invalid_scope",
];

fn refusal(what: &str, answer: &Response) -> Refused {
    let body: Value = answer.json().unwrap_or_default();
    let known = ERRORS.into_iter().find(|error| body["error"] == *error);
    let why = known.map(|error| format!(" and {error}")).unwrap_or_default();
    Refused::Failed(format!("it refused {what} with HTTP {}{why}", answer.status().as_u16()))
}

/// What is in a token, whoever made it.
pub(super) fn claims_of(token: &str) -> Option<Value> {
    let mut parts = token.split('.');
    let (Some(_), Some(claims), Some(_), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else {
        return None;
    };
    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(claims).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use aws_lc_rs::signature::KeyPair as _;

    use super::*;

    fn new_key() -> (String, Vec<u8>) {
        let key = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).unwrap();
        let der = key.to_pkcs8v1().unwrap();
        let body = STANDARD.encode(der.as_ref());
        let lines: Vec<_> = body
            .as_bytes()
            .chunks(64)
            .map(|line| std::str::from_utf8(line).unwrap())
            .collect();
        let pem = format!(
            "-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----",
            lines.join("\n")
        );
        (pem, key.public_key().as_ref().to_vec())
    }

    #[test]
    fn a_key_can_be_written_in_every_way_that_a_setting_can_hold() {
        let (pem, public) = new_key();
        for text in [
            pem.clone(),
            format!("\n{}\r\n", pem.replace('\n', "\r\n")),
            pem.replace('\n', "\\n"),
            pem.replace('\n', " "),
            STANDARD.encode(&pem),
            STANDARD.encode(format!("{pem}\n")),
            pem.lines().filter(|line| !line.starts_with('-')).collect(),
        ] {
            let key = read_key(&text).expect("it can be read");
            assert_eq!(key.public_key().as_ref(), public);
        }
        let public_key = pem.replace("PRIVATE", "PUBLIC");
        for bad in [
            "",
            "a",
            "-----BEGIN PRIVATE KEY-----",
            &pem[..100],
            &public_key,
            &STANDARD.encode("no key"),
        ] {
            assert!(read_key(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn a_token_has_three_parts() {
        let claims = URL_SAFE_NO_PAD.encode(r#"{"a":1}"#);
        assert_eq!(claims_of(&format!("x.{claims}.y")).unwrap()["a"], 1);
        for bad in [
            "",
            "a",
            "a.b",
            &format!("a.{claims}"),
            &format!("a.{claims}.b.c"),
            "a.!.b",
            "a.YQ.b",
        ] {
            assert!(claims_of(bad).is_none(), "{bad:?}");
        }
    }
}
