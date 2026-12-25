use std::time::{Duration, SystemTime};

use componentor_email::{Field, NetworkError, Outcome, Problem, Reason, StandIn, Wrong};
use serde_json::{Value, json};

use crate::stand_in::{Certificate, IMPATIENT, PATIENT, Reply, Web};
use crate::{message, open};

const HOST: &str = "api.sendgrid.com";
const KEY: &str = "SG.SECRET-KEY";
const OTHER_KEY: &str = "SG.OTHER-SECRET-KEY";
const SETTINGS: [(&str, &str); 2] = [("key", KEY), ("suppression_key", OTHER_KEY)];

async fn web(reply: Reply) -> Web {
    Web::start(Certificate::of(HOST), vec![reply]).await
}

async fn send(stand_in: StandIn) -> Outcome {
    let sender = open("sendgrid", &SETTINGS, false, Some(stand_in)).unwrap();
    let outcome = sender.send(&message()).await;
    let printed = format!("{outcome:?} {sender:?}");
    for secret in ["SECRET", "ann@", "Ærlig"] {
        assert!(!printed.contains(secret), "{printed}");
    }
    outcome
}

fn later(problem: Problem, code: Option<u16>, maybe_sent: bool) -> Outcome {
    Outcome::TryAgain {
        after: None,
        maybe_sent,
        reason: Reason { problem, code },
    }
}

#[tokio::test]
async fn an_email_is_accepted_and_tracks_nobody() {
    let web = web(Reply::with(202, "X-Message-Id: 14c5d75ce93.dfd.64b469\r\n", "")).await;
    let outcome = send(web.stand_in(PATIENT)).await;
    assert_eq!(
        outcome,
        Outcome::Accepted {
            id: Some("14c5d75ce93.dfd.64b469".into())
        }
    );

    let asked = web.asked();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].line, "POST /v3/mail/send HTTP/1.1");
    assert_eq!(asked[0].headers["host"], HOST);
    assert_eq!(asked[0].headers["authorization"], format!("Bearer {KEY}"));
    assert_eq!(asked[0].headers["content-type"], "application/json");
    let message = message();
    assert_eq!(
        serde_json::from_slice::<Value>(&asked[0].body).unwrap(),
        json!({
            "personalizations": [
                { "to": [{ "email": "ann@xn--bcher-kva.example", "name": "Ånn, \"the\" Ærlig 例え" }] },
            ],
            "from": { "email": "account@example.com", "name": "Componentor" },
            "reply_to": { "email": "help@example.com" },
            "subject": message.subject,
            "content": [
                { "type": "text/plain", "value": message.text },
                { "type": "text/html", "value": message.html },
            ],
            "custom_args": { "componentor_message": "0197-abc" },
            "tracking_settings": {
                "click_tracking": { "enable": false, "enable_text": false },
                "open_tracking": { "enable": false },
                "subscription_tracking": { "enable": false },
                "ganalytics": { "enable": false },
            },
        })
    );
}

#[tokio::test]
async fn an_answer_without_a_usable_id_is_still_a_yes() {
    let long = format!("X-Message-Id: {}\r\n", "a".repeat(201));
    for headers in ["", "X-Message-Id: a b\r\n", "X-Message-Id: \r\n", &long] {
        let web = web(Reply::with(202, headers, "")).await;
        assert_eq!(send(web.stand_in(PATIENT)).await, Outcome::Accepted { id: None });
    }
    // The body doesn't matter, so it can't take back the yes.
    let web = web(Reply::Endless("HTTP/1.1 202 Accepted\r\n\r\n".into())).await;
    assert_eq!(send(web.stand_in(PATIENT)).await, Outcome::Accepted { id: None });
}

