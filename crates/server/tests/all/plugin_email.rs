//! The email plugin, built from its source and run in the sandbox (record 0018, Decision 46): its settings on the page, an
//! invitation through a mail server that this computer plays, and trying again. Nothing here leaves this computer.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use app::emails;
use app::outside::{Failed, Outside};
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair as _};
use base64::prelude::*;
use componentor_accounts::testing::copies::with_two_copies;
use laravel::db;
use laravel::testing::prelude::*;

use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair};
use rustls::ServerConfig;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

use super::plugins::{World, email, install, plugins};
use super::support::*;
use super::web::{Internet, Says};

const PAGE: &str = "/dashboard/plugins/email/settings";
const HOST: &str = "mail.example.com";
const PASSWORD: &str = "SECRET-ø";

trait Stream: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Stream for T {}

/// A mail server with STARTTLS that takes everything, unless it's told what to say to a recipient.
struct MailServer {
    address: SocketAddr,
    authority: Vec<u8>,
    heard: Arc<Mutex<Vec<String>>>,
    says: Arc<Mutex<&'static str>>,
}

impl MailServer {
    async fn start() -> Self {
        let mut authority = CertificateParams::new(Vec::<String>::new()).unwrap();
        authority.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        let authority_key = KeyPair::generate().unwrap();
        let root = authority.self_signed(&authority_key).unwrap().der().to_vec();
        let issuer = Issuer::new(authority, authority_key);
        let key = KeyPair::generate().unwrap();
        let certificate = CertificateParams::new(vec![HOST.to_owned()])
            .unwrap()
            .signed_by(&key, &issuer)
            .unwrap();
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![certificate.der().clone()], key.serialize_der().try_into().unwrap())
            .unwrap();
        let acceptor = TlsAcceptor::from(Arc::new(config));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (heard, says) = (Arc::<Mutex<Vec<String>>>::default(), Arc::new(Mutex::new("250 fine")));
        let server = Self {
            address: listener.local_addr().unwrap(),
            authority: root,
            heard: Arc::clone(&heard),
            says: Arc::clone(&says),
        };
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let (acceptor, heard, says) = (acceptor.clone(), Arc::clone(&heard), Arc::clone(&says));
                tokio::spawn(speak(Box::new(stream), acceptor, heard, says));
            }
        });
        server
    }

    fn say(&self, answer: &'static str) {
        *self.says.lock().unwrap() = answer;
    }

    fn heard(&self) -> Vec<String> {
        std::mem::take(&mut *self.heard.lock().unwrap())
    }
}

async fn speak(
    stream: Box<dyn Stream>,
    acceptor: TlsAcceptor,
    heard: Arc<Mutex<Vec<String>>>,
    says: Arc<Mutex<&'static str>>,
) -> std::io::Result<()> {
    let mut stream = BufReader::new(stream);
    let (mut is_secure, mut is_email) = (false, false);
    stream.get_mut().write_all(b"220 hi\r\n").await?;
    loop {
        let mut line = String::new();
        if stream.read_line(&mut line).await? == 0 {
            return Ok(());
        }
        let line = line.trim_end().to_owned();
        heard.lock().unwrap().push(line.clone());
        let word = line.split(' ').next().unwrap_or_default();
        let answer = match word {
            "." => {
                is_email = false;
                "250 queued"
            }
            _ if is_email => continue,
            "EHLO" if is_secure => "250-hi\r\n250 AUTH PLAIN LOGIN",
            "EHLO" => "250-hi\r\n250 STARTTLS",
            "AUTH" => "235 welcome",
            "STARTTLS" => "220 go on",
            "RCPT" => *says.lock().unwrap(),
            "DATA" => {
                is_email = true;
                "354 go on"
            }
            _ => "250 fine",
        };
        stream.get_mut().write_all(format!("{answer}\r\n").as_bytes()).await?;
        if word == "STARTTLS" {
            let secure = acceptor.accept(stream.into_inner()).await?;
            stream = BufReader::new(Box::new(secure));
            is_secure = true;
        }
    }
}

/// The lines of an email in quoted-printable, as somebody reads them.
fn readable(heard: &[String]) -> String {
    heard.join("\n").replace("=\n", "").replace("=3D", "=")
}

/// The plugin, without its table and what needs that: MySQL can't undo that one was made.
fn without_a_table() -> Value {
    let mut all = whole();
    for part in ["tables", "pages", "addresses", "functions"] {
        all.as_object_mut().unwrap().remove(part);
    }
    all
}

