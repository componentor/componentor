use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use componentor_email::{Address, NetworkError, Outcome, Problem, Reason, StandIn, Wrong};

use crate::stand_in::{Certificate, IMPATIENT, Mail, Manners, PATIENT};
use crate::{message, open};

const HOST: &str = "mail.example.com";
const PASSWORD: &str = "SECRET-PASSWORD-ø";
const STARTTLS: [(&str, &str); 5] = [
    ("host", HOST),
    ("port", "587"),
    ("security", "starttls"),
    ("username", "ann"),
    ("password", PASSWORD),
];
const PLAIN: &str = "SIZE 1000000\nAUTH LOGIN PLAIN";

/// One that does everything right.
fn good() -> Manners {
    Manners {
        offers: "STARTTLS",
        offers_secured: PLAIN,
        ..Manners::default()
    }
}

fn instead(word: &'static str, text: &str) -> Manners {
    Manners {
        instead: vec![(word, text.into())],
        ..good()
    }
}

async fn send(settings: &[(&str, &str)], stand_in: StandIn) -> Outcome {
    let sender = open("smtp", settings, false, Some(stand_in)).unwrap();
    let outcome = sender.send(&message()).await;
    let printed = format!("{outcome:?} {sender:?}");
    assert!(!printed.contains("SECRET") && !printed.contains("Ærlig"), "{printed}");
    outcome
}

fn yes() -> Outcome {
    Outcome::Accepted {
        id: Some("0197-abc".into()),
    }
}

fn later(problem: Problem, code: Option<u16>, maybe_sent: bool) -> Outcome {
    Outcome::TryAgain {
        after: None,
        maybe_sent,
        reason: Reason { problem, code },
    }
}

fn no(problem: Problem, code: u16) -> Outcome {
    let reason = Reason {
        problem,
        code: Some(code),
    };
    Outcome::Refused { reason }
}

#[tokio::test]
async fn an_email_goes_over_starttls() {
    let mail = Mail::start(Certificate::of(HOST), good()).await;
    assert_eq!(send(&STARTTLS, mail.stand_in(PATIENT)).await, yes());
    let mut heard = mail.heard();
    heard.retain(|line| line != "QUIT");
    let login = STANDARD.encode(format!("\0ann\0{PASSWORD}"));
    assert_eq!(
        heard[..7],
        [
            "EHLO example.com",
            "STARTTLS",
            "EHLO example.com",
            &format!("AUTH PLAIN {login}"),
            "MAIL FROM:<account@example.com>",
            "RCPT TO:<ann@xn--bcher-kva.example>",
            "DATA",
        ]
    );
    assert_eq!(heard.len(), 8);

    let email = &heard[7];
    assert!(email.is_ascii());
    assert!(
        email
            .replace("\r\n", "")
            .bytes()
            .all(|byte| byte != b'\r' && byte != b'\n')
    );
    assert!(email.lines().all(|line| line.len() <= 998));
    let (head, _) = email.split_once("\r\n\r\n").unwrap();
    assert!(head.contains("Message-ID: <0197-abc@example.com>"), "{head}");
    assert!(head.contains("<ann@xn--bcher-kva.example>"), "{head}");
    assert!(head.contains("<help@example.com>") && head.contains("Date: "), "{head}");
    assert!(email.contains("text/plain") && email.contains("text/html"), "{email}");
}

#[tokio::test]
async fn it_can_be_tls_from_the_start_and_without_a_login() {
    let manners = Manners {
        secure: true,
        ..Manners::default()
    };
    let mail = Mail::start(Certificate::of(HOST), manners).await;
    let settings = [("host", HOST), ("port", "465"), ("security", "tls")];
    assert_eq!(send(&settings, mail.stand_in(PATIENT)).await, yes());
    assert!(mail.heard()[1].starts_with("MAIL FROM"));
}

