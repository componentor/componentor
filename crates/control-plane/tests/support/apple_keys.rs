//! Keys for a pretend Apple: ours, whose signature stands for a client secret, and Apple's own. They are made when a test
//! begins, and are nobody's real ones.

use std::collections::HashMap;
use std::sync::LazyLock;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::rsa::{KeyPair as RsaKeyPair, KeySize};
use aws_lc_rs::signature::{
    ECDSA_P256_SHA256_FIXED, ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _, RSA_PKCS1_SHA256,
    UnparsedPublicKey,
};
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use laravel::time::Timestamp;
use serde_json::{Value, json};

pub const TEAM_ID: &str = "STANDINTEA";
pub const CLIENT_ID: &str = "example.stand-in.web";
pub const KEY_ID: &str = "STANDINKEY";

/// The days from which the terms and the policy have the words that Apple needs.
pub const DAYS: [(&str, &str); 3] = [
    ("COUNTING_WORDS_FROM", "2026-12-24"),
    ("UPDATE_WORDS_FROM", "2026-12-25"),
    ("APPLE_WORDS_FROM", "2026-12-26"),
];

pub struct Apple {
    rsa: RsaKeyPair,
    ec: EcdsaKeyPair,
}

impl Apple {
    pub fn new() -> Self {
        Self {
            rsa: RsaKeyPair::generate(KeySize::Rsa2048).unwrap(),
            ec: new_ec_key(),
        }
    }

    /// A signed text, whose key has the name of its kind.
    pub fn signed(&self, alg: &str, claims: &Value) -> String {
        self.signed_as(alg, &json!({ "alg": alg, "kid": alg }), claims)
    }

    pub fn signed_as(&self, alg: &str, header: &Value, claims: &Value) -> String {
        let part = |value: &Value| URL_SAFE_NO_PAD.encode(value.to_string());
        let text = format!("{}.{}", part(header), part(claims));
        let signature = if alg == "ES256" {
            let signature = self.ec.sign(&SystemRandom::new(), text.as_bytes()).unwrap();
            signature.as_ref().to_vec()
        } else {
            let mut signature = vec![0; self.rsa.public_modulus_len()];
            self.rsa
                .sign(&RSA_PKCS1_SHA256, &SystemRandom::new(), text.as_bytes(), &mut signature)
                .unwrap();
            signature
        };
        format!("{text}.{}", URL_SAFE_NO_PAD.encode(signature))
    }

    /// As its address for public keys gives them.
    pub fn public(&self) -> Value {
        // The number, after some bytes that say how long it is, and then 65537.
        let rsa = self.rsa.public_key().as_ref();
        let point = self.ec.public_key().as_ref();
        let number = |bytes: &[u8]| URL_SAFE_NO_PAD.encode(bytes);
        json!({ "keys": [
            {
                "kty": "RSA", "kid": "RS256", "use": "sig", "alg": "RS256",
                "n": number(&rsa[9..265]),
                "e": number(&rsa[267..]),
            },
            { "kty": "something new", "kid": 7 },
            {
                "kty": "EC", "crv": "P-256", "kid": "ES256", "use": "sig", "alg": "ES256",
                "x": number(&point[1..33]), "y": number(&point[33..]),
            },
        ] })
    }
}

fn new_ec_key() -> EcdsaKeyPair {
    EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).unwrap()
}

static APPLE: LazyLock<Apple> = LazyLock::new(Apple::new);
static OURS: LazyLock<EcdsaKeyPair> = LazyLock::new(new_ec_key);

pub fn signed(alg: &str, claims: &Value) -> String {
    APPLE.signed(alg, claims)
}

pub fn public() -> Value {
    APPLE.public()
}

pub fn apple() -> &'static Apple {
    &APPLE
}

/// The settings that turn Apple on, once the days have come.
pub fn keys_only() -> Vec<(&'static str, String)> {
    let der = OURS.to_pkcs8v1().unwrap();
    let pem = format!(
        "-----BEGIN PRIVATE KEY-----\\n{}\\n-----END PRIVATE KEY-----",
        STANDARD.encode(der.as_ref())
    );
    vec![
        ("APPLE_TEAM_ID", TEAM_ID.to_owned()),
        ("APPLE_CLIENT_ID", CLIENT_ID.to_owned()),
        ("APPLE_KEY_ID", KEY_ID.to_owned()),
        ("APPLE_PRIVATE_KEY", pem),
    ]
}

pub fn settings() -> Vec<(&'static str, String)> {
    let days = DAYS.map(|(name, day)| (name, day.to_owned()));
    keys_only().into_iter().chain(days).collect()
}

/// Whether a form proves that it's from us, as Apple checks it.
pub fn is_ours(form: &HashMap<String, String>) -> bool {
    form.get("client_id").is_some_and(|id| id == CLIENT_ID)
        && form.get("client_secret").and_then(|secret| check(secret)).is_some()
}

fn check(secret: &str) -> Option<()> {
    let (text, signature) = secret.rsplit_once('.')?;
    let signature = URL_SAFE_NO_PAD.decode(signature).ok()?;
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, OURS.public_key().as_ref())
        .verify(text.as_bytes(), &signature)
        .ok()?;
    let (header, claims) = text.split_once('.')?;
    let open = |part: &str| serde_json::from_slice::<Value>(&URL_SAFE_NO_PAD.decode(part).ok()?).ok();
    let (header, claims) = (open(header)?, open(claims)?);
    let now = laravel::context::Context::current().map_or_else(Timestamp::now, |_| laravel::now().timestamp());
    let (from, until) = (claims["iat"].as_i64()?, claims["exp"].as_i64()?);
    let holds = header == json!({ "alg": "ES256", "kid": KEY_ID })
        && claims["iss"] == TEAM_ID
        && claims["sub"] == CLIENT_ID
        && claims["aud"] == "https://appleid.apple.com"
        && until - from == 300
        && (from - 5..until).contains(&now.as_second());
    holds.then_some(())
}
