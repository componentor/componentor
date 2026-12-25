use std::time::{Duration, SystemTime};

use aws_lc_rs::encoding::{AsDer, PublicKeyX509Der};
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use componentor_email::{Call, Failure, ReportError, Sender, Why};
use serde_json::json;

use crate::open;

const TIMESTAMP: &str = "X-Twilio-Email-Event-Webhook-Timestamp";
const SIGNATURE: &str = "X-Twilio-Email-Event-Webhook-Signature";
const NOW: u64 = 1_800_000_000;

/// The example in the tests of their own library, `sendgrid-python` (`test/unit/test_eventwebhook.py`).
mod theirs {
    pub const KEY: &str = "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAE83T4O/n84iotIvIW4mdBgQ/7dAfSmpqIM8kF9mN1flpVKS3GRqe62gw+2fNNRaINXvVpiglSI8eNEc6wEA3F+g==";
    pub const OTHER_KEY: &str = "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEqTxd43gyp8IOEto2LdIfjRQrIbsd4SXZkLW6jDutdhXSJCWHw8REntlo7aNDthvj+y7GjUuFDb/R1NGe1OPzpA==";
    pub const SIGNATURE: &str =
        "MEUCIGHQVtGj+Y3LkG9fLcxf3qfI10QysgDWmMOVmxG0u6ZUAiEAyBiXDWzM+uOe5W0JuG+luQAbPIqHh89M15TluLtEZtM=";
    pub const OTHER_SIGNATURE: &str =
        "MEUCIQCtIHJeH93Y+qpYeWrySphQgpNGNr/U+UyUlBkU6n7RAwIgJTz2C+8a8xonZGi6BpSzoQsbVRamr2nlxFDWYNH3j/0=";
    pub const TIMESTAMP: &str = "1600112502";
    pub const BODY: &str = concat!(
        r#"[{"email":"hello@world.com","event":"dropped","reason":"Bounced Address","#,
        r#""sg_event_id":"ZHJvcC0xMDk5NDkxOS1MUnpYbF9OSFN0T0doUTRrb2ZTbV9BLTA","#,
        r#""sg_message_id":"LRzXl_NHStOGhQ4kofSm_A.filterdrecv-p3mdw1-756b745b58-kmzbl-18-5F5FC76C-9.0","#,
        r#""smtp-id":"<LRzXl_NHStOGhQ4kofSm_A@ismtpd0039p1iad1.sendgrid.net>","timestamp":1600112492}]"#,
        "\r\n"
    );
}

fn at(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
}

fn sender(webhook_key: &str) -> Sender {
    open(
        "sendgrid",
        &[("key", "SG.a"), ("webhook_key", webhook_key)],
        false,
        None,
    )
    .unwrap()
}

fn read(sender: &Sender, timestamp: &str, signature: &str, body: &[u8], now: u64) -> Result<Vec<Failure>, ReportError> {
    let headers = [(TIMESTAMP, timestamp), (SIGNATURE, signature)];
    sender.read_report(
        &Call {
            headers: &headers,
            body,
        },
        at(now),
    )
}

struct Signer(EcdsaKeyPair);

impl Signer {
    fn new() -> (Self, Sender) {
        let pair = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_ASN1_SIGNING).unwrap();
        let der: PublicKeyX509Der<'_> = pair.public_key().as_der().unwrap();
        let sender = sender(&STANDARD.encode(&*der));
        (Self(pair), sender)
    }

    fn sign(&self, timestamp: &str, body: &[u8]) -> String {
        let signed = [timestamp.as_bytes(), body].concat();
        STANDARD.encode(self.0.sign(&SystemRandom::new(), &signed).unwrap())
    }
}

#[test]
fn their_own_example_is_believed_and_nothing_near_it() {
    use theirs::{BODY, KEY, OTHER_KEY, OTHER_SIGNATURE, SIGNATURE, TIMESTAMP};
    let now = 1_600_112_510;
    let ours = sender(KEY);
    assert!(ours.abilities().reports_failures);
    let failures = read(&ours, TIMESTAMP, SIGNATURE, BODY.as_bytes(), now).unwrap();
    assert_eq!(
        failures,
        [Failure {
            event_id: "ZHJvcC0xMDk5NDkxOS1MUnpYbF9OSFN0T0doUTRrb2ZTbV9BLTA".into(),
            message_id: None,
            address: "hello@world.com".into(),
            why: Why::Address,
            at: 1_600_112_492,
        }]
    );
    assert!(!format!("{failures:?}").contains("hello@"));

    let bad = Err(ReportError::NotSigned);
    let body = BODY.as_bytes();
    assert_eq!(read(&sender(OTHER_KEY), TIMESTAMP, SIGNATURE, body, now), bad);
    assert_eq!(read(&ours, TIMESTAMP, OTHER_SIGNATURE, body, now), bad);
    assert_eq!(read(&ours, "1600112503", SIGNATURE, body, now), bad);
    assert_eq!(read(&ours, "timestamp", SIGNATURE, body, now), bad);
    assert_eq!(read(&ours, TIMESTAMP, "", body, now), bad);
    assert_eq!(read(&ours, TIMESTAMP, "not base64!", body, now), bad);
    assert_eq!(read(&ours, TIMESTAMP, SIGNATURE, BODY.trim_end().as_bytes(), now), bad);
    assert_eq!(read(&ours, TIMESTAMP, SIGNATURE, b"", now), bad);

    let twice = [(TIMESTAMP, TIMESTAMP), (SIGNATURE, SIGNATURE), (SIGNATURE, SIGNATURE)];
    for headers in [&[][..], &twice[..1], &twice[1..2], &twice] {
        assert_eq!(ours.read_report(&Call { headers, body }, at(now)), bad);
    }
}