#[tokio::test]
async fn older_servers_ask_for_the_name_and_the_password() {
    let manners = Manners {
        offers_secured: "auth login",
        ..good()
    };
    let mail = Mail::start(Certificate::of(HOST), manners).await;
    assert_eq!(send(&STARTTLS, mail.stand_in(PATIENT)).await, yes());
    let login = ["AUTH LOGIN".into(), STANDARD.encode("ann"), STANDARD.encode(PASSWORD)];
    assert_eq!(mail.heard()[3..6], login);

    let manners = Manners {
        offers_secured: "AUTH XOAUTH2",
        ..good()
    };
    let mail = Mail::start(Certificate::of(HOST), manners).await;
    assert_eq!(
        send(&STARTTLS, mail.stand_in(PATIENT)).await,
        later(Problem::Key, None, false)
    );
}

#[tokio::test]
async fn nothing_is_said_in_plain_text() {
    let expected = later(Problem::Network(NetworkError::NotSecure), None, false);
    let more = "220 go on\r\n250-hi\r\n250 AUTH PLAIN\r\n";
    for manners in [
        // It doesn't offer TLS, or someone in between took that away.
        Manners {
            offers: "AUTH PLAIN",
            ..Manners::default()
        },
        // Someone in between adds an answer that would be read as if it came over TLS.
        instead("STARTTLS", more),
    ] {
        let mail = Mail::start(Certificate::of(HOST), manners).await;
        assert_eq!(send(&STARTTLS, mail.stand_in(PATIENT)).await, expected);
        assert!(
            mail.heard()
                .iter()
                .all(|line| line.starts_with("EHLO") || line == "STARTTLS")
        );
    }
    let mail = Mail::start(Certificate::of(HOST), instead("STARTTLS", "454 not now\r\n")).await;
    let outcome = send(&STARTTLS, mail.stand_in(PATIENT)).await;
    assert_eq!(outcome, later(Problem::Supplier, Some(454), false));
}

#[tokio::test]
async fn a_wrong_certificate_gets_neither_the_password_nor_the_email() {
    let expected = later(Problem::Network(NetworkError::NotSecure), None, false);
    for (port, security, secure) in [("587", "starttls", false), ("465", "tls", true)] {
        let settings = [
            ("host", HOST),
            ("port", port),
            ("security", security),
            ("username", "ann"),
            ("password", PASSWORD),
        ];
        let manners = Manners { secure, ..good() };
        for certificate in [Certificate::of("example.com"), Certificate::expired(HOST)] {
            let mail = Mail::start(certificate, manners.clone()).await;
            assert_eq!(send(&settings, mail.stand_in(PATIENT)).await, expected);
            assert!(mail.heard().len() <= 2);
        }
        let mail = Mail::start(Certificate::of(HOST), manners).await;
        let stand_in = StandIn {
            trust: None,
            ..mail.stand_in(PATIENT)
        };
        assert_eq!(send(&settings, stand_in).await, expected);
        assert!(mail.heard().len() <= 2);
    }
}