#[tokio::test]
async fn every_other_answer_means_the_same_as_for_all_suppliers() {
    let body = format!(r#"{{"errors":[{{"message":"{KEY} SECRET-TEXT ann@","field":null}}]}}"#);
    for (status, problem, again, maybe_sent) in [
        (200, Problem::Unexpected, true, true),
        (400, Problem::Rejected, false, false),
        (401, Problem::Key, true, false),
        (403, Problem::NotAllowed, true, false),
        (404, Problem::Unexpected, true, false),
        (405, Problem::Unexpected, true, false),
        (406, Problem::Unexpected, true, false),
        (413, Problem::TooLarge, false, false),
        (429, Problem::Busy, true, false),
        (500, Problem::Supplier, true, true),
        (503, Problem::Supplier, true, true),
    ] {
        let web = web(Reply::with(status, "", &body)).await;
        let reason = Reason {
            problem,
            code: Some(status),
        };
        let expected = if again {
            later(problem, Some(status), maybe_sent)
        } else {
            Outcome::Refused { reason }
        };
        assert_eq!(send(web.stand_in(PATIENT)).await, expected, "{status}");
    }
    assert!(Problem::Key.needs_a_person() && Problem::NotAllowed.needs_a_person());
    assert!(!Problem::Busy.needs_a_person() && !Problem::Supplier.needs_a_person());
}

#[tokio::test]
async fn a_wrong_address_is_told_apart_from_a_wrong_email() {
    let to = r#"{"message":"x","field":"personalizations.0.to.0.email"}"#;
    let from = r#"{"message":"x","field":"from.email"}"#;
    for (errors, problem) in [
        (to.to_owned(), Problem::Address),
        (format!("{to},{from}"), Problem::Rejected),
        (from.to_owned(), Problem::Rejected),
        (String::new(), Problem::Rejected),
        ("nonsense".to_owned(), Problem::Rejected),
    ] {
        let web = web(Reply::with(400, "", &format!(r#"{{"errors":[{errors}]}}"#))).await;
        let reason = Reason {
            problem,
            code: Some(400),
        };
        assert_eq!(send(web.stand_in(PATIENT)).await, Outcome::Refused { reason });
    }
    let web = web(Reply::Endless("HTTP/1.1 400 Bad\r\n\r\n".into())).await;
    let reason = Reason {
        problem: Problem::Rejected,
        code: Some(400),
    };
    assert_eq!(send(web.stand_in(PATIENT)).await, Outcome::Refused { reason });
}

#[tokio::test]
async fn it_says_how_long_to_wait() {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    for (headers, from, to) in [
        ("Retry-After: 30\r\n".to_owned(), 30, 30),
        (format!("X-RateLimit-Reset: {}\r\n", now + 600), 500, 600),
        (format!("Retry-After: 5\r\nX-RateLimit-Reset: {}\r\n", now + 600), 5, 5),
    ] {
        let web = web(Reply::with(429, &headers, "")).await;
        let Outcome::TryAgain { after: Some(after), .. } = send(web.stand_in(PATIENT)).await else {
            panic!("{headers}")
        };
        assert!((from..=to).contains(&after.as_secs()), "{headers} {after:?}");
    }
    let past_and_nonsense = [
        format!("X-RateLimit-Reset: {}\r\n", now - 600),
        format!("X-RateLimit-Reset: {}\r\n", u64::MAX),
        "Retry-After: soon\r\n".into(),
        "Retry-After: 99999999\r\n".into(),
    ];
    for headers in past_and_nonsense {
        let web = web(Reply::with(429, &headers, "")).await;
        let expected = later(Problem::Busy, Some(429), false);
        assert_eq!(send(web.stand_in(PATIENT)).await, expected, "{headers}");
    }
}

#[tokio::test]
async fn trouble_on_the_way_is_never_a_no() {
    for (reply, limit, error) in [
        (Reply::Silent, IMPATIENT, NetworkError::TimedOut),
        (Reply::HangsUp, PATIENT, NetworkError::Interrupted),
        (Reply::Says("HTTP/1.1 2".into()), PATIENT, NetworkError::Interrupted),
        (
            Reply::Says("nonsense\r\n\r\n".into()),
            PATIENT,
            NetworkError::Interrupted,
        ),
        (
            Reply::Endless("HTTP/1.1 202 Accepted\r\nX-Long: ".into()),
            PATIENT,
            NetworkError::Interrupted,
        ),
    ] {
        let web = web(reply).await;
        assert_eq!(
            send(web.stand_in(limit)).await,
            later(Problem::Network(error), None, true),
            "{error:?}"
        );
    }

    let nobody = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = nobody.local_addr().unwrap();
    drop(nobody);
    let stand_in = StandIn {
        address,
        trust: None,
        limit: PATIENT,
    };
    let expected = later(Problem::Network(NetworkError::Unreachable), None, false);
    assert_eq!(send(stand_in).await, expected);
}

#[tokio::test]
async fn a_redirect_is_never_followed() {
    let other = web(Reply::status(202)).await;
    for status in [301, 302, 303, 307, 308] {
        let headers = format!("Location: https://{HOST}:{}/v3/mail/send\r\n", other.address.port());
        let web = web(Reply::with(status, &headers, "")).await;
        let expected = later(Problem::Network(NetworkError::Redirected), None, false);
        assert_eq!(send(web.stand_in(PATIENT)).await, expected);
        assert_eq!(web.asked().len(), 1);
    }
    assert!(other.asked().is_empty());
}

#[tokio::test]
async fn a_wrong_certificate_gets_neither_the_key_nor_the_email() {
    let expected = later(Problem::Network(NetworkError::NotSecure), None, false);
    let certificates = [
        Certificate::of("api.eu.sendgrid.com"),
        Certificate::of("example.com"),
        Certificate::expired(HOST),
    ];
    for certificate in certificates {
        let web = Web::start(certificate, vec![Reply::status(202)]).await;
        assert_eq!(send(web.stand_in(PATIENT)).await, expected);
        assert!(web.asked().is_empty());
    }
    // One from an authority that nobody knows, against those that this computer trusts.
    let web = web(Reply::status(202)).await;
    let stand_in = StandIn {
        trust: None,
        ..web.stand_in(PATIENT)
    };
    assert_eq!(send(stand_in).await, expected);
    assert!(web.asked().is_empty());
}

#[tokio::test]
async fn the_server_in_the_eu_is_a_setting_and_no_other_is() {
    let web = Web::start(Certificate::of("api.eu.sendgrid.com"), vec![Reply::status(202)]).await;
    let settings = [("key", KEY), ("host", "api.eu.sendgrid.com")];
    let sender = open("sendgrid", &settings, false, Some(web.stand_in(PATIENT))).unwrap();
    assert_eq!(sender.send(&message()).await, Outcome::Accepted { id: None });
    assert_eq!(web.asked()[0].headers["host"], "api.eu.sendgrid.com");

    for (settings, setting, wrong) in [
        (&[("key", KEY), ("host", "evil.example")][..], "host", Wrong::NotAChoice),
        (
            &[("key", KEY), ("host", "api.sendgrid.com@evil.example")],
            "host",
            Wrong::NotAChoice,
        ),
        (&[("key", " ")], "key", Wrong::Missing),
        (&[("key", "a\r\nX: b")], "key", Wrong::NotValid),
        (&[("key", "a b")], "key", Wrong::NotValid),
        (
            &[("key", KEY), ("suppression_key", "å")],
            "suppression_key",
            Wrong::NotValid,
        ),
        (&[("key", KEY), ("webhook_key", "AAAA")], "webhook_key", Wrong::NotValid),
        (&[("key", KEY), ("other", "1")], "other", Wrong::Unknown),
    ] {
        let error = open("sendgrid", settings, true, None).unwrap_err();
        assert_eq!((error.setting.as_str(), error.wrong), (setting, wrong));
        assert!(!format!("{error} {error:?}").contains("SECRET"));
    }
}

#[tokio::test]
async fn a_wrong_email_is_never_sent() {
    let web = web(Reply::status(202)).await;
    let sender = open("sendgrid", &SETTINGS, false, Some(web.stand_in(PATIENT))).unwrap();
    let mut wrong = message();
    wrong.to.email = "ann@example.org, eve@example.org".into();
    let reason = Problem::Message(Field::To).into();
    assert_eq!(sender.send(&wrong).await, Outcome::Refused { reason });
    assert!(web.asked().is_empty());
}

#[tokio::test]
async fn an_address_leaves_all_its_lists() {
    // It isn't on the second one.
    let replies = [204, 404, 204, 204].map(Reply::status).to_vec();
    let web = Web::start(Certificate::of(HOST), replies).await;
    let sender = open("sendgrid", &SETTINGS, false, Some(web.stand_in(PATIENT))).unwrap();
    assert!(sender.abilities().forgets);
    sender.forget("a/../b?c#d%2e@bücher.example").await.unwrap();
    let asked = web.asked();
    let lines: Vec<_> = asked.iter().map(|asked| asked.line.as_str()).collect();
    let address = "a%2F..%2Fb%3Fc%23d%252e@xn--bcher-kva.example";
    assert_eq!(
        lines,
        ["bounces", "blocks", "invalid_emails", "spam_reports"]
            .map(|list| format!("DELETE /v3/suppression/{list}/{address} HTTP/1.1"))
    );
    for asked in asked {
        assert_eq!(asked.headers["authorization"], format!("Bearer {OTHER_KEY}"));
    }
}

#[tokio::test]
async fn forgetting_is_tried_again_when_it_fails() {
    let replies = vec![Reply::status(204), Reply::with(429, "Retry-After: 7\r\n", "")];
    let web = Web::start(Certificate::of(HOST), replies).await;
    let sender = open("sendgrid", &SETTINGS, false, Some(web.stand_in(PATIENT))).unwrap();
    let later = sender.forget("ann@example.org").await.unwrap_err();
    assert_eq!(
        (later.after, later.reason.problem),
        (Some(Duration::from_secs(7)), Problem::Busy)
    );
    assert_eq!(web.asked().len(), 2);

    let without = open("sendgrid", &[("key", KEY)], false, Some(web.stand_in(PATIENT))).unwrap();
    assert!(!without.abilities().forgets);
    let later = without.forget("ann@example.org").await.unwrap_err();
    assert_eq!(later.reason, Problem::NotSet.into());
    assert!(sender.forget("nobody").await.is_err());
    assert_eq!(web.asked().len(), 2);
}