#[test]
fn an_old_call_is_refused_even_with_a_right_signature() {
    let (signer, sender) = Signer::new();
    for (timestamp, expected) in [
        (NOW.to_string(), Ok(vec![])),
        ((NOW - 90_000).to_string(), Ok(vec![])),
        ((NOW - 90_001).to_string(), Err(ReportError::WrongTime)),
        ((NOW + 301).to_string(), Err(ReportError::WrongTime)),
        (format!("+{NOW}"), Err(ReportError::WrongTime)),
        (String::new(), Err(ReportError::WrongTime)),
    ] {
        let signature = signer.sign(&timestamp, b"[]");
        assert_eq!(
            read(&sender, &timestamp, &signature, b"[]", NOW),
            expected,
            "{timestamp:?}"
        );
    }
}

#[test]
fn every_event_is_read_as_the_same_kind_of_failure() {
    let (signer, sender) = Signer::new();
    let event = |event: &str, extra: serde_json::Value| {
        let mut all = json!({
            "email": "ann@example.org", "timestamp": 1_799_999_990, "event": event, "sg_event_id": "e1",
            "componentor_message": "0197-abc",
        });
        all.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        all
    };
    for (event, why) in [
        (
            event("bounce", json!({ "type": "bounce", "reason": "500 unknown recipient" })),
            Some(Why::Address),
        ),
        (event("bounce", json!({ "type": "blocked" })), Some(Why::Blocked)),
        (
            event("dropped", json!({ "reason": "Bounced Address" })),
            Some(Why::Address),
        ),
        (event("dropped", json!({ "reason": "Invalid" })), Some(Why::Address)),
        (
            event("dropped", json!({ "reason": "Spam Reporting Address" })),
            Some(Why::Complaint),
        ),
        (
            event("dropped", json!({ "reason": "Unsubscribed Address" })),
            Some(Why::NotSent),
        ),
        (event("dropped", json!({})), Some(Why::NotSent)),
        (event("spamreport", json!({})), Some(Why::Complaint)),
        (event("spam report", json!({})), Some(Why::Complaint)),
        (event("deferred", json!({ "response": "400 try again later" })), None),
        (event("processed", json!({})), None),
        (event("delivered", json!({})), None),
        (event("something new", json!({})), None),
        (json!({ "event": "bounce", "email": "ann@example.org" }), None),
        (json!({ "event": 1 }), None),
        (json!("text"), None),
    ] {
        let body = json!([event]).to_string();
        let timestamp = NOW.to_string();
        let signature = signer.sign(&timestamp, body.as_bytes());
        let failures = read(&sender, &timestamp, &signature, body.as_bytes(), NOW).unwrap();
        assert_eq!(failures.first().map(|failure| failure.why), why, "{body}");
        if let Some(failure) = failures.first() {
            assert_eq!(failure.message_id.as_deref(), Some("0197-abc"));
            assert_eq!(
                (failure.address.as_str(), failure.at),
                ("ann@example.org", 1_799_999_990)
            );
        }
    }
}

#[test]
fn a_signed_call_in_another_form_is_an_error() {
    let (signer, sender) = Signer::new();
    let timestamp = NOW.to_string();
    for body in ["", "{}", "[", "nonsense"] {
        let signature = signer.sign(&timestamp, body.as_bytes());
        let read = read(&sender, &timestamp, &signature, body.as_bytes(), NOW);
        assert_eq!(read, Err(ReportError::NotUnderstood));
    }
}

#[test]
fn nothing_is_believed_without_a_key() {
    let without = open("sendgrid", &[("key", "SG.a")], false, None).unwrap();
    assert!(!without.abilities().reports_failures);
    let read = read(
        &without,
        theirs::TIMESTAMP,
        theirs::SIGNATURE,
        theirs::BODY.as_bytes(),
        1_600_112_510,
    );
    assert_eq!(read, Err(ReportError::NotSet));
    let log = open("log", &[], false, None).unwrap();
    let call = Call {
        headers: &[],
        body: b"[]",
    };
    assert_eq!(log.read_report(&call, at(NOW)), Err(ReportError::NotSupported));
}