fn whole() -> Value {
    serde_json::from_str(include_str!("../../../../plugins/email/plugin.json")).unwrap()
}

#[laravel::test]
async fn the_site_sends_its_emails_through_a_plugin(app: Application) {
    let (world, internet, mail) = (World::new(), Internet::start().await, MailServer::start().await);
    internet.name(HOST, &[mail.address]);
    app.swap(internet.outside().trusting(mail.authority.clone()));
    app.swap(world.plugins("one"));
    let mut ann = ann(&app).await;
    ann.sign_in().await;
    ann.get("/dashboard/users/invite")
        .await
        .assert_dont_see("Send it by email");

    let made = world.ours(&without_a_table(), email());
    install(&app, &made).await.unwrap();
    ann.get("/dashboard/plugins")
        .await
        .assert_see("Email")
        .assert_see("Speak with a mail server that you type in its settings")
        .assert_see("Send things to api.eu.sendgrid.com, and get answers from there")
        .assert_see("It needs its settings first")
        .assert_see(PAGE);
    // Without its settings, there is still nothing that sends.
    ann.get("/dashboard/users/invite")
        .await
        .assert_dont_see("Send it by email");

    // The form says what is wrong, and keeps what was typed, but not the password.
    ann.get(PAGE)
        .await
        .assert_ok()
        .assert_see("Who sends it")
        .assert_see("API key")
        .assert_see("Fill in the settings");
    let form = |host| {
        [
            ("set-from", "post@example.com"),
            ("set-supplier", "smtp"),
            ("set-smtp_host", host),
            ("set-smtp_port", "587"),
            ("set-smtp_security", "starttls"),
            ("set-smtp_username", "ann"),
            ("set-smtp_password", PASSWORD),
        ]
    };
    let wrong = ann.post(PAGE, &form("localhost")).await;
    wrong
        .assert_status(422)
        .assert_see("Whoever runs the server can allow it.")
        .assert_see("https://componentor.com/guide/email#a-mail-server-in-your-own-network")
        .assert_see("post@example.com")
        .assert_dont_see(PASSWORD);
    assert_eq!(count("package_settings").await, 0);
    let saved = ann.post(PAGE, &form(HOST)).await;
    saved.assert_redirect_to(PAGE);
    ann.follow(&saved)
        .await
        .assert_see("The settings are saved.")
        .assert_see("You have typed it before.")
        .assert_see("only sent to mail.example.com")
        .assert_dont_see(PASSWORD);

    let test = format!("{}/test-email", PAGE.trim_end_matches("/settings"));
    let done = ann.post(&test, &[("email", "ann@example.com")]).await;
    ann.follow(&done).await.assert_see("The email is sent.");
    let heard = mail.heard();
    assert_eq!(heard[..3], ["EHLO example.com", "STARTTLS", "EHLO example.com"]);
    let login = "AUTH PLAIN AGFubgBTRUNSRVQtw7g=";
    assert_eq!(
        heard[3..6],
        [login, "MAIL FROM:<post@example.com>", "RCPT TO:<ann@example.com>"]
    );
    assert_eq!(count("outgoing_emails").await, 0, "what is sent is gone");

    // An invitation that the mail server doesn't take yet. Nobody reads the link in the database.
    mail.say("451 later");
    ann.get("/dashboard/users/invite").await.assert_see("Send it by email");
    let invite = [("email", "bo@example.com"), ("role", "editor"), ("by_email", "yes")];
    let answer = ann.post("/dashboard/users/invite", &invite).await;
    ann.follow(&answer)
        .await
        .assert_see("The invitation is on its way to bo@example.com")
        .assert_see("id=\"link\"");
    let unsent = until(async || {
        let unsent = emails::unsent().await.unwrap().pop()?;
        unsent.why.is_some().then_some(unsent)
    })
    .await;
    assert_eq!((unsent.state.as_str(), unsent.tries), ("waiting", 1));
    let content: Option<String> = db::table("outgoing_emails").value("content").await.unwrap();
    assert!(!content.unwrap().contains("link#"));
    ann.get(PAGE)
        .await
        .assert_see("Emails that aren’t sent")
        .assert_see("An invitation")
        .assert_see("Tried once");
    mail.heard();
    emails::send_all().await.unwrap();
    assert!(mail.heard().is_empty(), "it isn't its time yet");
    mail.say("250 fine");
    app.travel(1.minutes());
    app.travel(1.seconds());
    emails::send_all().await.unwrap();
    let heard = readable(&mail.heard());
    assert!(
        heard.contains("To: <bo@example.com>") && heard.contains("/dashboard/link#"),
        "{heard}"
    );
    assert_eq!(count("outgoing_emails").await, 0);

    // One that is never taken isn't tried again, and says why.
    mail.say("550 no such person");
    let done = ann.post(&test, &[("email", "nobody@example.com")]).await;
    ann.follow(&done)
        .await
        .assert_see("The email can’t be sent:")
        .assert_see("Given up.");
    let content: Option<Option<String>> = db::table("outgoing_emails").value("content").await.unwrap();
    assert_eq!(content.flatten(), None, "nobody needs it any more");
    // And one that nobody takes for three days is given up.
    mail.say("451 later");
    let new = emails::New {
        kind: "test",
        to: "ann@example.com".into(),
        name: None,
        subject: "a".into(),
        text: "b".into(),
    };
    let id = emails::queue(new).await.unwrap();
    let mut tries = 1;
    while matches!(emails::send(id).await.unwrap(), emails::Outcome::NotYet(_)) {
        tries += 1;
        app.travel(6.hours());
        app.travel(1.minutes());
    }
    assert!((10..=16).contains(&tries), "{tries}");

    // The other supplier, with a key that only it gets.
    internet.page("/v3/mail/send", Says::Status(202));
    internet.name("api.sendgrid.com", &[internet.servers().0]);
    let form = [
        ("set-from", "post@example.com"),
        ("set-supplier", "sendgrid"),
        ("set-sendgrid_host", "api.sendgrid.com"),
        ("set-sendgrid_key", "SG.test"),
    ];
    // Three days later, somebody signs in again.
    ann.sign_in().await;
    ann.post(PAGE, &form).await.assert_redirect_to(PAGE);
    let done = ann.post(&test, &[("email", "ann@example.com")]).await;
    ann.follow(&done).await.assert_see("The email is sent.");
    let asked = internet.asked().pop().unwrap();
    assert!(
        asked.contains("authorization: Bearer SG.test") && asked.contains("ann@example.com"),
        "{asked}"
    );
    ann.get("/dashboard/log?what=plugins")
        .await
        .assert_see("Changed the settings of a plugin:");

    // Off again, the site does without.
    plugins(&app)
        .await
        .change(app::plugins::change::Wish::Off("email".into()), None)
        .await
        .unwrap()
        .unwrap();
    ann.get("/dashboard/users/invite")
        .await
        .assert_dont_see("Send it by email");
    // A stranger and an editor get nothing of all this.
    let mut stranger = Browser::new(&app).await;
    stranger
        .get(PAGE)
        .await
        .assert_redirect_to(format!("/dashboard/sign-in?next={PAGE}"));
    let mut bo = invited(&mut ann, BO, "editor").await;
    bo.sign_in().await;
    for path in [PAGE, "/dashboard/plugins/email/copy"] {
        bo.get(path).await.assert_status(403);
    }
    bo.post(&test, &[("email", "bo@example.com")]).await.assert_status(403);
}