#[tokio::test]
async fn every_answer_means_the_same_as_for_all_suppliers() {
    for (word, text, expected) in [
        ("hello", "554 no\r\n", later(Problem::Supplier, Some(554), false)),
        ("hello", "421 busy\r\n", later(Problem::Busy, Some(421), false)),
        ("EHLO", "502 what\r\n", later(Problem::Supplier, Some(502), false)),
        ("AUTH", "535 5.7.8 wrong\r\n", later(Problem::Key, Some(535), false)),
        ("AUTH", "454 later\r\n", later(Problem::Supplier, Some(454), false)),
        ("MAIL", "530 sign in\r\n", later(Problem::Key, Some(530), false)),
        (
            "MAIL",
            "553 not yours\r\n",
            later(Problem::NotAllowed, Some(553), false),
        ),
        ("MAIL", "451 later\r\n", later(Problem::Busy, Some(451), false)),
        ("RCPT", "251 forwarded\r\n", yes()),
        ("RCPT", "550 5.1.1 nobody\r\n", no(Problem::Address, 550)),
        (
            "RCPT",
            "550-5.7.1 no\r\n550 relaying\r\n",
            later(Problem::NotAllowed, Some(550), false),
        ),
        ("RCPT", "450 later\r\n", later(Problem::Busy, Some(450), false)),
        ("DATA", "554 no\r\n", no(Problem::Rejected, 554)),
        ("DATA", "250 what\r\n", later(Problem::Unexpected, Some(250), false)),
        (".", "250\r\n", yes()),
        (".", "552 large\r\n", no(Problem::TooLarge, 552)),
        (".", "554 spam\r\n", no(Problem::Rejected, 554)),
        (".", "452 full\r\n", later(Problem::Busy, Some(452), false)),
        (".", "nonsense\r\n", later(Problem::Unexpected, None, true)),
        ("MAIL", "25\r\n", later(Problem::Unexpected, None, false)),
        ("MAIL", "250_x\r\n", later(Problem::Unexpected, None, false)),
        ("MAIL", "999 x\r\n", later(Problem::Unexpected, None, false)),
        ("MAIL", "ååå\r\n", later(Problem::Unexpected, None, false)),
    ] {
        let mail = Mail::start(Certificate::of(HOST), instead(word, text)).await;
        assert_eq!(send(&STARTTLS, mail.stand_in(PATIENT)).await, expected, "{word} {text}");
    }
}

#[tokio::test]
async fn trouble_on_the_way_says_whether_it_may_have_been_sent() {
    let lost = |error, maybe_sent| later(Problem::Network(error), None, maybe_sent);
    // All at once, because some of them wait.
    let mut tries = tokio::task::JoinSet::new();
    for (word, text, limit, expected) in [
        ("hello", "", PATIENT, lost(NetworkError::Interrupted, false)),
        ("RCPT", "", PATIENT, lost(NetworkError::Interrupted, false)),
        (".", "", PATIENT, lost(NetworkError::Interrupted, true)),
        ("hello", "...", IMPATIENT, lost(NetworkError::TimedOut, false)),
        ("RCPT", "...", IMPATIENT, lost(NetworkError::TimedOut, false)),
        (".", "...", IMPATIENT, lost(NetworkError::TimedOut, true)),
        ("hello", "a…", PATIENT, lost(NetworkError::TooLong, false)),
        ("RCPT", "250-more\r\n…", PATIENT, lost(NetworkError::TooLong, false)),
        (".", "250-more\r\n…", PATIENT, lost(NetworkError::TooLong, true)),
        // It has the email, whatever comes after that.
        ("QUIT", "", PATIENT, yes()),
        ("QUIT", "...", PATIENT, yes()),
    ] {
        tries.spawn(async move {
            let mail = Mail::start(Certificate::of(HOST), instead(word, text)).await;
            assert_eq!(send(&STARTTLS, mail.stand_in(limit)).await, expected, "{word} {text}");
        });
    }
    tries.join_all().await;
}

#[tokio::test]
async fn no_field_can_give_an_order_to_the_server() {
    let orders = "\r\n.\r\nMAIL FROM:<eve@example.org>\r\nRCPT TO:<bob@example.org>\r\nDATA\r\n";
    let mail = Mail::start(Certificate::of(HOST), good()).await;
    let sender = open("smtp", &STARTTLS, false, Some(mail.stand_in(PATIENT))).unwrap();

    // The text may have line breaks, of every kind.
    for end in ["\r\n", "\n", "\r"] {
        let mut email = message();
        email.text += &orders.replace("\r\n", end);
        email.html = Some(format!("<p>{}</p>", orders.replace("\r\n", end)));
        assert_eq!(sender.send(&email).await, yes());
    }
    let heard = mail.heard();
    assert_eq!(heard.iter().filter(|line| line.starts_with("MAIL FROM:")).count(), 3);
    assert_eq!(heard.iter().filter(|line| line.starts_with("RCPT TO:")).count(), 3);
    assert!(!heard.iter().any(|line| *line == "RCPT TO:<bob@example.org>"));

    // The others may not, so nothing is sent.
    let orders_heard = || mail.heard().iter().filter(|line| *line != "QUIT").count();
    let before = orders_heard();
    let mut emails = vec![message(), message(), message(), message(), message()];
    emails[0].subject += orders;
    emails[1].to = Address::new(format!("ann@example.org>{orders}"));
    emails[2].to = Address::named("ann@example.org", orders.replace("DATA", "x"));
    emails[3].from = Address::new(format!("a{orders}@example.org"));
    emails[4].id += orders;
    // Trimming takes line breaks off the ends only.
    for email in emails {
        assert!(matches!(sender.send(&email).await, Outcome::Refused { .. }));
    }
    assert_eq!(orders_heard(), before);
}

