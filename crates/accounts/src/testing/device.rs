//! A device with passkeys, made of nothing but the standard's layout and a signature. It isn't the
//! library that checks it, so a mistake there can't hide here. Its fields can be set to what an honest
//! device never does.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::str::uuid7;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug)]
struct Key {
    id: Vec<u8>,
    secret: SigningKey,
    person: String,
}

#[derive(Clone, Debug)]
pub struct Device {
    /// The page that asks, as the browser reports it.
    pub origin: String,
    /// The site that the browser says the passkey is for.
    pub site: String,
    /// Whether it checked the person's face, fingerprint or PIN.
    pub checks_the_person: bool,
    /// How often its passkeys were used. Most devices don't count, and say 0.
    pub counter: u32,
    /// Whether it says whose passkey it is.
    pub says_whose: bool,
    /// Whether the page is inside a page of another site.
    pub framed: bool,
    keys: Vec<Key>,
}

fn encode(bytes: impl AsRef<[u8]>) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// The bytes in front of a CBOR byte string.
fn byte_string(bytes: &[u8]) -> Vec<u8> {
    let length = u16::try_from(bytes.len()).unwrap();
    let mut all = vec![0x59];
    all.extend(length.to_be_bytes());
    all.extend(bytes);
    all
}

impl Default for Device {
    fn default() -> Self {
        Self::new()
    }
}

impl Device {
    pub fn new() -> Self {
        let url = url::Url::parse(&laravel::config::config().app.url).unwrap();
        Self {
            origin: url.origin().ascii_serialization(),
            site: url.host_str().unwrap().to_owned(),
            checks_the_person: true,
            counter: 0,
            says_whose: true,
            framed: false,
            keys: Vec::new(),
        }
    }

    /// The same passkeys, on a device that counted this far.
    pub fn counting(&self, counter: u32) -> Self {
        Self {
            counter,
            ..self.clone()
        }
    }

    pub fn passkeys(&self) -> usize {
        self.keys.len()
    }

    fn client_data(&self, kind: &str, options: &Value) -> Vec<u8> {
        json!({
            "type": kind,
            "challenge": options["publicKey"]["challenge"],
            "origin": self.origin,
            "crossOrigin": self.framed,
        })
        .to_string()
        .into_bytes()
    }

    fn data(&self, more: u8) -> Vec<u8> {
        let mut data = Sha256::digest(&self.site).to_vec();
        data.push(1 | more | if self.checks_the_person { 4 } else { 0 });
        data.extend(self.counter.to_be_bytes());
        data
    }

    /// Make a passkey, as `navigator.credentials.create` does.
    pub fn make(&mut self, options: &Value) -> Value {
        let random = Sha256::digest(uuid7().as_bytes());
        let key = Key {
            id: Sha256::digest(random).to_vec(),
            secret: SigningKey::from_slice(&random).unwrap(),
            person: options["publicKey"]["user"]["id"].as_str().unwrap().to_owned(),
        };
        let point = key.secret.verifying_key().to_sec1_point(false);
        let point = point.as_bytes();

        let mut data = self.data(0x40);
        data.extend([0; 16]);
        data.extend(u16::try_from(key.id.len()).unwrap().to_be_bytes());
        data.extend(&key.id);
        // The public key: an elliptic curve key (1: 2) for ES256 (3: -7) on P-256 (-1: 1), x and y.
        data.extend([0xa5, 0x01, 0x02, 0x03, 0x26, 0x20, 0x01, 0x21, 0x58, 0x20]);
        data.extend(&point[1..33]);
        data.extend([0x22, 0x58, 0x20]);
        data.extend(&point[33..]);

        let mut object = vec![0xa3, 0x63];
        object.extend(b"fmt");
        object.push(0x64);
        object.extend(b"none");
        object.push(0x67);
        object.extend(b"attStmt");
        object.extend([0xa0, 0x68]);
        object.extend(b"authData");
        object.extend(byte_string(&data));

        let reply = json!({
            "id": encode(&key.id),
            "rawId": encode(&key.id),
            "type": "public-key",
            "response": {
                "clientDataJSON": encode(self.client_data("webauthn.create", options)),
                "attestationObject": encode(object),
            },
        });
        self.keys.push(key);
        reply
    }

    /// Answer with the newest passkey, as `navigator.credentials.get` does, whoever was asked for.
    pub fn answer(&self, options: &Value) -> Value {
        let key = self.keys.last().expect("the device has a passkey");
        let (data, client) = (self.data(0), self.client_data("webauthn.get", options));
        let signed: Vec<u8> = [data.as_slice(), Sha256::digest(&client).as_slice()].concat();
        let signature: Signature = key.secret.sign(&signed);
        json!({
            "id": encode(&key.id),
            "rawId": encode(&key.id),
            "type": "public-key",
            "response": {
                "clientDataJSON": encode(client),
                "authenticatorData": encode(data),
                "signature": encode(signature.to_der().as_bytes()),
                "userHandle": self.says_whose.then_some(&key.person),
            },
        })
    }
}

/// What an authenticator app shows, some half-minutes from now (RFC 6238).
pub fn code(secret: &str, half_minutes: i64) -> String {
    code_at(laravel::now().timestamp().as_second(), secret, half_minutes)
}

pub fn code_at(now: i64, secret: &str, half_minutes: i64) -> String {
    let now = u64::try_from(now + 30 * half_minutes).unwrap();
    let secret = totp_rs::Secret::try_from_base32(secret).unwrap();
    let app = totp_rs::Builder::new()
        .with_algorithm(totp_rs::Algorithm::SHA1)
        .with_digits(6)
        .with_step_duration(30)
        .with_secret(secret)
        .build()
        .unwrap();
    app.generate(now).to_string()
}