/// Only whoever runs the server lets the site speak with a mail server inside, by its exact name and port.
#[laravel::test]
async fn a_mail_server_inside_is_only_for_whoever_runs_the_server_to_allow(app: Application) {
    let (world, internet, mail) = (World::new(), Internet::start().await, MailServer::start().await);
    // The stand-in for the internet is at another address here, so this one is as private as it really is.
    let outside = |list: &str| {
        let elsewhere = "127.0.0.9".parse().unwrap();
        let outside = Outside::played_by(elsewhere, Arc::new(internet.clone()));
        outside.allowing(list.parse().unwrap())
    };
    internet.name("localhost", &[mail.address]);
    internet.name(HOST, &[mail.address]);
    let refused = async |outside: &Outside, host, port| match outside.mail(host, port).await {
        Ok(_) => panic!("{host}:{port} was reached"),
        Err(why) => why,
    };
    let none = outside("");
    for (host, port, why) in [
        ("localhost", 25, Failed::Inside),
        ("127.0.0.1", 25, Failed::Inside),
        (HOST, 25, Failed::Inside),
        (HOST, 26, Failed::Invalid),
        ("http://x", 25, Failed::Invalid),
        ("nobody.example", 25, Failed::Unreachable),
    ] {
        assert_eq!(refused(&none, host, port).await, why, "{host}:{port}");
    }
    let one = outside("localhost:1025, keys.example:25");
    assert!(one.mail("localhost", 1025).await.unwrap().is_inside());
    // Another port, and another name that leads to the same server.
    assert_eq!(refused(&one, "localhost", 25).await, Failed::Inside);
    assert_eq!(refused(&one, HOST, 1025).await, Failed::Invalid);
    assert_eq!(refused(&one, HOST, 25).await, Failed::Inside);
    // Never where a cloud keeps its keys, also not by a name that is allowed. And one that leads somewhere else the second
    // time is only reached where it led the first time.
    internet.name("keys.example", &["169.254.169.254:25".parse().unwrap()]);
    assert_eq!(refused(&one, "keys.example", 25).await, Failed::Inside);
    let before = internet.looked_up();
    internet.name("keys.example", &[mail.address, "169.254.169.254:25".parse().unwrap()]);
    assert!(one.mail("keys.example", 25).await.is_ok());
    assert_eq!(internet.looked_up(), before + 1);
    assert_eq!(refused(&one, "keys.example", 25).await, Failed::Inside);
    // A name on the internet that begins to lead inside is refused from then on.
    internet.name(HOST, &["127.0.0.9:25".parse().unwrap(), mail.address]);
    assert!(none.check_mail_server(HOST).await.is_ok());
    assert_eq!(refused(&none, HOST, 25).await, Failed::Inside);

    // The whole way: the form takes it, and the email goes without TLS. With a password it doesn't.
    app.swap(outside("localhost:1025"));
    app.swap(world.plugins("one"));
    let mut ann = ann(&app).await;
    ann.sign_in().await;
    let made = world.ours(&without_a_table(), email());
    install(&app, &made).await.unwrap();
    let form = |port, security, login: &[(&'static str, &'static str)]| {
        let form = [
            ("set-from", "post@example.com"),
            ("set-supplier", "smtp"),
            ("set-smtp_host", "localhost"),
            ("set-smtp_port", port),
            ("set-smtp_security", security),
        ];
        [&form, login].concat()
    };
    let login = [("set-smtp_username", "ann"), ("set-smtp_password", PASSWORD)];
    let test = format!("{}/test-email", PAGE.trim_end_matches("/settings"));
    let mut send = async |form: Vec<(&'static str, &'static str)>| {
        ann.post(PAGE, &form).await.assert_redirect_to(PAGE);
        let done = ann.post(&test, &[("email", "ann@example.com")]).await;
        ann.follow(&done).await.text()
    };
    let page = send(form("1025", "none", &login)).await;
    assert!(page.contains("there is no secure connection"), "{page}");
    assert!(
        !mail
            .heard()
            .iter()
            .any(|line| line.contains("AUTH") || line.contains("MAIL"))
    );
    let page = send(form("25", "none", &[("forget-smtp_password", "yes")])).await;
    assert!(page.contains("COMPONENTOR_MAIL_SERVERS"), "{page}");
    assert!(mail.heard().is_empty());
    let page = send(form("1025", "none", &[("forget-smtp_password", "yes")])).await;
    assert!(page.contains("The email is sent."), "{page}");
    assert!(mail.heard().contains(&"MAIL FROM:<post@example.com>".to_owned()));
}