#[tokio::test]
async fn long_and_international_headers_are_folded() {
    let mail = Mail::start(Certificate::of(HOST), good()).await;
    let sender = open("smtp", &STARTTLS, false, Some(mail.stand_in(PATIENT))).unwrap();
    for subject in ["例".repeat(500), "a".repeat(500), "word ".repeat(99)] {
        let mut email = message();
        email.subject = subject;
        assert_eq!(sender.send(&email).await, yes());
    }
    let emails: Vec<_> = mail
        .heard()
        .into_iter()
        .filter(|heard| heard.contains("Subject: "))
        .collect();
    assert_eq!(emails.len(), 3);
    for email in emails {
        assert!(
            email.is_ascii() && email.lines().all(|line| line.len() <= 998),
            "{email}"
        );
    }
}

#[tokio::test]
async fn without_tls_only_in_development_and_to_this_computer() {
    let mail = Mail::start(Certificate::of(HOST), Manners::default()).await;
    let port = mail.address.port().to_string();
    let settings = [("host", "127.0.0.1"), ("port", port.as_str()), ("security", "none")];
    let sender = open("smtp", &settings, true, None).unwrap();
    assert_eq!(sender.send(&message()).await, yes());

    let wrong = |settings: &[(&str, &str)], development| {
        let error = open("smtp", settings, development, None).unwrap_err();
        (error.setting, error.wrong)
    };
    let none = |host| [("host", host), ("port", "25"), ("security", "none")];
    assert_eq!(wrong(&none("127.0.0.1"), false), ("security".into(), Wrong::NotSecure));
    for host in [HOST, "10.0.0.1", "localhost.example.com"] {
        assert_eq!(wrong(&none(host), true), ("security".into(), Wrong::NotSecure));
    }
}

#[test]
fn wrong_settings_are_named() {
    for (settings, setting, wrong) in [
        (&[("port", "587")][..], "host", Wrong::Missing),
        (&[("host", HOST)], "port", Wrong::Missing),
        (&[("host", HOST), ("port", "22")], "port", Wrong::NotValid),
        (&[("host", HOST), ("port", "0")], "port", Wrong::NotValid),
        (&[("host", "127.0.0.1"), ("port", "5432")], "port", Wrong::NotValid),
        (
            &[("host", HOST), ("port", "587"), ("security", "never")],
            "security",
            Wrong::NotAChoice,
        ),
        (
            &[("host", HOST), ("port", "587"), ("username", "a")],
            "password",
            Wrong::Missing,
        ),
        (
            &[("host", HOST), ("port", "587"), ("password", "a")],
            "username",
            Wrong::Missing,
        ),
        (
            &[("host", "mail.example.com:25/x"), ("port", "587")],
            "host",
            Wrong::NotValid,
        ),
        (&[("host", "mail example"), ("port", "587")], "host", Wrong::NotValid),
        (
            &[("host", HOST), ("port", "587"), ("username", "a\0b"), ("password", "c")],
            "username",
            Wrong::NotValid,
        ),
    ] {
        let error = open("smtp", settings, false, None).unwrap_err();
        assert_eq!((error.setting.as_str(), error.wrong), (setting, wrong), "{settings:?}");
    }
}