/// The supplier says so with a signature, and an administrator can say that an address works again. In a database of its
/// own, because of the table.
#[laravel::test]
async fn an_email_that_never_arrived_is_on_a_page(_app: Application) -> laravel::Result<()> {
    with_two_copies(app::configure, env!("CARGO_MANIFEST_DIR"), async |app, _| {
        app.scope(async || undelivered_ones_are_on_a_page(app).await).await;
    })
    .await
}

async fn undelivered_ones_are_on_a_page(app: &Application) {
    const UNDELIVERED: &str = "/dashboard/plugins/email/pages/undelivered";
    let (world, internet) = (World::new(), Internet::start().await);
    internet.name("api.sendgrid.com", &[internet.servers().0]);
    app.swap(internet.outside());
    app.swap(world.plugins("one"));
    let mut ann = ann(app).await;
    ann.sign_in().await;
    let made = world.ours(&whole(), email());
    install(app, &made).await.unwrap();

    let key = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_ASN1_SIGNING).unwrap();
    let mut public = BASE64_STANDARD.decode("MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAE").unwrap();
    public.extend(&key.public_key().as_ref()[1..]);
    let public = BASE64_STANDARD.encode(public);
    let time = laravel::now().timestamp().as_second();
    let event = |id: &str, to: &str, ours: Option<&str>| {
        json!({ "event": "bounce", "type": "bounce", "sg_event_id": id, "email": to, "timestamp": time,
            "componentor_message": ours })
    };
    let news = json!([
        event("e1", "Bo@example.com", Some("m1")),
        event("e2", "bo@example.com", Some("m2")),
        event("e3", "cy@example.com", Some("m3")),
        event("e4", "theirs@example.com", None),
    ]);
    let report = async |body: &Value, time: i64, signs: bool| {
        let text = if signs { format!("{time}{body}") } else { "other".into() };
        let signature = key.sign(&SystemRandom::new(), text.as_bytes()).unwrap();
        app.post("/p/email/reports")
            .header("x-twilio-email-event-webhook-timestamp", time.to_string())
            .header(
                "x-twilio-email-event-webhook-signature",
                BASE64_STANDARD.encode(signature),
            )
            .json(body.clone())
            .await
            .status()
            .as_u16()
    };
    assert_eq!(report(&news, time, true).await, 404, "nothing is set up");
    ann.get(UNDELIVERED)
        .await
        .assert_see("Not delivered")
        .assert_see("Nobody tells the site about these now.");

    let mut form = vec![
        ("set-from", "post@example.com"),
        ("set-supplier", "sendgrid"),
        ("set-sendgrid_host", "api.sendgrid.com"),
        ("set-sendgrid_key", "SG.sends"),
        ("set-sendgrid_webhook_key", public.as_str()),
    ];
    ann.post(PAGE, &form).await.assert_redirect_to(PAGE);
    ann.get(PAGE).await.assert_see("/p/email/reports");
    assert_eq!(report(&news, time, false).await, 403);
    assert_eq!(report(&news, time - 100_000, true).await, 403, "too old");
    assert_eq!(report(&json!({ "a": 1 }), time, true).await, 400);
    ann.get(UNDELIVERED).await.assert_see("There are none.");
    // The same news can come twice. What others sent through the same account is theirs.
    for _ in 0..2 {
        assert_eq!(report(&news, time, true).await, 200);
    }
    let page = ann.get(UNDELIVERED).await.text();
    assert_eq!(page.matches("<span>bo@example.com</span>").count(), 2, "{page}");
    assert!(page.contains("cy@example.com") && !page.contains("theirs@"), "{page}");
    assert!(page.contains("The address doesn’t exist") && page.contains("Remove from this list"));

    // With a key for their lists, it goes off those too. Until they have done it, it stays here.
    form.push(("set-sendgrid_suppression_key", "SG.forgets"));
    ann.post(PAGE, &form).await.assert_redirect_to(PAGE);
    let page = ann.get(UNDELIVERED).await.text();
    let row = page.split("name=\"row\" value=\"").nth(1).unwrap();
    let row = row.split('"').next().unwrap().to_owned();
    let forget = [("action", "forget"), ("row", row.as_str())];
    let lists = ["bounces", "blocks", "invalid_emails", "spam_reports"];
    let who = if page.find("cy@example.com") < page.find("bo@example.com") {
        "cy"
    } else {
        "bo"
    };
    let at = |list: &str| format!("/v3/suppression/{list}/{who}@example.com");
    internet.page(&at("bounces"), Says::Status(500));
    let done = ann.post(UNDELIVERED, &forget).await;
    ann.follow(&done)
        .await
        .assert_see("The supplier didn’t do it")
        .assert_see(&format!("{who}@example.com"));
    for list in lists {
        internet.page(&at(list), Says::Status(204));
    }
    let done = ann.post(UNDELIVERED, &forget).await;
    ann.follow(&done)
        .await
        .assert_see("It’s off the list.")
        .assert_dont_see(&format!("{who}@example.com"));
    let asked = internet.asked();
    let asked = &asked[asked.len() - lists.len()..];
    for (one, list) in asked.iter().zip(lists) {
        assert!(one.starts_with(&format!("DELETE {}", at(list))), "{one}");
        assert!(one.contains("authorization: Bearer SG.forgets"), "{one}");
    }
}

/// Wait for something that goes on in the background.
async fn until<T>(look: impl AsyncFn() -> Option<T>) -> T {
    for _ in 0..200 {
        if let Some(found) = look().await {
            return found;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("it never came");
}
